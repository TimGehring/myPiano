//! Messpunkte für `scripts/perf.sh` (Schritt 17, Performance-Audit). Nur aktiv mit
//! `MYPIANO_PERF=DATEI`: Dann schreibt die App eine JSON-Zeile pro Ereignis dorthin, sonst
//! kostet jeder Messpunkt nur eine Abfrage von [`on`].
//!
//! Ereignisse (`"ev"`), alle mit `t` = ms seit dem Start von `main`:
//! - `start` (`epoch_ms`: Wanduhr, damit das Skript den Weg vom Prozessstart dazurechnen kann)
//! - `first_frame`: erstes gezeichnetes Bild; `frame`: jedes gezeichnete Bild (`upd`, `enc` in ms,
//!   aus Runes `App::on_frame_encoded`)
//! - `setup`: Schritte von `App::setup` in ms (`audio_loading`, `menu`, `total`); `midi_watcher`:
//!   Start des MIDI-Watchers nach dem ersten Bild (`ms`)
//! - `launch_marks`: beim ersten Bild Runes Startmarken (`loop.built`, `window.native`,
//!   `gpu.device`, `app.setup.done`, `frame.first.build` …) in ms seit `main`
//! - `open`: Song öffnen in Schritten (`read`, `parse`, `build`, `hands`, `hash`, `chords`,
//!   `view_data`, `total` in ms); `audio_ready`: neue Uhr installiert (Ton spielbereit)
//! - `font_load`: SoundFont lesen (`load`) und Stream starten (`start`), in ms
//! - `sample` (1 Hz): Display-Clock-Thread kumuliert (`dc_ticks`, `dc_busy_us`)
//! - `callback`: Statistik eines Audio-Streams beim Ende des Streams bzw. beim Beenden, getrennt
//!   nach Wiedergabe (`play_*`) und Stand (`idle_*`)
//!
//! Im Audio-Callback wird nur gezählt ([`CallbackStats::record`]: zwei `Instant::now`, atomare
//! Additionen in ein vorab angelegtes Histogramm), ausgewertet wird außerhalb.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const PERF_ENV: &str = "MYPIANO_PERF";

struct Sink {
    start: Instant,
    out: Mutex<BufWriter<File>>,
    streams: Mutex<Vec<Arc<CallbackStats>>>,
}

static SINK: OnceLock<Option<Sink>> = OnceLock::new();

fn sink() -> Option<&'static Sink> {
    SINK.get().and_then(Option::as_ref)
}

/// Aus `main`, vor allem anderen: Datei öffnen, Startzeit merken, 1-Hz-Sampler starten.
pub fn init() {
    let sink = std::env::var_os(PERF_ENV)
        .filter(|p| !p.is_empty())
        .and_then(|path| match File::create(&path) {
            Ok(f) => Some(Sink {
                start: Instant::now(),
                out: Mutex::new(BufWriter::new(f)),
                streams: Mutex::new(Vec::new()),
            }),
            Err(e) => {
                eprintln!("{PERF_ENV}: {e}");
                None
            }
        });
    let on = sink.is_some();
    let _ = SINK.set(sink);
    if on {
        let epoch_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64() * 1000.0);
        event("start", &[("epoch_ms", epoch_ms)], &[]);
        let spawned = std::thread::Builder::new()
            .name("perf-sample".into())
            .spawn(|| {
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    sample();
                }
            });
        if let Err(e) = spawned {
            eprintln!("{PERF_ENV}: Sampler nicht gestartet ({e})");
        }
    }
}

/// Messung an?
pub fn on() -> bool {
    sink().is_some()
}

/// Eine JSON-Zeile. Zahlen als Felder, Texte als Strings.
pub fn event(ev: &str, nums: &[(&str, f64)], texts: &[(&str, &str)]) {
    let Some(s) = sink() else {
        return;
    };
    let mut line = format!(
        "{{\"ev\":\"{ev}\",\"t\":{:.3}",
        s.start.elapsed().as_secs_f64() * 1000.0
    );
    for (k, v) in nums {
        let v = if v.is_finite() { *v } else { -1.0 };
        let _ = write!(line, ",\"{k}\":{v:.4}");
    }
    for (k, v) in texts {
        let _ = write!(line, ",\"{k}\":\"{}\"", escape(v));
    }
    line.push_str("}\n");
    let mut out = s.out.lock().unwrap_or_else(|e| e.into_inner());
    let _ = out.write_all(line.as_bytes());
}

fn escape(s: &str) -> String {
    s.chars()
        .flat_map(|c| match c {
            '"' => vec!['\\', '"'],
            '\\' => vec!['\\', '\\'],
            c if c.is_control() => vec![' '],
            c => vec![c],
        })
        .collect()
}

fn flush() {
    if let Some(s) = sink() {
        let _ = s.out.lock().unwrap_or_else(|e| e.into_inner()).flush();
    }
}

/// Dauer seit `t` in ms (für Felder von [`event`]).
pub fn ms_since(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

// ───────────────────────────── Frames ─────────────────────────────

/// Runes Startmarken bis zum ersten Bild (`rune::marks`), in ms seit `main` wie `t`: zeigt, in
/// welchem Schritt ein langsamer Start hängt (Fenster, GPU, `setup`, erster `view`).
fn launch_marks() {
    let Some(s) = sink() else {
        return;
    };
    let start = s.start;
    let marks: Vec<(&str, f64)> = rune::marks::marks()
        .into_iter()
        .map(|(name, at)| {
            (
                name,
                at.saturating_duration_since(start).as_secs_f64() * 1000.0,
            )
        })
        .collect();
    event("launch_marks", &marks, &[]);
}

static FIRST_FRAME: AtomicBool = AtomicBool::new(false);

/// Für `App::on_frame_encoded`: nur gezeichnete Bilder zählen.
pub fn frame(f: &rune::FrameEncoded) {
    if f.outcome() != rune::FrameOutcome::Drawn {
        return;
    }
    let upd = f.update_ms().unwrap_or(-1.0);
    let enc = f.encode_ms().unwrap_or(-1.0);
    if !FIRST_FRAME.swap(true, Ordering::Relaxed) {
        event("first_frame", &[("upd", upd), ("enc", enc)], &[]);
        launch_marks();
    }
    let builds = f64::from(VIEW_BUILDS.swap(0, Ordering::Relaxed));
    let switches = f64::from(ROLL_SWITCHES.swap(0, Ordering::Relaxed));
    event(
        "frame",
        &[("upd", upd), ("enc", enc), ("vb", builds), ("rw", switches)],
        &[],
    );
}

static VIEW_BUILDS: AtomicU32 = AtomicU32::new(0);

/// `view` lief (gezählt bis zum nächsten gezeichneten Frame, dort als `vb` im Ereignis): So
/// sind Frames mit Neubau, etwa am Abschnittswechsel der Roll, von den übrigen zu trennen.
pub fn view_built() {
    if on() {
        VIEW_BUILDS.fetch_add(1, Ordering::Relaxed);
    }
}

static ROLL_SWITCHES: AtomicU32 = AtomicU32::new(0);

/// Die Roll hat ihren Ausschnitt gewechselt (Rune mountet die neuen Items ohne `view`, Schritt
/// 17 Teil 3); gezählt bis zum nächsten gezeichneten Frame, dort als `rw` im Ereignis.
pub fn roll_switched() {
    if on() {
        ROLL_SWITCHES.fetch_add(1, Ordering::Relaxed);
    }
}

// ───────────────────────────── Display-Clock ─────────────────────────────

static DC_TICKS: AtomicU64 = AtomicU64::new(0);
static DC_BUSY_NS: AtomicU64 = AtomicU64::new(0);

/// Ein Tick des Display-Clock-Threads hat `busy` gearbeitet (ohne Schlaf).
pub fn display_tick(busy: Duration) {
    DC_TICKS.fetch_add(1, Ordering::Relaxed);
    DC_BUSY_NS.fetch_add(busy.as_nanos() as u64, Ordering::Relaxed);
}

fn sample() {
    event(
        "sample",
        &[
            ("dc_ticks", DC_TICKS.load(Ordering::Relaxed) as f64),
            (
                "dc_busy_us",
                DC_BUSY_NS.load(Ordering::Relaxed) as f64 / 1000.0,
            ),
        ],
        &[],
    );
    flush();
}

// ───────────────────────────── Audio-Callback ─────────────────────────────

/// Breite eines Fachs im Histogramm.
const BUCKET_NS: u64 = 5_000;
/// 0–20 ms in 5-µs-Fächern, darüber das letzte.
const BUCKETS: usize = 4_001;

/// Zähler für einen Zustand (Wiedergabe oder Stand).
struct Hist {
    buckets: Box<[AtomicU32]>,
    count: AtomicU64,
    sum_ns: AtomicU64,
    max_ns: AtomicU64,
    /// Dauer > Puffer (Frames / Sample-Rate)
    over: AtomicU64,
    /// Abstand zum vorigen Callback > 1,5 × Puffer
    late: AtomicU64,
}

impl Hist {
    fn new() -> Hist {
        Hist {
            buckets: (0..BUCKETS).map(|_| AtomicU32::new(0)).collect(),
            count: AtomicU64::new(0),
            sum_ns: AtomicU64::new(0),
            max_ns: AtomicU64::new(0),
            over: AtomicU64::new(0),
            late: AtomicU64::new(0),
        }
    }

    fn add(&self, ns: u64, budget_ns: u64, late: bool) {
        let i = ((ns / BUCKET_NS) as usize).min(BUCKETS - 1);
        self.buckets[i].fetch_add(1, Ordering::Relaxed);
        self.count.fetch_add(1, Ordering::Relaxed);
        self.sum_ns.fetch_add(ns, Ordering::Relaxed);
        self.max_ns.fetch_max(ns, Ordering::Relaxed);
        if ns > budget_ns {
            self.over.fetch_add(1, Ordering::Relaxed);
        }
        if late {
            self.late.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Quantil in ms (Obergrenze des Fachs).
    fn quantile_ms(&self, q: f64) -> f64 {
        let n = self.count.load(Ordering::Relaxed);
        if n == 0 {
            return -1.0;
        }
        let target = ((n as f64 * q).ceil() as u64).max(1);
        let mut seen = 0u64;
        for (i, b) in self.buckets.iter().enumerate() {
            seen += u64::from(b.load(Ordering::Relaxed));
            if seen >= target {
                return ((i as u64 + 1) * BUCKET_NS) as f64 / 1e6;
            }
        }
        self.max_ns.load(Ordering::Relaxed) as f64 / 1e6
    }

    fn fields(&self, prefix: &str, out: &mut Vec<(String, f64)>) {
        let n = self.count.load(Ordering::Relaxed);
        let mean = if n == 0 {
            -1.0
        } else {
            self.sum_ns.load(Ordering::Relaxed) as f64 / n as f64 / 1e6
        };
        out.push((format!("{prefix}_n"), n as f64));
        out.push((format!("{prefix}_mean"), mean));
        out.push((format!("{prefix}_p50"), self.quantile_ms(0.50)));
        out.push((format!("{prefix}_p99"), self.quantile_ms(0.99)));
        out.push((
            format!("{prefix}_max"),
            self.max_ns.load(Ordering::Relaxed) as f64 / 1e6,
        ));
        out.push((
            format!("{prefix}_over"),
            self.over.load(Ordering::Relaxed) as f64,
        ));
        out.push((
            format!("{prefix}_late"),
            self.late.load(Ordering::Relaxed) as f64,
        ));
    }
}

/// Statistik eines Audio-Streams. Vorab angelegt; im Callback nur atomare Additionen.
pub struct CallbackStats {
    label: String,
    play: Hist,
    idle: Hist,
    frames: AtomicU32,
    sample_rate: u32,
    reported: AtomicBool,
}

impl CallbackStats {
    /// Neue Statistik für einen Stream, `None` ohne Messung. Wird beim Beenden gemeldet, falls
    /// der Stream dann noch läuft.
    pub fn new(label: &str, sample_rate: u32) -> Option<Arc<CallbackStats>> {
        let s = sink()?;
        let stats = Arc::new(CallbackStats {
            label: label.to_owned(),
            play: Hist::new(),
            idle: Hist::new(),
            frames: AtomicU32::new(0),
            sample_rate,
            reported: AtomicBool::new(false),
        });
        s.streams
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(stats.clone());
        Some(stats)
    }

    /// Im Callback: `took` = Dauer von `Engine::process`, `gap` = Abstand zum Beginn des
    /// vorigen Callbacks. Allokationsfrei.
    pub fn record(&self, frames: usize, took: Duration, gap: Option<Duration>, playing: bool) {
        self.frames.store(frames as u32, Ordering::Relaxed);
        let budget_ns = frames as u64 * 1_000_000_000 / u64::from(self.sample_rate.max(1));
        let late = gap.is_some_and(|g| g.as_nanos() as u64 > budget_ns * 3 / 2);
        let hist = if playing { &self.play } else { &self.idle };
        hist.add(took.as_nanos() as u64, budget_ns, late);
    }

    /// Schreibt die Statistik (einmal).
    pub fn report(&self) {
        if self.reported.swap(true, Ordering::Relaxed) {
            return;
        }
        let frames = self.frames.load(Ordering::Relaxed);
        let mut fields = vec![
            ("sr".to_string(), f64::from(self.sample_rate)),
            ("frames".to_string(), f64::from(frames)),
            (
                "budget_ms".to_string(),
                f64::from(frames) * 1000.0 / f64::from(self.sample_rate.max(1)),
            ),
        ];
        self.play.fields("play", &mut fields);
        self.idle.fields("idle", &mut fields);
        let nums: Vec<(&str, f64)> = fields.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        event("callback", &nums, &[("label", &self.label)]);
        flush();
    }
}

/// Im Callback-Closure gehalten: meldet die Statistik, wenn der Stream endet (nie im Callback,
/// der Stream fällt im UI- oder Ausklang-Thread).
pub struct StreamProbe(pub Arc<CallbackStats>);

impl Drop for StreamProbe {
    fn drop(&mut self) {
        self.0.report();
    }
}

/// Beim Beenden: noch laufende Streams melden, alles schreiben.
pub fn quit() {
    if let Some(s) = sink() {
        let streams = s.streams.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for stats in streams {
            stats.report();
        }
        event("quit", &[], &[]);
        flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantiles_come_from_the_histogram() {
        let h = Hist::new();
        for us in [100u64, 200, 300, 400, 12_000] {
            h.add(us * 1000, 11_000_000, false);
        }
        assert_eq!(h.quantile_ms(0.5), 0.305);
        assert_eq!(h.quantile_ms(0.99), 12.005);
        assert_eq!(h.over.load(Ordering::Relaxed), 1);
        assert_eq!(h.max_ns.load(Ordering::Relaxed), 12_000_000);
    }

    #[test]
    fn long_callbacks_land_in_the_last_bucket() {
        let h = Hist::new();
        h.add(80_000_000, 11_000_000, true);
        assert_eq!(h.buckets[BUCKETS - 1].load(Ordering::Relaxed), 1);
        assert_eq!(h.late.load(Ordering::Relaxed), 1);
    }
}
