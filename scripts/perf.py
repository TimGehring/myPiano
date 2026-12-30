#!/usr/bin/env python3
"""Performance-Messung (Schritt 17), gesteuert nur über Runes Inspect-Socket (keine echten Maus-/
Tastatur-Ereignisse, siehe CLAUDE.md). Aufruf über scripts/perf.sh, das vorher baut.

    scripts/perf.py run LABEL [--runs N] [--start-runs N] [--opens N] [--play S] [--rest S]
    scripts/perf.py table LABEL [LABEL_NACHHER]

`run` misst und schreibt target/perf/LABEL/results.json und table.md. `table` druckt die Tabelle
(mit zwei Labels als Vorher/Nachher).

Gemessen wird immer der Release-Build mit `rune/tooling` (für den Inspect-Socket; ändert laut
docs/rune-notes.md nur Start/Devtools, nicht den Render-Pfad), mit eigenem Bibliotheksordner pro
Lauf (target/perf/LABEL/lib-*), nie der echten library.json. Die SoundFonts aus Application
Support werden nur gelesen (Symlinks im Prüfordner). Die App schreibt ihre Messpunkte nach
MYPIANO_PERF (siehe src/perf.rs); CPU und Speicher kommen von außen (ps, vmmap).

Pro Lauf:
  A  Startbildschirm ohne SoundFont: Start bis erstes Bild, Speicher nach Start.
  B  Bohemian Rhapsody, GeneralUser GS: Start bis erstes Bild und bis Ton, Speicher, Ruhe-CPU
     (pausiert, REST s), Preset „Alles“ (alle Stimmen hörbar) PLAY s abspielen (Callback, Frames,
     CPU, Display-Clock), Song OPENS× öffnen (abwechselnd test.mid / Bohemian), Wechsel auf
     Salamander (Speicherspitze, Ladezeit), PLAY s mit Salamander.
Die Wiedergabe ist hörbar (Standard-Ausgabegerät).
"""

import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import threading
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# Andere Binary (z. B. eine gesicherte mit älterer Rune-rev): MYPIANO_PERF_BIN=pfad
BIN = os.environ.get("MYPIANO_PERF_BIN") or os.path.join(ROOT, "target/release/mypiano")
SF_DIR = os.path.expanduser("~/Library/Application Support/myPiano/soundfonts")
GU = "GeneralUser-GS.sf2"
SAL = "SalamanderGrandPiano-V3+20200602.sf2"
BOH = os.path.join(ROOT, "assets/midi/Queen - Bohemian Rhapsody.mid")
TEST = os.path.join(ROOT, "assets/midi/test.mid")


# ───────────────────────────── Hilfen ─────────────────────────────

def pct(values, q):
    """Quantil per nächstem Rang (q in 0..1)."""
    v = sorted(values)
    if not v:
        return None
    k = max(0, min(len(v) - 1, int(-(-q * len(v) // 1)) - 1))
    return v[k]


def summary(values):
    values = [x for x in values if x is not None]
    if not values:
        return None
    return {
        "n": len(values),
        "mean": statistics.fmean(values),
        "p50": pct(values, 0.50),
        "p95": pct(values, 0.95),
        "max": max(values),
    }


def cpu_seconds(pid):
    """Kumulierte CPU-Zeit (user + sys) laut ps, in s."""
    out = subprocess.run(["ps", "-o", "time=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
    parts = out.split(":")
    secs = 0.0
    for p in parts:
        secs = secs * 60 + float(p)
    return secs


def frontmost_pid():
    """PID des vordersten Programms (System Events), None wenn unbekannt."""
    out = subprocess.run(
        ["osascript", "-e", 'tell application "System Events" to get unix id of first process whose frontmost is true'],
        capture_output=True, text=True,
    ).stdout.strip()
    return int(out) if out.isdigit() else None


def bring_to_front(pid):
    """Das Messfenster nach vorn holen (kein Maus- oder Tastaturereignis): Aus dem Hintergrund
    gestartet kommt es sonst oft nicht nach vorn, verdeckt zeichnet macOS teils gar nicht."""
    subprocess.run(
        ["osascript", "-e", f'tell application "System Events" to set frontmost of (first process whose unix id is {pid}) to true'],
        capture_output=True, text=True,
    )
    time.sleep(0.5)


def rss_mb(pid):
    out = subprocess.run(["ps", "-o", "rss=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
    return int(out) / 1024 if out else None


def footprint_mb(pid):
    """(aktuell, Spitze) laut vmmap „Physical footprint“ in MB."""
    out = subprocess.run(["vmmap", "--summary", str(pid)], capture_output=True, text=True).stdout

    def mb(text):
        m = re.match(r"([0-9.]+)([KMG])", text.strip())
        if not m:
            return None
        return float(m.group(1)) * {"K": 1 / 1024, "M": 1, "G": 1024}[m.group(2)]

    cur = re.search(r"^Physical footprint:\s+(\S+)", out, re.M)
    peak = re.search(r"^Physical footprint \(peak\):\s+(\S+)", out, re.M)
    return (mb(cur.group(1)) if cur else None, mb(peak.group(1)) if peak else None)


class App:
    """Ein App-Prozess mit Inspect-Socket über stdin/stdout und Perf-Log."""

    def __init__(self, lib, args, label):
        self.log = os.path.join(lib, f"perf-{label}.jsonl")
        env = dict(
            os.environ,
            MYPIANO_LIBRARY_DIR=lib,
            MYPIANO_PERF=self.log,
            RUNE_INSPECT_SOCKET="stdin",
            RUNE_PERF_WARN="0",
        )
        env.pop("MYPIANO_SOUNDFONT", None)
        self.spawn_epoch_ms = time.time() * 1000
        self.p = subprocess.Popen(
            [BIN, *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, env=env, cwd=ROOT,
        )
        self.err = []
        threading.Thread(target=lambda: self.err.extend(self.p.stderr), daemon=True).start()
        self.ids = iter(range(1, 1_000_000))
        self.front = None

    def call(self, method, **params):
        i = next(self.ids)
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params}) + "\n")
        self.p.stdin.flush()
        while True:
            line = self.p.stdout.readline()
            if not line:
                raise RuntimeError(f"keine Antwort auf {method}")
            msg = json.loads(line)
            if msg.get("id") == i:
                if "error" in msg:
                    raise RuntimeError(f"{method}: {msg['error']}")
                return msg["result"]

    def click(self, key):
        """Klick per Inspect-`action`; bei veralteter Revision (Frame steht noch aus) neu versuchen."""
        for attempt in range(200):
            r = self.call("find", key=key)
            if not r.get("matched"):
                raise RuntimeError(f"{key} nicht gefunden")
            try:
                self.call("action", key=key, action="click", revision=r["revision"])
                return
            except RuntimeError as e:
                if "stale tree revision" not in str(e) or attempt == 199:
                    raise
                # Im Stand zeichnet Rune nichts, „pending“ bliebe stehen: eine Mausbewegung
                # (Inspect-Eingabe, kein echtes Ereignis) erzwingt den nächsten Frame.
                self.call("input", events=[{"type": "move", "x": 2 + attempt % 2, "y": 2}])
                time.sleep(0.05)

    def space(self):
        self.call("input", type="key", name=" ")

    def events(self):
        try:
            with open(self.log) as f:
                return [json.loads(l) for l in f if l.strip().endswith("}")]
        except FileNotFoundError:
            return []

    def start_epoch(self):
        for e in self.events():
            if e["ev"] == "start":
                return e["epoch_ms"]
        return None

    def now_t(self):
        """Jetzt in App-Zeit (ms seit main)."""
        return time.time() * 1000 - self.start_epoch()

    def wait_for(self, pred, timeout=60.0, after=None):
        """Erstes Ereignis mit pred (und t > after), wartet bis timeout."""
        deadline = time.time() + timeout
        while time.time() < deadline:
            for e in self.events():
                if (after is None or e["t"] > after) and pred(e):
                    return e
            time.sleep(0.05)
        raise RuntimeError("Zeitüberschreitung beim Warten auf ein Perf-Ereignis")

    def quit(self):
        try:
            self.call("quit", confirm=True)
            self.p.wait(timeout=20)
        except Exception:  # noqa: BLE001
            self.p.kill()
            self.p.wait()
        time.sleep(0.2)


def fresh_lib(path, fonts):
    shutil.rmtree(path, ignore_errors=True)
    os.makedirs(os.path.join(path, "soundfonts"))
    for f in fonts:
        os.symlink(os.path.join(SF_DIR, f), os.path.join(path, "soundfonts", f))


def ev_between(events, kind, a, b):
    return [e for e in events if e["ev"] == kind and a <= e["t"] <= b]


def display_cpu(events, a, b):
    """Anteil einer CPU, den der Display-Clock-Thread zwischen a und b arbeitet (%)."""
    s = [e for e in events if e["ev"] == "sample"]
    s0 = [e for e in s if e["t"] <= a]
    s1 = [e for e in s if e["t"] >= b]
    if not s0 or not s1:
        return None, None
    e0, e1 = s0[-1], s1[0]
    dt_ms = e1["t"] - e0["t"]
    busy = (e1["dc_busy_us"] - e0["dc_busy_us"]) / 1000
    ticks = e1["dc_ticks"] - e0["dc_ticks"]
    return 100 * busy / dt_ms, ticks / (dt_ms / 1000)


# ───────────────────────────── Läufe ─────────────────────────────

def run_start_screen(out, i):
    lib = os.path.join(out, f"lib-a{i}")
    fresh_lib(lib, [])
    app = App(lib, [], "a")
    try:
        ff = app.wait_for(lambda e: e["ev"] == "first_frame", 30)
        time.sleep(3)
        fp, peak = footprint_mb(app.p.pid)
        start = app.start_epoch()
        return {
            "first_frame_ms": ff["t"],
            "spawn_to_first_frame_ms": start + ff["t"] - app.spawn_epoch_ms,
            "first_frame_upd": ff["upd"] + ff["enc"],
            "mem_start": fp,
        }
    finally:
        app.quit()


def play_phase(app, seconds):
    """Spielt `seconds` (nach 2 s Anlauf), misst CPU des Prozesses; gibt (a, b, cpu%) in App-Zeit.
    Play/Pause per Leertaste (`input`): Während der Wiedergabe lehnt der Inspect-Socket `action`
    oft ab („stale tree revision … pending“), Tasten haben keinen Revisions-Zaun."""
    bring_to_front(app.p.pid)
    app.space()
    time.sleep(2)
    front0 = frontmost_pid()
    a, c0 = app.now_t(), cpu_seconds(app.p.pid)
    time.sleep(seconds)
    b, c1 = app.now_t(), cpu_seconds(app.p.pid)
    app.front = front0 == app.p.pid and frontmost_pid() == app.p.pid
    app.space()
    time.sleep(1.2)  # nächster Sampler-Takt (1 Hz) nach b
    return a, b, 100 * (c1 - c0) / ((b - a) / 1000)


def report_gaps(name, frames, a, front):
    """Lange Bildabstände beim Abspielen melden (Ruckler, z. B. 159 ms mit Salamander am
    29.12.2026, docs/performance.md): Zeit ab Phasenbeginn, Abstand, ob das Fenster vorn war."""
    long = [(round(f1["t"] - a), round(f1["t"] - f0["t"])) for f0, f1 in zip(frames, frames[1:])
            if f1["t"] - f0["t"] > 50]
    if long or not front:
        print(f"  {name}: Abstände > 50 ms (ab Beginn, Abstand): {long[:8]}; Fenster vorn: "
              f"{'ja' if front else 'nein'}", flush=True)


def run_main(out, i, opens, play_s, rest_s):
    lib = os.path.join(out, f"lib-b{i}")
    fresh_lib(lib, [GU, SAL])
    app = App(lib, ["--song", BOH], "b")
    r = {}
    try:
        ready = app.wait_for(lambda e: e["ev"] == "audio_ready", 60)
        ev = app.events()
        ff = next(e for e in ev if e["ev"] == "first_frame")
        load = next(e for e in ev if e["ev"] == "font_load")
        r["song_first_frame_ms"] = ff["t"]
        r["song_spawn_to_first_frame_ms"] = app.start_epoch() + ff["t"] - app.spawn_epoch_ms
        r["start_to_sound_ms"] = ready["t"]
        r["gu_load_ms"] = load["load"]
        r["gu_stream_ms"] = load["start"]
        time.sleep(3)
        r["mem_gu"], _ = footprint_mb(app.p.pid)

        # Ruhe: pausiert, Fenster offen. Erwartung: kein einziges gezeichnetes Bild. vmmap
        # (eben) hält den Prozess ~0,7 s an (cpal meldet danach einen underrun): erst abklingen
        # lassen, sonst zählt die Aufholarbeit zur Ruhe. Bilder in der Ruhe kamen bisher nur von
        # außen (Fokuswechsel, z. B. der Editor kommt nach vorn; echte Mausbewegung über dem
        # Fenster, Tooltip): deshalb mitschreiben, ob das Fenster vorn war, und jedes Bild melden.
        bring_to_front(app.p.pid)
        time.sleep(2)
        front0 = frontmost_pid()
        a, c0 = app.now_t(), cpu_seconds(app.p.pid)
        time.sleep(rest_s)
        b, c1 = app.now_t(), cpu_seconds(app.p.pid)
        front1 = frontmost_pid()
        r["rest_cpu"] = 100 * (c1 - c0) / ((b - a) / 1000)
        time.sleep(1.2)
        r["rest_dc_cpu"], _ = display_cpu(app.events(), a, b)
        rest_frames = ev_between(app.events(), "frame", a, b)
        r["rest_frames"] = len(rest_frames)
        r["rest_front"] = front0 == app.p.pid and front1 == app.p.pid
        if rest_frames or not r["rest_front"]:
            print(f"  Ruhe: {len(rest_frames)} Bilder (davon mit View-Neubau "
                  f"{sum(1 for f in rest_frames if f.get('vb'))}), bei "
                  f"{[round(f['t'] - a) for f in rest_frames[:8]]} ms; Fenster vorn: "
                  f"{'ja' if r['rest_front'] else 'nein'}", flush=True)

        # Wiedergabe GeneralUser, alle Stimmen hörbar
        app.click("preset-all")
        time.sleep(0.5)
        a, b, cpu = play_phase(app, play_s)
        ev = app.events()
        r["play_gu_cpu"] = cpu
        r["play_gu_dc_cpu"], r["play_gu_dc_hz"] = display_cpu(ev, a, b)
        frames = ev_between(ev, "frame", a, b)
        r["frames_gu"] = [f["upd"] + f["enc"] for f in frames]
        # Frame-Pacing: Abstand aufeinanderfolgender gezeichneter Bilder (ms, `t` aus
        # `on_frame_encoded`, also CPU-Seite, nicht der Präsentationszeitpunkt)
        r["gaps_gu"] = [b2["t"] - a2["t"] for a2, b2 in zip(frames, frames[1:])]
        r["front_gu"] = app.front
        report_gaps("GeneralUser", frames, a, app.front)
        # Frames mit Ausschnittswechsel der Roll: `view` lief neu (Schritt 17 Teil 2, `vb`) bzw.
        # Rune hat die Items getauscht (Teil 3, `rw`)
        r["rebuild_frames_gu"] = [f["upd"] + f["enc"] for f in frames if f.get("vb", 0) + f.get("rw", 0) > 0]
        r["frames_gu_hz"] = len(frames) / ((b - a) / 1000)
        r["audio_errors_gu"] = len(ev_between(ev, "audio_error", a, b))

        # Song öffnen
        r["open"] = []
        for k in range(opens):
            for path in (TEST, BOH):
                before = app.now_t()
                app.click("open")
                time.sleep(0.1)
                app.call("input", type="file-dialog", paths=[path])
                o = app.wait_for(lambda e: e["ev"] == "open", 10, after=before)
                rd = app.wait_for(lambda e: e["ev"] == "audio_ready", 20, after=o["t"])
                time.sleep(0.5)
                if path == BOH:
                    ev = app.events()
                    nxt = [e for e in ev if e["ev"] == "frame" and e["t"] > o["t"]]
                    o = dict(o)
                    o["ready"] = rd["t"] - (o["t"] - o["total"])
                    o["frame"] = nxt[0]["upd"] + nxt[0]["enc"] if nxt else None
                    r["open"].append(o)
        app.click("preset-all")
        time.sleep(1)

        # Wechsel auf Salamander: Speicherspitze
        _, r["peak_before_switch"] = footprint_mb(app.p.pid)
        before = app.now_t()
        app.click("device")
        time.sleep(0.2)
        app.call("input", type="menu-pick", id="font:1")
        rss_max = 0.0
        deadline = time.time() + 60
        while time.time() < deadline:
            rss_max = max(rss_max, rss_mb(app.p.pid) or 0)
            if any(e["ev"] == "audio_ready" and e["t"] > before and e.get("font") == SAL for e in app.events()):
                break
            time.sleep(0.05)
        for _ in range(10):  # Ausklang der alten Uhr (300 ms)
            rss_max = max(rss_max, rss_mb(app.p.pid) or 0)
            time.sleep(0.05)
        ev = app.events()
        load = next(e for e in ev if e["ev"] == "font_load" and e["t"] > before)
        r["sal_load_ms"] = load["load"]
        r["sal_stream_ms"] = load["start"]
        r["switch_rss_max"] = rss_max
        time.sleep(3)
        r["mem_sal"], r["peak_after_switch"] = footprint_mb(app.p.pid)

        # Wiedergabe Salamander
        a, b, cpu = play_phase(app, play_s)
        ev = app.events()
        r["play_sal_cpu"] = cpu
        r["play_sal_dc_cpu"], r["play_sal_dc_hz"] = display_cpu(ev, a, b)
        frames = ev_between(ev, "frame", a, b)
        r["frames_sal"] = [f["upd"] + f["enc"] for f in frames]
        # Frame-Pacing: Abstand aufeinanderfolgender gezeichneter Bilder (ms, `t` aus
        # `on_frame_encoded`, also CPU-Seite, nicht der Präsentationszeitpunkt)
        r["gaps_sal"] = [b2["t"] - a2["t"] for a2, b2 in zip(frames, frames[1:])]
        r["front_sal"] = app.front
        report_gaps("Salamander", frames, a, app.front)
        r["rebuild_frames_sal"] = [f["upd"] + f["enc"] for f in frames if f.get("vb", 0) + f.get("rw", 0) > 0]
        r["audio_errors_sal"] = len(ev_between(ev, "audio_error", a, b))
    finally:
        app.quit()
    ev = app.events()
    cbs = [e for e in ev if e["ev"] == "callback"]
    for name, font in (("gu", GU), ("sal", SAL)):
        mine = [e for e in cbs if e["label"] == font]
        r[f"cb_{name}"] = max(mine, key=lambda e: e["play_n"]) if mine else None
    r["audio_errors_total"] = len([e for e in ev if e["ev"] == "audio_error"])
    r["stderr_panics"] = [l for l in app.err if "panic" in l.lower()]
    return r


def run_headless(out, i):
    """Frame-Zeit der Roll wie bisher (docs/rune-notes.md): headless, Wiedergabe 30 s."""
    snap = os.path.join(out, f"headless-{i}.png")
    p = subprocess.run(
        [BIN, "--snap", snap, "--scene", "playing", "--at", "30", "--size", "1440x900", "--song", BOH],
        capture_output=True, text=True, cwd=ROOT, env=dict(os.environ, RUNE_PERF_WARN="0"),
    )
    m = re.search(r"frame cpu mean ([0-9.]+) ms p50 ([0-9.]+) p95 ([0-9.]+) max ([0-9.]+), (\d+) instances", p.stderr)
    m99 = re.search(r"frame cpu p99 ([0-9.]+) ms, over budget (\d+)", p.stderr)
    nodes = re.search(r"layout nodes (\d+)", p.stderr)
    if not m:
        raise RuntimeError("headless: keine Statistik\n" + p.stderr[-500:])
    return {
        "mean": float(m.group(1)), "p50": float(m.group(2)), "p95": float(m.group(3)),
        "p99": float(m99.group(1)) if m99 else None, "over": int(m99.group(2)) if m99 else None,
        "instances": int(m.group(5)), "nodes": int(nodes.group(1)) if nodes else None,
    }


def screen_locked():
    out = subprocess.run(["ioreg", "-n", "Root", "-d1"], capture_output=True, text=True).stdout
    return '"CGSSessionScreenIsLocked"=Yes' in out


def run(label, runs, start_runs, opens, play_s, rest_s):
    # Gesperrter Bildschirm: Das Fenster gilt als verdeckt, Rune zeichnet nichts (keine Frames,
    # Inspect-Aktionen bleiben „pending“). Dann ist jede Messung wertlos.
    if screen_locked():
        sys.exit("Bildschirm gesperrt: erst entsperren (perf.sh hält das Display danach wach)")
    for f in (GU, SAL):
        if not os.path.isfile(os.path.join(SF_DIR, f)):
            sys.exit(f"SoundFont fehlt: {os.path.join(SF_DIR, f)}")
    if not os.access(BIN, os.X_OK):
        sys.exit(f"{BIN} fehlt (cargo build --release --features rune/tooling)")
    out = os.path.join(ROOT, "target/perf", label)
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    rev = subprocess.run(["git", "rev-parse", "--short", "HEAD"], capture_output=True, text=True, cwd=ROOT).stdout.strip()
    with open(os.path.join(ROOT, "Cargo.toml")) as f:
        rune_rev = re.search(r'rune = \{ git = "[^"]+", rev = "([0-9a-f]{7})', f.read()).group(1)
    if os.environ.get("MYPIANO_PERF_RUNE"):
        rune_rev = os.environ["MYPIANO_PERF_RUNE"]
    res = {"label": label, "git": rev, "rune": rune_rev, "bin": BIN, "date": time.strftime("%Y-%m-%d %H:%M"),
           "params": {"runs": runs, "start_runs": start_runs, "opens": opens, "play_s": play_s, "rest_s": rest_s},
           "start": [], "main": [], "headless": []}
    print(f"[{label}] Aufwärmstart (verworfen)", flush=True)
    run_start_screen(out, "w")
    for i in range(start_runs):
        print(f"[{label}] Start ohne SoundFont {i + 1}/{start_runs}", flush=True)
        res["start"].append(run_start_screen(out, i))
    for i in range(runs):
        print(f"[{label}] Hauptlauf {i + 1}/{runs} (hörbar, ~{2 * play_s + rest_s + 40} s)", flush=True)
        res["main"].append(run_main(out, i, opens, play_s, rest_s))
        if screen_locked():
            sys.exit("Bildschirm während der Messung gesperrt: Lauf ungültig")
        with open(os.path.join(out, "partial.json"), "w") as f:
            json.dump(res, f, indent=1)
    for i in range(3):
        print(f"[{label}] headless {i + 1}/3", flush=True)
        res["headless"].append(run_headless(out, i))
    with open(os.path.join(out, "results.json"), "w") as f:
        json.dump(res, f, indent=1)
    table = render([res])
    with open(os.path.join(out, "table.md"), "w") as f:
        f.write(table)
    print(table)


# ───────────────────────────── Tabelle ─────────────────────────────

# Budgets (Vorschlag, docs/performance.md). (Metrik, Grenze, Einheit-Text)
BUDGETS = {
    "cb_p99_pct": (50.0, "< 50 % des Puffers"),
    "cb_max_pct": (100.0, "< 100 % (kein Überlauf)"),
    "cb_over": (0, "0"),
    "audio_errors": (0, "0"),
    "frame_p95": (4.0, "< 4 ms (½ Frame bei 120 Hz)"),
    "frame_p99": (8.3, "< 8,3 ms (1 Frame bei 120 Hz)"),
    # Einzelne Frames mit View-Neubau (Abschnittswechsel der Roll), alle paar Sekunden: Die
    # Wiedergabe läuft mit 60 Hz, ein Bild darf also nicht länger als 16,7 ms dauern.
    "rebuild_frame": (16.7, "< 16,7 ms (1 Bild bei 60 Hz)"),
    "headless_p95": (4.0, "< 4 ms"),
    "dc_cpu": (1.0, "< 1 %"),
    "rest_cpu": (1.0, "< 1 %"),
    # Schritt 17 Teil 2: von 25 auf 30 % gehoben, fester Preis pro Bild in Rune/macOS
    # (docs/performance.md, „Budgets“).
    "play_cpu": (30.0, "< 30 %"),
    "mem_start": (100.0, "< 100 MB"),
    "mem_gu": (200.0, "< 200 MB"),
    "mem_sal_over_file": (300.0, "< Datei + 300 MB"),
    "switch_peak_over": (150.0, "< 150 MB über dem Stand danach"),
    "first_frame": (500.0, "< 500 ms"),
    "start_to_sound": (1000.0, "< 1 s"),
    "open_ready": (200.0, "< 200 ms"),
    "open_total": (100.0, "< 100 ms"),
    "gu_load": (300.0, "< 300 ms"),
    "sal_load": (3000.0, "< 3 s"),
}


def collect(res):
    """Metriken eines Ergebnisses: name -> (wert-dict oder zahl)."""
    m = {}
    mains = res["main"]

    def cb(name, key):
        vals = [r[f"cb_{name}"][key] for r in mains if r.get(f"cb_{name}")]
        return vals

    for name in ("gu", "sal"):
        budget = [r[f"cb_{name}"]["budget_ms"] for r in mains if r.get(f"cb_{name}")]
        b = statistics.fmean(budget) if budget else None
        m[f"cb_{name}_budget"] = b
        m[f"cb_{name}_frames"] = cb(name, "frames")[0] if cb(name, "frames") else None
        for k in ("play_mean", "play_p50", "play_p99", "play_max", "idle_p50", "idle_p99"):
            m[f"cb_{name}_{k}"] = summary(cb(name, k))
        m[f"cb_{name}_over"] = sum(cb(name, "play_over"))
        m[f"cb_{name}_late"] = sum(cb(name, "play_late"))
        m[f"cb_{name}_n"] = sum(cb(name, "play_n"))
        m[f"frames_{name}"] = summary([x for r in mains for x in r[f"frames_{name}"]])
        m[f"play_{name}_cpu"] = summary([r[f"play_{name}_cpu"] for r in mains])
        m[f"play_{name}_dc_cpu"] = summary([r[f"play_{name}_dc_cpu"] for r in mains])
        m[f"play_{name}_dc_hz"] = summary([r[f"play_{name}_dc_hz"] for r in mains])
        m[f"audio_errors_{name}"] = sum(r[f"audio_errors_{name}"] for r in mains)
    for name in ("gu", "sal"):
        fr = sorted(x for r in mains for x in r[f"frames_{name}"])
        m[f"frames_{name}_p99"] = pct(fr, 0.99) if fr else None
        # Ältere Ergebnisse (vor Schritt 17 Teil 2) haben keine Neubau-Frames.
        rb = [x for r in mains for x in r.get(f"rebuild_frames_{name}", [])]
        m[f"rebuild_{name}"] = summary(rb) if rb else None
        m[f"rebuild_{name}_n"] = len(rb) / len(mains) if any(f"rebuild_frames_{name}" in r for r in mains) else None
    for name in ("gu", "sal"):
        # Ältere Ergebnisse (vor dem Bump auf af49a22) haben keine Abstände.
        gaps = sorted(x for r in mains for x in r.get(f"gaps_{name}", []))
        m[f"gaps_{name}"] = summary(gaps) if gaps else None
        m[f"gaps_{name}_p99"] = pct(gaps, 0.99) if gaps else None
        # Bei 60 Hz Wiedergabe: Abstand > 25 ms (1,5 Bilder) = mindestens ein Bild ausgelassen.
        m[f"gaps_{name}_late"] = 100.0 * sum(g > 25.0 for g in gaps) / len(gaps) if gaps else None
    m["frames_gu_hz"] = summary([r["frames_gu_hz"] for r in mains])
    m["audio_errors_total"] = sum(r["audio_errors_total"] for r in mains)
    m["rest_cpu"] = summary([r["rest_cpu"] for r in mains])
    m["rest_dc_cpu"] = summary([r["rest_dc_cpu"] for r in mains])
    m["rest_frames"] = summary([r["rest_frames"] for r in mains])
    m["rest_frames_runs"] = ", ".join(str(r["rest_frames"]) for r in mains)
    for name in ("gu", "sal"):
        m[f"front_{name}_runs"] = ", ".join({True: "ja", False: "nein"}.get(r.get(f"front_{name}"), "?") for r in mains)
    # Ältere Läufe ohne diese Angabe: „?“.
    m["rest_front_runs"] = ", ".join({True: "ja", False: "nein"}.get(r.get("rest_front"), "?") for r in mains)
    m["mem_start"] = summary([r["mem_start"] for r in res["start"]])
    m["mem_gu"] = summary([r["mem_gu"] for r in mains])
    m["mem_sal"] = summary([r["mem_sal"] for r in mains])
    m["peak_before_switch"] = summary([r["peak_before_switch"] for r in mains])
    m["peak_after_switch"] = summary([r["peak_after_switch"] for r in mains])
    m["switch_rss_max"] = summary([r["switch_rss_max"] for r in mains])
    m["first_frame_start"] = summary([r["first_frame_ms"] for r in res["start"]])
    m["spawn_first_frame_start"] = summary([r["spawn_to_first_frame_ms"] for r in res["start"]])
    m["first_frame_song"] = summary([r["song_first_frame_ms"] for r in mains])
    m["spawn_first_frame_song"] = summary([r["song_spawn_to_first_frame_ms"] for r in mains])
    m["start_to_sound"] = summary([r["start_to_sound_ms"] for r in mains])
    m["gu_load"] = summary([r["gu_load_ms"] for r in mains])
    m["gu_stream"] = summary([r["gu_stream_ms"] for r in mains])
    m["sal_load"] = summary([r["sal_load_ms"] for r in mains])
    m["sal_stream"] = summary([r["sal_stream_ms"] for r in mains])
    opens = [o for r in mains for o in r["open"]]
    for k in ("read", "parse", "build", "hands", "hash", "chords", "view_data", "audio_switch", "library", "recent", "total", "frame", "ready"):
        m[f"open_{k}"] = summary([o.get(k) for o in opens])
    hl = res["headless"]
    for k in ("mean", "p50", "p95", "p99"):
        m[f"headless_{k}"] = summary([h[k] for h in hl])
    m["headless_instances"] = hl[0]["instances"] if hl else None
    m["headless_nodes"] = hl[0]["nodes"] if hl else None
    m["panics"] = sum(len(r["stderr_panics"]) for r in mains)
    return m


def fmt(x, digits=2):
    if x is None:
        return "–"
    if isinstance(x, (int,)) or (isinstance(x, float) and x.is_integer() and abs(x) >= 100):
        return f"{x:,.0f}".replace(",", " ")
    return f"{x:.{digits}f}".replace(".", ",")


def triple(s, digits=2):
    """„Mittel / p50 / p95“."""
    if not s:
        return "–"
    return f"{fmt(s['mean'], digits)} / {fmt(s['p50'], digits)} / {fmt(s['p95'], digits)}"


def rows(m):
    """(Abschnitt, Bezeichnung, Wert-Text, Prüfwert für Budget, Budget-Schlüssel)."""
    out = []
    for name, title in (("gu", "GeneralUser GS"), ("sal", "Salamander")):
        b = m[f"cb_{name}_budget"]
        p99 = m[f"cb_{name}_play_p99"]
        mx = m[f"cb_{name}_play_max"]
        p99_pct = 100 * p99["p95"] / b if p99 and b else None
        mx_pct = 100 * mx["max"] / b if mx and b else None
        sec = f"Audio-Callback, {title}, Bohemian alle Stimmen"
        out.append((sec, "Puffer", f"{fmt(m[f'cb_{name}_frames'])} Frames = {fmt(b)} ms", None, None))
        out.append((sec, "Dauer Mittel (ms)", triple(m[f"cb_{name}_play_mean"], 3), None, None))
        out.append((sec, "Dauer p50 (ms)", triple(m[f"cb_{name}_play_p50"], 3), None, None))
        out.append((sec, "Dauer p99 (ms)", triple(p99, 3) + (f" → {fmt(p99_pct, 0)} %" if p99_pct else ""), p99_pct, "cb_p99_pct"))
        out.append((sec, "Dauer max (ms, schlechtester Lauf)", (fmt(mx["max"], 3) + f" → {fmt(mx_pct, 0)} %") if mx else "–", mx_pct, "cb_max_pct"))
        out.append((sec, "Überläufe (Dauer > Puffer) / verspätet (> 1,5 Puffer Abstand)", f"{int(m[f'cb_{name}_over'])} / {int(m[f'cb_{name}_late'])} von {fmt(m[f'cb_{name}_n'])}", m[f"cb_{name}_over"], "cb_over"))
        out.append((sec, "cpal-Meldungen „underrun/overrun“ beim Abspielen", str(m[f"audio_errors_{name}"]), m[f"audio_errors_{name}"], "audio_errors"))
        out.append((sec, "Callback im Stand p50 / p99 (ms, Mittel)", f"{fmt(m[f'cb_{name}_idle_p50']['mean'] if m[f'cb_{name}_idle_p50'] else None, 3)} / {fmt(m[f'cb_{name}_idle_p99']['mean'] if m[f'cb_{name}_idle_p99'] else None, 3)}", None, None))
    out.append(("Audio", "cpal-Meldungen „underrun/overrun“ insgesamt (alle Läufe)", str(m["audio_errors_total"]), None, None))
    for name, title in (("gu", "GeneralUser"), ("sal", "Salamander")):
        f = m[f"frames_{name}"]
        out.append(("Frames im Fenster (update + encode, Wiedergabe)", f"{title}: Mittel / p50 / p95 (ms)", triple(f), f["p95"] if f else None, "frame_p95"))
        out.append(("Frames im Fenster (update + encode, Wiedergabe)", f"{title}: p99 / max (ms)", f"{fmt(m[f'frames_{name}_p99'])} / {fmt(f['max'] if f else None)}", m[f"frames_{name}_p99"], "frame_p99"))
        rb, rb_n = m.get(f"rebuild_{name}"), m.get(f"rebuild_{name}_n")
        out.append(("Frames im Fenster (update + encode, Wiedergabe)", f"{title}: Frames mit Ausschnittswechsel (Neubau bzw. Remount) pro Lauf · p50 / max (ms)",
                    f"{fmt(rb_n, 0)} · {fmt(rb['p50'] if rb else None)} / {fmt(rb['max'] if rb else None)}" if rb_n is not None else "–",
                    rb["max"] if rb else None, "rebuild_frame"))
    out.append(("Frames im Fenster (update + encode, Wiedergabe)", "Bilder pro Sekunde (GeneralUser)", triple(m["frames_gu_hz"], 0), None, None))
    for name, title in (("gu", "GeneralUser"), ("sal", "Salamander")):
        g = m.get(f"gaps_{name}")
        out.append(("Frame-Pacing (Abstand gezeichneter Bilder, Wiedergabe 60 Hz)", f"{title}: p50 / p95 / p99 / max (ms)",
                    f"{fmt(g['p50'] if g else None)} / {fmt(g['p95'] if g else None)} / {fmt(m.get(f'gaps_{name}_p99'))} / {fmt(g['max'] if g else None)}", None, None))
        out.append(("Frame-Pacing (Abstand gezeichneter Bilder, Wiedergabe 60 Hz)", f"{title}: Abstände > 25 ms (ausgelassenes Bild, %)",
                    fmt(m.get(f"gaps_{name}_late")), None, None))
        out.append(("Frame-Pacing (Abstand gezeichneter Bilder, Wiedergabe 60 Hz)", f"{title}: Fenster vorn je Lauf (sonst zeichnet macOS teils nicht)",
                    m[f"front_{name}_runs"], None, None))
    hl = (m["headless_mean"], m["headless_p50"], m["headless_p95"])
    out.append(("Frame-Zeit headless (wie bisher)", "`--scene playing --at 30`, 1440×900: Mittel / p50 / p95 (ms, Mittel über 3 Läufe)",
                " / ".join(fmt(h["mean"] if h else None, 3) for h in hl), hl[2]["mean"] if hl[2] else None, "headless_p95"))
    out.append(("Frame-Zeit headless (wie bisher)", "p99 (ms) · Instanzen · Layout-Knoten", f"{fmt(m['headless_p99']['mean'], 3)} · {fmt(m['headless_instances'])} · {fmt(m['headless_nodes'])}", None, None))
    for name, title in (("gu", "GeneralUser"), ("sal", "Salamander")):
        out.append(("CPU", f"Wiedergabe {title}, ganzer Prozess (% eines Kerns)", triple(m[f"play_{name}_cpu"], 1), m[f"play_{name}_cpu"]["p95"] if m[f"play_{name}_cpu"] else None, "play_cpu"))
        out.append(("CPU", f"Display-Clock-Thread, Wiedergabe {title} (% eines Kerns · Ticks/s)", f"{triple(m[f'play_{name}_dc_cpu'], 3)} · {fmt(m[f'play_{name}_dc_hz']['mean'] if m[f'play_{name}_dc_hz'] else None, 0)}", m[f"play_{name}_dc_cpu"]["p95"] if m[f"play_{name}_dc_cpu"] else None, "dc_cpu"))
    out.append(("CPU", "Ruhe: pausiert, Fenster offen, Ton an (%)", triple(m["rest_cpu"]), m["rest_cpu"]["p95"] if m["rest_cpu"] else None, "rest_cpu"))
    out.append(("CPU", "Ruhe: Display-Clock (%) · gezeichnete Bilder je Lauf (Erwartung 0) · Fenster vorn", f"{triple(m['rest_dc_cpu'], 3)} · {m['rest_frames_runs']} · {m['rest_front_runs']}", None, None))
    out.append(("Speicher (Physical footprint, MB)", "nach Start (Startbildschirm, ohne SoundFont)", triple(m["mem_start"], 0), m["mem_start"]["p95"] if m["mem_start"] else None, "mem_start"))
    out.append(("Speicher (Physical footprint, MB)", "Bohemian + GeneralUser (32 MB Datei)", triple(m["mem_gu"], 0), m["mem_gu"]["p95"] if m["mem_gu"] else None, "mem_gu"))
    sal_file = os.path.getsize(os.path.join(SF_DIR, SAL)) / 2**20 if os.path.exists(os.path.join(SF_DIR, SAL)) else None
    over = m["mem_sal"]["p95"] - sal_file if m["mem_sal"] and sal_file else None
    out.append(("Speicher (Physical footprint, MB)", f"Bohemian + Salamander ({fmt(sal_file, 0)} MB Datei)", triple(m["mem_sal"], 0), over, "mem_sal_over_file"))
    out.append(("Speicher (Physical footprint, MB)", "Spitze bis vor dem Wechsel (vmmap peak)", triple(m["peak_before_switch"], 0), None, None))
    spike = m["peak_after_switch"]["p95"] - m["mem_sal"]["p95"] if m["peak_after_switch"] and m["mem_sal"] else None
    out.append(("Speicher (Physical footprint, MB)", "Spitze beim Wechsel GeneralUser → Salamander (vmmap peak) · über dem Stand danach",
                f"{triple(m['peak_after_switch'], 0)} · {fmt(spike, 0)}", spike, "switch_peak_over"))
    out.append(("Speicher (Physical footprint, MB)", "RSS-Maximum während des Wechsels (ps, alle 50 ms)", triple(m["switch_rss_max"], 0), None, None))
    out.append(("Zeiten (ms)", "Start bis erstes Bild, Startbildschirm (in der App ab `main` · ab Prozessstart)", f"{triple(m['first_frame_start'], 0)} · {triple(m['spawn_first_frame_start'], 0)}", m["spawn_first_frame_start"]["p95"] if m["spawn_first_frame_start"] else None, "first_frame"))
    out.append(("Zeiten (ms)", "Start bis erstes Bild, mit `--song` Bohemian (ab `main` · ab Prozessstart)", f"{triple(m['first_frame_song'], 0)} · {triple(m['spawn_first_frame_song'], 0)}", m["spawn_first_frame_song"]["p95"] if m["spawn_first_frame_song"] else None, "first_frame"))
    out.append(("Zeiten (ms)", "Start bis Ton bereit (GeneralUser, ab `main`)", triple(m["start_to_sound"], 0), m["start_to_sound"]["p95"] if m["start_to_sound"] else None, "start_to_sound"))
    out.append(("Zeiten (ms)", "SoundFont laden GeneralUser: lesen · Synth + Stream", f"{triple(m['gu_load'], 1)} · {triple(m['gu_stream'], 1)}", m["gu_load"]["p95"] if m["gu_load"] else None, "gu_load"))
    out.append(("Zeiten (ms)", "SoundFont laden Salamander: lesen · Synth + Stream", f"{triple(m['sal_load'], 0)} · {triple(m['sal_stream'], 1)}", m["sal_load"]["p95"] if m["sal_load"] else None, "sal_load"))
    labels = {"read": "Datei lesen", "parse": "MIDI parsen (midly)", "build": "Song bauen (Paarung, Tempo, Stimmen, Raster, Tonart)",
              "hands": "Hände trennen", "hash": "Hash (SHA-256)", "chords": "Akkorde", "view_data": "View-Daten (Timeline, Roll-Noten, Live-Ziele)",
              "audio_switch": "alte Uhr/Stream ablösen + Laden starten", "library": "Bibliothek (alter Song, Eintrag)", "recent": "Zuletzt geöffnet + Menü",
              "total": "Summe im UI-Thread", "frame": "nächstes Bild (update + encode)", "ready": "bis spielbereit (neuer Stream, Ton)"}
    for k, t in labels.items():
        budget = {"total": "open_total", "ready": "open_ready"}.get(k)
        s = m[f"open_{k}"]
        out.append(("Song öffnen: Bohemian (5925 Noten), ms", t, triple(s, 3), s["p95"] if s and budget else None, budget))
    return out


def check(value, key):
    if key is None or value is None:
        return ""
    limit, _ = BUDGETS[key]
    return "✅" if value <= limit else "❌"


def render(results):
    ms = [collect(r) for r in results]
    rs = [rows(m) for m in ms]
    head = []
    for r in results:
        head.append(f"- **{r['label']}**: Commit `{r['git']}`, Rune `{r['rune']}`, {r['date']}, "
                    f"{r['params']['runs']} Hauptläufe, {r['params']['start_runs']} Starts, "
                    f"{r['params']['opens']}× öffnen pro Lauf, {r['params']['play_s']} s Wiedergabe, {r['params']['rest_s']} s Ruhe")
    lines = ["\n".join(head), "", "Werte: Mittel / p50 / p95 über die Läufe (bei Frames und Song öffnen über alle Einzelwerte). "
             "Budget: ✅ eingehalten, ❌ verletzt (geprüft wird der p95-Wert bzw. das Maximum).", ""]
    section = None
    for i, row in enumerate(rs[0]):
        sec = row[0]
        if sec != section:
            section = sec
            lines.append(f"\n**{sec}**\n")
            if len(results) == 1:
                lines.append("| Messung | Wert | Budget | |\n|---|---|---|---|")
            else:
                lines.append(f"| Messung | Vorher ({results[0]['label']}) | | Nachher ({results[1]['label']}) | | Budget |\n|---|---|---|---|---|---|")
        budget = BUDGETS[row[4]][1] if row[4] else ""
        if len(results) == 1:
            lines.append(f"| {row[1]} | {row[2]} | {budget} | {check(row[3], row[4])} |")
        else:
            after = rs[1][i]
            lines.append(f"| {row[1]} | {row[2]} | {check(row[3], row[4])} | {after[2]} | {check(after[3], after[4])} | {budget} |")
    if any(m["panics"] for m in ms):
        lines.append("\n**Panics auf stderr:** " + ", ".join(str(m["panics"]) for m in ms))
    return "\n".join(lines) + "\n"


def load(label):
    with open(os.path.join(ROOT, "target/perf", label, "results.json")) as f:
        return json.load(f)


def main():
    args = sys.argv[1:]
    if not args or args[0] not in ("run", "table"):
        sys.exit(__doc__)

    def opt(name, default):
        if name in args:
            return int(args[args.index(name) + 1])
        return default

    if args[0] == "run":
        run(args[1], opt("--runs", 3), opt("--start-runs", 5), opt("--opens", 5), opt("--play", 60), opt("--rest", 30))
    else:
        print(render([load(l) for l in args[1:3]]))


if __name__ == "__main__":
    main()
