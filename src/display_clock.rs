//! Display-Clock: liest die Song-Position aus einer [`Clock`] und setzt daraus die Live-Werte
//! der UI (Roll-Offset, Tasten-Glow, Zeitanzeige), ohne `view()` neu aufzurufen.
//!
//! Die Berechnung „Position → Live-Werte“ ist die reine Funktion [`Timeline::frame`]. Der Thread
//! ([`DisplayClock::spawn`]) und Runes headless `poll` nutzen dieselbe Funktion über
//! [`LiveTargets::show`].
//!
//! Töne vom MIDI-Keyboard holt [`InputSide`] ab (im Thread, headless in `poll`): Kontur der
//! gedrückten Tasten, Feedback grün/rot und Weitergabe an die Uhr (Warte-Modus, Ton).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, Thread};
use std::time::Duration;

use rune::{Color, Live, LiveText, Waker};

use crate::input::InputFeed;
use crate::keys::KeyRange;
use crate::playback::Clock;
use crate::practice::{self, KeySet, WaitPlan};
use crate::song::Song;
use crate::song::mix::VoiceMix;
use crate::style;
use crate::theory::chords::ChordTimeline;

/// So lange bleibt das Feedback (grün/rot) voll stehen, bevor es ausblendet (`Live::pulse`).
pub const FEEDBACK_HOLD: Duration = Duration::from_millis(140);

/// Takt des Display-Clock-Threads während der Wiedergabe.
const TICK: Duration = Duration::from_micros(8_333); // ~120 Hz

#[derive(Debug, Clone, Copy, PartialEq)]
struct TimedNote {
    midi: u8,
    start: f64,
    end: f64,
    /// Glow-Farbe (Farbe der Stimme).
    color: Color,
}

/// Was die Display-Clock über den Song wissen muss: die Noten der sichtbaren Stimmen nach
/// Start sortiert, Tastenbereich und Länge.
#[derive(Debug, Clone)]
pub struct Timeline {
    notes: Vec<TimedNote>,
    /// Längste Notendauer: begrenzt, wie weit vor `pos` eine noch klingende Note beginnen kann.
    max_duration: f64,
    pub range: KeyRange,
    /// Tiefste und höchste Note in `range` (Zoom der Klaviatur), `None` ohne Noten.
    pub note_span: Option<(u8, u8)>,
    pub duration_s: f64,
    pub px_per_s: f32,
    /// Akkorde des ganzen Songs (alle Stimmen, unabhängig von der Sichtbarkeit), geteilt.
    pub chords: Arc<ChordTimeline>,
    /// (Beginn, Taste) aller Noten der sichtbaren Stimmen, nach Beginn sortiert: Feedback
    /// ([`practice::judge`]) und Warte-Plan ([`Self::wait_plan`]).
    pub onsets: Vec<(f64, u8)>,
}

/// Live-Werte für eine Position, berechnet von [`Timeline::frame`].
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// Verschiebung der Notenebene in Punkten (`[0, pos × px_pro_s]`).
    pub roll_offset: [f32; 2],
    /// Glow pro Taste in `range` (Index = `midi − range.first`): 1 = klingt, 0 = still.
    pub key_glow: Vec<f32>,
    /// Glow-Farbe pro Taste: Farbe der zuletzt angeschlagenen klingenden Note. Stille Tasten
    /// behalten ihre letzte Farbe (spart Live-Änderungen).
    pub key_color: Vec<Color>,
    /// Ganze Sekunden der Position, für die Zeitanzeige.
    pub whole_seconds: u32,
    /// Anteil am ganzen Song (0–1), für die Marke auf der Fortschrittsleiste.
    pub progress: f32,
    /// Akkord an der Position (Name aus der Zeitleiste, geklont ohne Allokation).
    pub chord: Option<Arc<str>>,
    /// Der nächste Akkord danach.
    pub next_chord: Option<Arc<str>>,
}

/// Glow-Farbe, solange eine Taste noch nie geleuchtet hat.
pub const DEFAULT_GLOW: Color = Color {
    r: 0.3,
    g: 0.6,
    b: 1.0,
    a: 1.0,
};

impl Timeline {
    /// Nur Noten sichtbarer Stimmen (`mix`; fehlt eine Stimme darin, gilt sie als sichtbar).
    /// `voice_color` liefert die Glow-Farbe einer Stimme. `chords` hängt nicht an `mix` und wird
    /// nur geteilt (einmal pro Song berechnet, siehe [`Song::chords`]).
    pub fn new(
        song: &Song,
        mix: &[VoiceMix],
        chords: Arc<ChordTimeline>,
        range: KeyRange,
        px_per_s: f32,
        voice_color: impl Fn(usize) -> Color,
    ) -> Timeline {
        let mut notes: Vec<TimedNote> = song
            .notes
            .iter()
            .filter(|n| mix.get(n.voice).is_none_or(|m| m.visible))
            .map(|n| TimedNote {
                midi: n.midi,
                start: n.start_s,
                end: n.end_s(),
                color: voice_color(n.voice),
            })
            .collect();
        notes.sort_by(|a, b| a.start.total_cmp(&b.start));
        let max_duration = notes.iter().map(|n| n.end - n.start).fold(0.0, f64::max);
        let note_span = notes
            .iter()
            .map(|n| n.midi)
            .filter(|&m| range.contains(m))
            .fold(None, |acc: Option<(u8, u8)>, m| {
                Some(acc.map_or((m, m), |(lo, hi)| (lo.min(m), hi.max(m))))
            });
        let onsets = notes.iter().map(|n| (n.start, n.midi)).collect();
        Timeline {
            notes,
            max_duration,
            range,
            note_span,
            duration_s: song.duration_s,
            px_per_s,
            chords,
            onsets,
        }
    }

    /// Haltepunkte des Warte-Modus für die sichtbaren Stimmen.
    pub fn wait_plan(&self) -> WaitPlan {
        WaitPlan::build(self.onsets.iter().copied())
    }

    /// Ein leerer Frame passender Größe, zum Wiederverwenden mit [`Self::frame_into`].
    pub fn empty_frame(&self) -> Frame {
        Frame {
            roll_offset: [0.0, 0.0],
            key_glow: vec![0.0; self.range.len()],
            key_color: vec![DEFAULT_GLOW; self.range.len()],
            whole_seconds: 0,
            progress: 0.0,
            chord: None,
            next_chord: None,
        }
    }

    pub fn frame(&self, pos: f64) -> Frame {
        let mut frame = self.empty_frame();
        self.frame_into(pos, &mut frame);
        frame
    }

    /// Wie [`Self::frame`], aber ohne Allokation (für den 120-Hz-Thread).
    pub fn frame_into(&self, pos: f64, frame: &mut Frame) {
        frame.roll_offset = [0.0, (pos * f64::from(self.px_per_s)) as f32];
        frame.whole_seconds = pos.max(0.0) as u32;
        frame.progress = if self.duration_s > 0.0 {
            (pos / self.duration_s).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let (chord, next) = self.chords.at(pos);
        frame.chord = chord.map(|c| c.name.clone());
        frame.next_chord = next.map(|c| c.name.clone());
        frame.key_glow.fill(0.0);
        // Nur Noten mit start ∈ [pos − max_duration, pos] können gerade klingen.
        let upto = self.notes.partition_point(|n| n.start <= pos);
        let from = self.notes[..upto].partition_point(|n| n.start < pos - self.max_duration);
        for n in &self.notes[from..upto] {
            if pos < n.end
                && let Some(i) = self.range.index(n.midi)
            {
                frame.key_glow[i] = 1.0;
                frame.key_color[i] = n.color; // nach Start sortiert: der spätere gewinnt
            }
        }
    }
}

/// `m:ss` für die Zeitanzeige.
pub fn format_time(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Die Live-Werte, an die die View bindet. Klone teilen sich die Werte.
#[derive(Clone)]
pub struct LiveTargets {
    pub roll_offset: Live<[f32; 2]>,
    pub key_glow: Vec<Live<f32>>,
    pub key_color: Vec<Live<Color>>,
    /// Aktuelle Zeit `m:ss` (die Gesamtdauer steht statisch daneben, siehe [`Self::total`]).
    pub time: LiveText,
    /// Aktueller Akkord (leer, wenn keiner erkannt ist).
    pub chord: LiveText,
    /// Nächster Akkord, blass daneben.
    pub next_chord: LiveText,
    /// 1, wenn es einen nächsten Akkord gibt (Pfeil davor), sonst 0.
    pub next_chord_shown: Live<f32>,
    /// Marke auf der Fortschrittsleiste: `[progress × Breite, 0]`.
    pub progress_offset: Live<[f32; 2]>,
    /// Breite der Leiste in Punkten (`f32`-Bits) und zuletzt gezeigter Anteil: Die Breite kennt
    /// nur die View ([`Self::set_progress_width`]), den Anteil nur die Display-Clock.
    progress_width: Arc<AtomicU32>,
    progress: Arc<AtomicU32>,
    /// Gesamtdauer `m:ss`.
    pub total: String,
    /// Leerer Text, einmal angelegt (Setzen ohne Allokation).
    blank: Arc<str>,
    /// Tastenbereich der Arrays (wie [`Timeline::range`]).
    pub range: KeyRange,
    /// Pro Taste: auf dem Keyboard gedrückt (Deckkraft der Kontur, 0 oder 1).
    pub key_pressed: Vec<Live<f32>>,
    /// Pro Taste: Feedback eines Anschlags (Deckkraft, per [`Live::pulse`] kurz an) und seine
    /// Farbe (grün richtig, rot falsch), dazu die Farbe der Beschriftung darauf
    /// ([`style::label_on`]).
    pub key_feedback: Vec<Live<f32>>,
    pub key_feedback_color: Vec<Live<Color>>,
    pub key_feedback_label: Vec<Live<Color>>,
}

/// Was [`LiveTargets::show`] zuletzt gesetzt hat, damit Texte nur bei Änderungen neu gesetzt
/// (und die Zeit nur dann formatiert) wird. `default()` = noch nichts gesetzt.
#[derive(Debug, Default)]
pub struct ShowCache {
    seconds: Option<u32>,
    chords: Option<ChordNames>,
}

/// Aktueller und nächster Akkordname, wie zuletzt gesetzt.
type ChordNames = (Option<Arc<str>>, Option<Arc<str>>);

/// Gleicher Name? Zeiger genügt meist (dieselbe Spanne), sonst Inhalt.
fn same_name(a: &Option<Arc<str>>, b: &Option<Arc<str>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
        (None, None) => true,
        _ => false,
    }
}

impl LiveTargets {
    pub fn new(timeline: &Timeline) -> LiveTargets {
        let total = format_time(timeline.duration_s.ceil() as u32);
        LiveTargets {
            roll_offset: Live::new([0.0, 0.0]),
            key_glow: (0..timeline.range.len()).map(|_| Live::new(0.0)).collect(),
            key_color: (0..timeline.range.len())
                .map(|_| Live::new(DEFAULT_GLOW))
                .collect(),
            time: LiveText::new(format_time(0)),
            chord: LiveText::new(""),
            next_chord: LiveText::new(""),
            next_chord_shown: Live::new(0.0),
            progress_offset: Live::new([0.0, 0.0]),
            progress_width: Arc::new(AtomicU32::new(0)),
            progress: Arc::new(AtomicU32::new(0)),
            total,
            blank: Arc::from(""),
            range: timeline.range,
            key_pressed: (0..timeline.range.len()).map(|_| Live::new(0.0)).collect(),
            key_feedback: (0..timeline.range.len()).map(|_| Live::new(0.0)).collect(),
            key_feedback_color: (0..timeline.range.len())
                .map(|_| Live::new(style::rgb(style::FEEDBACK_OK)))
                .collect(),
            key_feedback_label: (0..timeline.range.len())
                .map(|_| Live::new(style::rgb(style::label_on(style::FEEDBACK_OK))))
                .collect(),
        }
    }

    /// Kontur für die gedrückten Tasten (Tasten außerhalb des Bereichs haben keine).
    pub fn show_pressed(&self, held: KeySet) {
        for (i, live) in self.key_pressed.iter().enumerate() {
            let midi = self.range.first + i as u8;
            live.set(if held.contains(midi) { 1.0 } else { 0.0 });
        }
    }

    /// Feedback für einen Anschlag: kurz grün (`ok`) oder rot auf der Taste.
    pub fn flash(&self, key: u8, ok: bool) {
        if let Some(i) = self.range.index(key) {
            let color = if ok {
                style::FEEDBACK_OK
            } else {
                style::FEEDBACK_WRONG
            };
            self.key_feedback_color[i].set(style::rgb(color));
            self.key_feedback_label[i].set(style::rgb(style::label_on(color)));
            self.key_feedback[i].pulse(1.0, 0.0, FEEDBACK_HOLD);
        }
    }

    /// Breite der Fortschrittsleiste in Punkten. Ruft die View bei jedem Aufbau auf (die
    /// Breite hängt am Fenster) und setzt dabei die Marke für den zuletzt gezeigten Anteil.
    pub fn set_progress_width(&self, width: f32) {
        self.progress_width
            .store(width.to_bits(), Ordering::Relaxed);
        self.place_progress_marker();
    }

    fn place_progress_marker(&self) {
        let width = f32::from_bits(self.progress_width.load(Ordering::Relaxed));
        let progress = f32::from_bits(self.progress.load(Ordering::Relaxed));
        self.progress_offset.set([progress * width, 0.0]);
    }

    /// Setzt alle Live-Werte auf `frame`. `Live::set` weckt das Fenster nur bei Änderungen.
    /// `cache` vermeidet, dass Zeit und Akkorde jeden Tick neu gesetzt werden.
    pub fn show(&self, frame: &Frame, cache: &mut ShowCache) {
        self.roll_offset.set(frame.roll_offset);
        self.progress
            .store(frame.progress.to_bits(), Ordering::Relaxed);
        self.place_progress_marker();
        for (live, &glow) in self.key_glow.iter().zip(&frame.key_glow) {
            live.set(glow);
        }
        for (live, &color) in self.key_color.iter().zip(&frame.key_color) {
            live.set(color);
        }
        if cache.seconds != Some(frame.whole_seconds) {
            cache.seconds = Some(frame.whole_seconds);
            self.time.set(format_time(frame.whole_seconds));
        }
        let changed = cache.chords.as_ref().is_none_or(|(chord, next)| {
            !same_name(chord, &frame.chord) || !same_name(next, &frame.next_chord)
        });
        if changed {
            let text = |name: &Option<Arc<str>>| name.clone().unwrap_or_else(|| self.blank.clone());
            self.chord.set(text(&frame.chord));
            self.next_chord.set(text(&frame.next_chord));
            self.next_chord_shown
                .set(if frame.next_chord.is_some() { 1.0 } else { 0.0 });
            cache.chords = Some((frame.chord.clone(), frame.next_chord.clone()));
        }
    }
}

/// Hält am Songende an. Gibt `true` zurück, wenn dabei angehalten wurde. Nicht, solange ein
/// Loop greift: Dessen Ende liegt auf einem Takt und kann hinter `duration_s` liegen.
pub fn stop_at_end(clock: &dyn Clock, duration_s: f64) -> bool {
    if clock.is_playing() && !clock.is_looping() && clock.position() >= duration_s {
        clock.pause();
        clock.seek(duration_s);
        true
    } else {
        false
    }
}

/// Liest die Töne vom Keyboard ([`InputFeed`]) und verteilt sie: Kontur der gedrückten Tasten,
/// Feedback (nur während der Wiedergabe, auch beim Warten), [`Clock::note_input`] (Warte-Modus,
/// „über die App spielen“). Lebt im Display-Clock-Thread, headless im `State`.
pub struct InputSide {
    feed: InputFeed,
    /// „Meine Töne über die App spielen“, gesetzt vom UI-Thread.
    sound: Arc<AtomicBool>,
    held: KeySet,
    generation: u64,
}

impl InputSide {
    pub fn new(feed: InputFeed, sound: Arc<AtomicBool>) -> InputSide {
        InputSide {
            feed,
            sound,
            held: KeySet::EMPTY,
            generation: 0,
        }
    }

    /// Alles abholen und verteilen. Hat die Verbindung gewechselt (Gerät weg oder neu), gelten
    /// vorher alle gedrückten Tasten als losgelassen: Ein abgezogenes Gerät schickt kein Note Off.
    pub fn drain(&mut self, clock: &dyn Clock, timeline: &Timeline, targets: &LiveTargets) {
        let sound = self.sound.load(Ordering::Relaxed);
        if self.feed.reconnected(&mut self.generation) {
            for key in self.held.iter() {
                clock.note_input(key, 0, sound);
            }
            self.held = KeySet::EMPTY;
        }
        let held = &mut self.held;
        self.feed.drain(|msg| {
            if msg.velocity > 0 {
                *held = held.with(msg.key);
                clock.note_input(msg.key, msg.velocity, sound);
                if clock.is_playing() {
                    let window = practice::window(clock.speed());
                    let ok = practice::judge(&timeline.onsets, clock.position(), msg.key, window);
                    targets.flash(msg.key, ok);
                }
            } else {
                *held = held.without(msg.key);
                clock.note_input(msg.key, 0, sound);
            }
        });
        targets.show_pressed(self.held);
    }
}

/// Vorschau-Position beim Ziehen auf der Fortschrittsleiste: Solange sie gesetzt ist, zeigt
/// die Display-Clock sie statt der Uhr (die Uhr bekommt erst beim Loslassen ein Seek). Klone
/// teilen sich den Wert; lock-frei (`f64`-Bits, NaN = keine).
#[derive(Clone)]
pub struct Scrub(Arc<AtomicU64>);

impl Default for Scrub {
    fn default() -> Self {
        Scrub(Arc::new(AtomicU64::new(f64::NAN.to_bits())))
    }
}

impl Scrub {
    pub fn set(&self, pos: Option<f64>) {
        let bits = pos.filter(|p| p.is_finite()).unwrap_or(f64::NAN).to_bits();
        self.0.store(bits, Ordering::Relaxed);
    }

    pub fn get(&self) -> Option<f64> {
        let pos = f64::from_bits(self.0.load(Ordering::Relaxed));
        (!pos.is_nan()).then_some(pos)
    }

    /// Was gerade zu zeigen ist: die Vorschau, sonst die Uhr.
    pub fn position(&self, clock: &dyn Clock) -> f64 {
        self.get().unwrap_or_else(|| clock.position())
    }
}

/// Was die Display-Clock gerade zeigt: Timeline und die Live-Werte, an die die View bindet.
/// Ändert sich die Stimmenwahl oder der Song, kommt ein neues `Shown` (siehe
/// [`DisplayClock::show`]); der Thread läuft dabei weiter.
pub struct Shown {
    pub timeline: Arc<Timeline>,
    pub targets: LiveTargets,
}

/// Griff auf den laufenden Display-Clock-Thread.
pub struct DisplayClock {
    thread: Thread,
    shown: Arc<Mutex<Arc<Shown>>>,
}

impl DisplayClock {
    /// Startet den Thread. Er rechnet während der Wiedergabe mit ~120 Hz und schläft (`park`)
    /// bei Pause. Nach jeder Änderung an der Clock [`Self::wake`] aufrufen. Am Songende hält er
    /// die Clock an und ruft `rebuild`, damit die View den Play-Button aktualisiert. `input`:
    /// Töne vom Keyboard; ein Anschlag weckt ihn (`unpark`), auch während der Wiedergabe.
    pub fn spawn(
        clock: Arc<dyn Clock>,
        scrub: Scrub,
        shown: Shown,
        rebuild: Waker,
        mut input: InputSide,
    ) -> DisplayClock {
        let shown = Arc::new(Mutex::new(Arc::new(shown)));
        let slot = shown.clone();
        let handle = thread::Builder::new()
            .name("display-clock".into())
            .spawn(move || {
                let current = || slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let mut now = current();
                let mut frame = now.timeline.empty_frame();
                let mut cache = ShowCache::default();
                loop {
                    // Pro Tick ein `Arc`-Klon; nur bei einem neuen `Shown` wird allokiert.
                    let next = current();
                    if !Arc::ptr_eq(&next, &now) {
                        now = next;
                        frame = now.timeline.empty_frame();
                        cache = ShowCache::default();
                    }
                    let scrubbing = scrub.get();
                    if scrubbing.is_none() && stop_at_end(clock.as_ref(), now.timeline.duration_s) {
                        rebuild();
                    }
                    input.drain(clock.as_ref(), &now.timeline, &now.targets);
                    let pos = scrubbing.unwrap_or_else(|| clock.position());
                    now.timeline.frame_into(pos, &mut frame);
                    now.targets.show(&frame, &mut cache);
                    if clock.is_playing() {
                        // Nicht `sleep`: Ein Anschlag (`unpark`) soll sofort ankommen.
                        thread::park_timeout(TICK);
                    } else {
                        // Ein `wake()` zwischen `is_playing` und `park` geht nicht verloren:
                        // `unpark` vorher lässt das nächste `park` sofort zurückkehren.
                        thread::park();
                    }
                }
            })
            .expect("Display-Clock-Thread starten");
        DisplayClock {
            thread: handle.thread().clone(),
            shown,
        }
    }

    pub fn wake(&self) {
        self.thread.unpark();
    }

    /// Der Thread (der Keyboard-Feed weckt ihn nach jedem Anschlag).
    pub fn thread(&self) -> Thread {
        self.thread.clone()
    }

    /// Tauscht Timeline und Live-Ziele aus (neue Stimmenwahl, neuer Song) und weckt den Thread.
    pub fn show(&self, shown: Shown) {
        *self.shown.lock().unwrap_or_else(|e| e.into_inner()) = Arc::new(shown);
        self.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::{Note, SongInfo, Voice};

    fn song(notes: &[(u8, f64, f64)]) -> Song {
        let notes: Vec<Note> = notes
            .iter()
            .map(|&(midi, start_s, duration_s)| Note {
                midi,
                start_s,
                duration_s,
                velocity: 100,
                voice: 0,
                channel: 0,
            })
            .collect();
        Song {
            info: SongInfo::default(),
            voices: vec![Voice::for_test(0, 0, notes.len())],
            duration_s: notes.iter().map(Note::end_s).fold(0.0, f64::max),
            notes,
            controls: Vec::new(),
            beats: Vec::new(),
        }
    }

    const RED: Color = Color {
        r: 1.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };

    fn timeline() -> Timeline {
        // C4 lange ab 0 s, E4 kurz ab 1 s, G4 ab 2 s
        let s = song(&[(60, 0.0, 3.0), (64, 1.0, 0.5), (67, 2.0, 1.0)]);
        Timeline::new(
            &s,
            &[],
            Arc::new(s.chords()),
            KeyRange::for_notes([60, 64, 67]),
            100.0,
            |_| RED,
        )
    }

    fn lit(t: &Timeline, pos: f64) -> Vec<u8> {
        let f = t.frame(pos);
        t.range
            .iter()
            .filter(|&m| f.key_glow[t.range.index(m).unwrap()] > 0.0)
            .collect()
    }

    #[test]
    fn roll_offset_follows_position() {
        let t = timeline();
        assert_eq!(t.frame(0.0).roll_offset, [0.0, 0.0]);
        assert_eq!(t.frame(2.5).roll_offset, [0.0, 250.0]);
    }

    #[test]
    fn sounding_notes_light_their_keys() {
        let t = timeline();
        assert_eq!(lit(&t, 0.0), [60]);
        assert_eq!(lit(&t, 1.2), [60, 64]);
        assert_eq!(lit(&t, 1.5), [60]); // E4 ist genau zu Ende
        assert_eq!(lit(&t, 2.5), [60, 67]);
        assert_eq!(lit(&t, 3.0), Vec::<u8>::new());
        assert_eq!(lit(&t, -1.0), Vec::<u8>::new());
    }

    #[test]
    fn long_notes_before_the_window_still_sound() {
        // Eine lange Note, danach viele kurze: die lange muss trotzdem gefunden werden.
        let mut notes = vec![(48, 0.0, 10.0)];
        notes.extend((0..50).map(|i| (72, 0.1 * f64::from(i), 0.05)));
        let t = Timeline::new(
            &song(&notes),
            &[],
            Arc::default(),
            KeyRange::for_notes([48, 72]),
            100.0,
            |_| RED,
        );
        assert!(lit(&t, 9.0).contains(&48));
    }

    /// Nur sichtbare Stimmen leuchten, in ihrer Farbe; bei zwei Stimmen auf einer Taste
    /// gewinnt die später angeschlagene.
    #[test]
    fn hidden_voices_do_not_glow_and_colors_follow_the_voice() {
        let mut s = song(&[(60, 0.0, 2.0), (60, 0.5, 1.0), (64, 0.0, 2.0)]);
        s.notes[1].voice = 1;
        s.notes[2].voice = 2;
        s.voices = (0..3).map(|i| Voice::for_test(i, 0, 1)).collect();
        let colors = [RED, DEFAULT_GLOW, Color::WHITE];
        let mix = [VoiceMix::SHOWN, VoiceMix::SHOWN, VoiceMix::HEARD];
        let t = Timeline::new(
            &s,
            &mix,
            Arc::default(),
            KeyRange::for_notes([60]),
            100.0,
            |v| colors[v],
        );
        assert_eq!(lit(&t, 0.2), [60], "Stimme 2 (E4) ist ausgeblendet");
        let c4 = t.range.index(60).unwrap();
        assert_eq!(t.frame(0.2).key_color[c4], RED);
        assert_eq!(
            t.frame(1.0).key_color[c4],
            DEFAULT_GLOW,
            "spätere Note gewinnt"
        );
    }

    #[test]
    fn time_display() {
        assert_eq!(format_time(0), "0:00");
        assert_eq!(format_time(75), "1:15");
        assert_eq!(timeline().frame(1.9).whole_seconds, 1);
    }

    #[test]
    fn playback_stops_at_the_end() {
        let c = crate::playback::VirtualClock::new();
        c.play();
        c.set_time(2.0);
        assert!(!stop_at_end(&c, 3.0));
        c.set_time(3.5);
        assert!(stop_at_end(&c, 3.0));
        assert!(!c.is_playing());
        assert_eq!(c.position(), 3.0);
    }

    #[test]
    fn live_targets_receive_the_frame() {
        let t = timeline();
        let live = LiveTargets::new(&t);
        let mut cache = ShowCache::default();
        live.show(&t.frame(1.2), &mut cache);
        assert_eq!(live.roll_offset.get(), [0.0, 120.0]);
        assert_eq!(live.key_glow[t.range.index(64).unwrap()].get(), 1.0);
        assert_eq!(live.key_glow[t.range.index(67).unwrap()].get(), 0.0);
        // Aktuelle Zeit live, Gesamtdauer statisch daneben (Schritt 7: Gesamtzeit in text-3).
        assert_eq!(&*live.time.get(), "0:01");
        assert_eq!(live.total, "0:03");
    }

    /// Akkorde kommen aus der Zeitleiste, auch von ausgeblendeten Stimmen.
    #[test]
    fn chords_follow_the_position_independent_of_visibility() {
        // C-Dur 0–1 s, Am 1–2 s, Schlagraster 0,5 s; Stimme 1 (Begleitung) ist ausgeblendet.
        let mut s = song(&[
            (72, 0.0, 2.0),
            (48, 0.0, 1.0),
            (52, 0.0, 1.0),
            (55, 0.0, 1.0),
            (45, 1.0, 1.0),
            (48, 1.0, 1.0),
            (52, 1.0, 1.0),
        ]);
        for n in s.notes.iter_mut().skip(1) {
            n.voice = 1;
        }
        s.voices = vec![Voice::for_test(0, 0, 1), Voice::for_test(1, 0, 6)];
        s.beats = crate::song::Beat::regular(0.5, 4, s.duration_s);
        let mix = [VoiceMix::SHOWN, VoiceMix::HEARD];
        let t = Timeline::new(
            &s,
            &mix,
            Arc::new(s.chords()),
            KeyRange::for_notes([72]),
            100.0,
            |_| RED,
        );
        let names = |pos| {
            let f = t.frame(pos);
            (
                f.chord.as_deref().map(str::to_owned),
                f.next_chord.as_deref().map(str::to_owned),
            )
        };
        assert_eq!(names(0.2), (Some("C".into()), Some("Am".into())));
        assert_eq!(names(1.5), (Some("Am".into()), None));

        let live = LiveTargets::new(&t);
        let mut cache = ShowCache::default();
        live.show(&t.frame(0.2), &mut cache);
        assert_eq!((&*live.chord.get(), &*live.next_chord.get()), ("C", "Am"));
        live.show(&t.frame(1.5), &mut cache);
        assert_eq!((&*live.chord.get(), &*live.next_chord.get()), ("Am", ""));
        live.show(&t.frame(2.5), &mut cache);
        assert_eq!((&*live.chord.get(), &*live.next_chord.get()), ("", ""));
    }
}
