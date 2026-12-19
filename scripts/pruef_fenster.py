#!/usr/bin/env python3
"""Prüflauf im echten Fenster, gesteuert nur über Runes Inspect-Socket (keine echten Maus-/Tastatur-
Ereignisse, siehe CLAUDE.md). Für Refactorings: Ton lädt, Play läuft, Loop schaltet, Pause hält,
sauber beenden.

    cargo build --release --features rune/tooling
    scripts/pruef_fenster.py [--soundfont PFAD.sf2]

Bibliothek: immer ein frischer Ordner target/refactor-pruef (nie die echte library.json, und kein
gespeicherter MIDI-Ausgang). Ohne --soundfont: GeneralUser-GS.sf2 aus Application Support (nur
gelesen). Spielt etwa 2 s test.mid hörbar ab. Exit 0 = ok.
"""

import json
import os
import shutil
import subprocess
import sys
import threading
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BIN = os.path.join(ROOT, "target/release/mypiano")
LIB = os.path.join(ROOT, "target/refactor-pruef")
SONG = os.path.join(ROOT, "assets/midi/test.mid")


def main():
    sf = os.path.expanduser("~/Library/Application Support/myPiano/soundfonts/GeneralUser-GS.sf2")
    if "--soundfont" in sys.argv:
        sf = sys.argv[sys.argv.index("--soundfont") + 1]
    shutil.rmtree(LIB, ignore_errors=True)
    os.makedirs(LIB)
    env = dict(os.environ, MYPIANO_LIBRARY_DIR=LIB, RUNE_INSPECT_SOCKET="stdin", RUNE_PERF_WARN="0")
    p = subprocess.Popen(
        [BIN, "--song", SONG, "--soundfont", sf],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        text=True, env=env, cwd=ROOT,
    )
    err_lines = []
    threading.Thread(target=lambda: err_lines.extend(p.stderr), daemon=True).start()
    ids = iter(range(1, 10_000))

    def call(method, **params):
        i = next(ids)
        p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params}) + "\n")
        p.stdin.flush()
        while True:
            line = p.stdout.readline()
            if not line:
                raise RuntimeError(f"keine Antwort auf {method}")
            msg = json.loads(line)
            if msg.get("id") == i:
                if "error" in msg:
                    raise RuntimeError(f"{method}: {msg['error']}")
                return msg["result"]

    def find(key):
        r = call("find", key=key)
        assert r["matched"], f"{key} nicht gefunden"
        return r

    def click(key):
        r = find(key)
        call("action", key=key, action="click", revision=r["revision"])

    failures = []

    def check(cond, what):
        print(("ok    " if cond else "FEHLER ") + what)
        if not cond:
            failures.append(what)

    try:
        time.sleep(3)
        deadline = time.time() + 10
        while not any(l.startswith("Audio:") for l in err_lines) and time.time() < deadline:
            time.sleep(0.2)
        check(any(l.startswith("Audio:") for l in err_lines), "Ton geladen (stderr „Audio: …“)")
        check(find("play")["match"].get("label") == "Play", "Startzustand: Play-Button")

        click("play")
        time.sleep(0.4)
        a = call("snap", path=os.path.join(LIB, "snap-a.png"))
        time.sleep(1.2)
        b = call("snap", path=os.path.join(LIB, "snap-b.png"))
        check(find("play")["match"].get("label") == "Pause", "läuft: Pause-Button")
        with open(os.path.join(LIB, "snap-a.png"), "rb") as fa, open(os.path.join(LIB, "snap-b.png"), "rb") as fb:
            check(fa.read() != fb.read(), "Roll bewegt sich (zwei Snaps verschieden)")
        del a, b

        click("loop")
        time.sleep(0.3)
        click("loop")
        time.sleep(0.3)
        click("play")
        time.sleep(0.5)
        check(find("play")["match"].get("label") == "Play", "angehalten: Play-Button")
        c = os.path.join(LIB, "snap-c.png")
        d = os.path.join(LIB, "snap-d.png")
        call("snap", path=c)
        time.sleep(0.8)
        call("snap", path=d)
        with open(c, "rb") as fc, open(d, "rb") as fd:
            check(fc.read() == fd.read(), "Pause hält (zwei Snaps gleich)")
        call("quit", confirm=True)
        code = p.wait(timeout=10)
        check(code == 0, f"sauber beendet (Exit {code})")
    except Exception as e:  # noqa: BLE001
        failures.append(str(e))
        print("FEHLER", e)
        p.kill()
    time.sleep(0.2)
    bad = [l for l in err_lines if "panic" in l.lower() or "error" in l.lower()]
    check(not bad, "keine Panics/Fehler auf stderr" + ("" if not bad else ": " + " | ".join(bad)))
    check(os.path.isfile(os.path.join(LIB, "library.json")), "Bibliothek im Prüfordner gespeichert")
    midi = [l.strip() for l in err_lines if l.startswith("MIDI aus")]
    if midi:
        print("Hinweis (kein Fehler der Prüfung):", " | ".join(midi))
    print("".join(err_lines[-3:]), end="")
    print("PRÜFLAUF OK" if not failures else f"PRÜFLAUF FEHLGESCHLAGEN ({len(failures)})")
    sys.exit(0 if not failures else 1)


if __name__ == "__main__":
    main()
