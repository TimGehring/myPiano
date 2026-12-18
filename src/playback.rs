//! Wiedergabe-Zeitachse: Wo im Song sind wir gerade?
//!
//! Reines Rust ohne Rune und Audio (siehe `docs/architecture.md`). Positionen sind immer
//! Song-Sekunden. Das Übe-Tempo (`speed`) bestimmt nur, wie schnell die Position wächst.
//!
//! - [`WallClock`]: echte Uhr (`Instant`), wenn es keinen Ton gibt (keine SoundFont, kein Gerät).
//! - [`VirtualClock`]: Zeit wird von außen gesetzt (Runes `poll` headless, Tests).
//! - [`Sequencer`]: macht aus dem Song MIDI-Events für den Synth (`advance`, `seek`, Gains pro
//!   Stimme).
//! - [`Transport`]: Sequencer + Play/Pause + Tempo, verarbeitet [`Command`]s und rendert über
//!   einen [`Synth`]. Läuft im Audio-Callback (`audio`), ist aber selbst ohne Soundkarte testbar.

use std::sync::Mutex;
use std::time::Instant;

use crate::song::{ControlKind, Song};

/// Gemeinsame Sicht auf eine Wiedergabe-Uhr. Alle Methoden nehmen `&self`, damit UI-Thread und
/// Display-Clock-Thread dieselbe Uhr über ein `Arc` teilen können.
pub trait Clock: Send + Sync {
    /// Aktuelle Song-Position in Sekunden.
    fn position(&self) -> f64;
    fn is_playing(&self) -> bool;
    fn speed(&self) -> f64;
    fn play(&self);
    fn pause(&self);
    /// Springt zu `pos_s` (Song-Sekunden); Play/Pause bleibt, wie es ist.
    fn seek(&self, pos_s: f64);
    /// Übe-Tempo, 1.0 = Originaltempo.
    fn set_speed(&self, speed: f64);
    /// Lautstärke einer Stimme (0 = stumm, 1 = original). Nur mit Ton wirksam, ohne Ton
    /// (Wanduhr, virtuelle Uhr) gibt es nichts zu regeln.
    fn set_voice_gain(&self, _voice: usize, _gain: f32) {}

    fn toggle(&self) {
        if self.is_playing() {
            self.pause()
        } else {
            self.play()
        }
    }
}

/// Bezugspunkt: Bei Uhrzeit `at` war die Position `pos`; seitdem läuft sie mit `speed`,
/// falls `playing`. Jede Zustandsänderung setzt einen neuen Anker, so gibt es keine Sprünge.
/// Später auch das Format, in dem der Audio-Thread seine Position veröffentlicht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClockAnchor {
    pub pos: f64,
    pub at: f64,
    pub speed: f64,
    pub playing: bool,
}

impl ClockAnchor {
    pub const START: ClockAnchor = ClockAnchor {
        pos: 0.0,
        at: 0.0,
        speed: 1.0,
        playing: false,
    };

    pub fn position(&self, now: f64) -> f64 {
        if self.playing {
            self.pos + (now - self.at).max(0.0) * self.speed
        } else {
            self.pos
        }
    }

    /// Neuer Anker bei `now`, der an der aktuellen Position weiterläuft.
    fn rebase(&self, now: f64) -> ClockAnchor {
        ClockAnchor {
            pos: self.position(now),
            at: now,
            ..*self
        }
    }

    pub fn play(&self, now: f64) -> ClockAnchor {
        ClockAnchor {
            playing: true,
            ..self.rebase(now)
        }
    }

    pub fn pause(&self, now: f64) -> ClockAnchor {
        ClockAnchor {
            playing: false,
            ..self.rebase(now)
        }
    }

    pub fn seek(&self, now: f64, pos: f64) -> ClockAnchor {
        ClockAnchor {
            pos: pos.max(0.0),
            at: now,
            ..*self
        }
    }

    pub fn set_speed(&self, now: f64, speed: f64) -> ClockAnchor {
        ClockAnchor {
            speed: speed.max(0.0),
            ..self.rebase(now)
        }
    }
}

/// Anker plus Zeitquelle; `WallClock` und `VirtualClock` unterscheiden sich nur in `now`.
struct AnchoredClock<F> {
    now: F,
    anchor: Mutex<ClockAnchor>,
}

impl<F: Fn() -> f64 + Send + Sync> AnchoredClock<F> {
    fn new(now: F) -> Self {
        AnchoredClock {
            now,
            anchor: Mutex::new(ClockAnchor::START),
        }
    }

    fn anchor(&self) -> ClockAnchor {
        *self.anchor.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn update(&self, f: impl FnOnce(&ClockAnchor, f64) -> ClockAnchor) {
        let now = (self.now)();
        let mut anchor = self.anchor.lock().unwrap_or_else(|e| e.into_inner());
        *anchor = f(&anchor, now);
    }
}

impl<F: Fn() -> f64 + Send + Sync> Clock for AnchoredClock<F> {
    fn position(&self) -> f64 {
        self.anchor().position((self.now)())
    }
    fn is_playing(&self) -> bool {
        self.anchor().playing
    }
    fn speed(&self) -> f64 {
        self.anchor().speed
    }
    fn play(&self) {
        self.update(|a, now| a.play(now));
    }
    fn pause(&self) {
        self.update(|a, now| a.pause(now));
    }
    fn seek(&self, pos_s: f64) {
        self.update(|a, now| a.seek(now, pos_s));
    }
    fn set_speed(&self, speed: f64) {
        self.update(|a, now| a.set_speed(now, speed));
    }
}

/// Uhr auf Basis von `Instant`, wenn es keinen Ton gibt.
pub struct WallClock(AnchoredClock<Box<dyn Fn() -> f64 + Send + Sync>>);

impl WallClock {
    pub fn new() -> WallClock {
        let start = Instant::now();
        WallClock(AnchoredClock::new(Box::new(move || {
            start.elapsed().as_secs_f64()
        })))
    }
}

/// Uhr mit von außen gesetzter Zeit (`set_time`), für Runes virtuelle Zeit und Tests.
pub struct VirtualClock {
    inner: AnchoredClock<Box<dyn Fn() -> f64 + Send + Sync>>,
    time: std::sync::Arc<Mutex<f64>>,
}

impl VirtualClock {
    pub fn new() -> VirtualClock {
        let time = std::sync::Arc::new(Mutex::new(0.0));
        let source = time.clone();
        VirtualClock {
            inner: AnchoredClock::new(Box::new(move || {
                *source.lock().unwrap_or_else(|e| e.into_inner())
            })),
            time,
        }
    }

    /// Setzt die Uhrzeit (Sekunden seit Start, z. B. `t` aus Runes `poll`).
    pub fn set_time(&self, t: f64) {
        *self.time.lock().unwrap_or_else(|e| e.into_inner()) = t;
    }
}

macro_rules! delegate_clock {
    ($ty:ty, $($field:tt)+) => {
        impl Clock for $ty {
            fn position(&self) -> f64 { self.$($field)+.position() }
            fn is_playing(&self) -> bool { self.$($field)+.is_playing() }
            fn speed(&self) -> f64 { self.$($field)+.speed() }
            fn play(&self) { self.$($field)+.play() }
            fn pause(&self) { self.$($field)+.pause() }
            fn seek(&self, pos_s: f64) { self.$($field)+.seek(pos_s) }
            fn set_speed(&self, speed: f64) { self.$($field)+.set_speed(speed) }
        }
    };
}
delegate_clock!(WallClock, 0);
delegate_clock!(VirtualClock, inner);

/// Eine Uhr, die sich zur Laufzeit austauschen lässt: Die App startet mit der `WallClock` und
/// wechselt zur `AudioClock`, sobald die SoundFont im Hintergrund geladen ist. Display-Clock und
/// UI behalten dasselbe `Arc`.
pub struct SwitchClock {
    inner: std::sync::RwLock<std::sync::Arc<dyn Clock>>,
}

impl SwitchClock {
    pub fn new(clock: std::sync::Arc<dyn Clock>) -> SwitchClock {
        SwitchClock {
            inner: std::sync::RwLock::new(clock),
        }
    }

    fn current(&self) -> std::sync::Arc<dyn Clock> {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Wechselt zu `next` und übergibt Tempo, Position und Play/Pause: Die neue Uhr macht dort
    /// weiter, wo die alte gerade steht (die alte wird angehalten).
    pub fn switch_to(&self, next: std::sync::Arc<dyn Clock>) {
        let mut inner = self.inner.write().unwrap_or_else(|e| e.into_inner());
        let old = inner.clone();
        let playing = old.is_playing();
        if playing {
            old.pause();
        }
        next.set_speed(old.speed());
        next.seek(old.position());
        if playing {
            next.play();
        }
        *inner = next;
    }
}

impl Clock for SwitchClock {
    fn position(&self) -> f64 {
        self.current().position()
    }
    fn is_playing(&self) -> bool {
        self.current().is_playing()
    }
    fn speed(&self) -> f64 {
        self.current().speed()
    }
    fn play(&self) {
        self.current().play()
    }
    fn pause(&self) {
        self.current().pause()
    }
    fn seek(&self, pos_s: f64) {
        self.current().seek(pos_s)
    }
    fn set_speed(&self, speed: f64) {
        self.current().set_speed(speed)
    }
    fn set_voice_gain(&self, voice: usize, gain: f32) {
        self.current().set_voice_gain(voice, gain)
    }
}

// ───────────────────────────── Sequencer ─────────────────────────────

/// Eine MIDI-Nachricht an den Synth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiEvent {
    NoteOn {
        channel: u8,
        key: u8,
        velocity: u8,
    },
    NoteOff {
        channel: u8,
        key: u8,
    },
    Control {
        channel: u8,
        kind: ControlKind,
    },
    /// Alle Stimmen sofort aus, alle Kanäle auf Grundzustand (Instrument 0, Regler Standard).
    /// Kommt bei jedem Seek, danach stellt der Sequencer den Zustand an der neuen Position her.
    Reset,
}

#[derive(Debug, Clone, Copy)]
struct SeqNote {
    key: u8,
    channel: u8,
    velocity: u8,
    voice: usize,
    start: f64,
    end: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum EventKind {
    /// Index in `Sequencer::controls`. Zuerst: Instrument vor der Note zur selben Zeit.
    Control(usize),
    /// Index in `Sequencer::notes`. NoteOff vor NoteOn: dieselbe Taste kann neu anschlagen.
    Off(usize),
    On(usize),
}

#[derive(Debug, Clone, Copy)]
struct SeqEvent {
    time: f64,
    kind: EventKind,
}

/// Spielt einen Song als MIDI-Events ab, in Song-Sekunden (das Tempo kennt er nicht).
///
/// Echtzeitsicher: Alles wird in [`Sequencer::new`] vorab angelegt, `advance`, `seek` und
/// `set_voice_gain` allokieren nicht und geben die Events an einen Callback.
///
/// Noten kommen aus den gepaarten `Song::notes`, nicht aus den rohen NoteOn/Off. So klingt
/// genau das, was die Roll zeigt (siehe [[0004-noten-paarung]]).
pub struct Sequencer {
    notes: Vec<SeqNote>,
    controls: Vec<(f64, u8, ControlKind)>,
    events: Vec<SeqEvent>,
    /// Längste Note: begrenzt, wie weit vor `pos` eine noch klingende Note beginnen kann.
    max_duration: f64,
    /// Pro Note: NoteOn wurde gesendet, NoteOff noch nicht.
    sounding: Vec<bool>,
    gains: Vec<f32>,
    /// Nächstes Event in `events`.
    cursor: usize,
    pos: f64,
}

impl Sequencer {
    pub fn new(song: &Song) -> Sequencer {
        let mut notes: Vec<SeqNote> = song
            .notes
            .iter()
            .map(|n| SeqNote {
                key: n.midi,
                channel: n.channel,
                velocity: n.velocity,
                voice: n.voice,
                start: n.start_s,
                end: n.end_s(),
            })
            .collect();
        notes.sort_by(|a, b| a.start.total_cmp(&b.start));
        let controls: Vec<_> = song
            .controls
            .iter()
            .map(|c| (c.time_s, c.channel, c.kind))
            .collect();
        let mut events = Vec::with_capacity(notes.len() * 2 + controls.len());
        events.extend(controls.iter().enumerate().map(|(i, c)| SeqEvent {
            time: c.0,
            kind: EventKind::Control(i),
        }));
        for (i, n) in notes.iter().enumerate() {
            events.push(SeqEvent {
                time: n.start,
                kind: EventKind::On(i),
            });
            events.push(SeqEvent {
                time: n.end,
                kind: EventKind::Off(i),
            });
        }
        // Stabil: Controls bleiben in Song-Reihenfolge (RPN-Folgen o. ä.).
        events.sort_by(|a, b| {
            a.time.total_cmp(&b.time).then_with(|| {
                let class = |k: EventKind| match k {
                    EventKind::Control(_) => 0,
                    EventKind::Off(_) => 1,
                    EventKind::On(_) => 2,
                };
                class(a.kind).cmp(&class(b.kind))
            })
        });
        let max_duration = notes.iter().map(|n| n.end - n.start).fold(0.0, f64::max);
        let voice_count = song
            .voices
            .len()
            .max(notes.iter().map(|n| n.voice + 1).max().unwrap_or(0));
        Sequencer {
            sounding: vec![false; notes.len()],
            gains: vec![1.0; voice_count],
            notes,
            controls,
            events,
            max_duration,
            cursor: 0,
            pos: 0.0,
        }
    }

    /// Aktuelle Position in Song-Sekunden.
    pub fn position(&self) -> f64 {
        self.pos
    }

    /// Geht `song_dt` Song-Sekunden weiter und gibt alle Events in `[pos, pos + song_dt)` aus.
    pub fn advance(&mut self, song_dt: f64, out: &mut impl FnMut(MidiEvent)) {
        let end = self.pos + song_dt.max(0.0);
        while let Some(&event) = self.events.get(self.cursor) {
            if event.time >= end {
                break;
            }
            self.cursor += 1;
            self.emit(event.kind, out);
        }
        self.pos = end;
    }

    /// Springt nach `pos`: [`MidiEvent::Reset`], dann Instrumente und Regler wie an `pos`,
    /// dann neu angeschlagen, was an `pos` klingt (Start vor `pos`, Ende danach). Was genau
    /// bei `pos` beginnt, kommt mit dem nächsten `advance`.
    pub fn seek(&mut self, pos: f64, out: &mut impl FnMut(MidiEvent)) {
        let pos = pos.max(0.0);
        out(MidiEvent::Reset);
        self.sounding.fill(false);
        for &(time, channel, kind) in &self.controls {
            if time >= pos {
                break;
            }
            out(MidiEvent::Control { channel, kind });
        }
        let upto = self.notes.partition_point(|n| n.start < pos);
        let from = self.notes[..upto].partition_point(|n| n.start < pos - self.max_duration);
        for i in from..upto {
            if self.notes[i].end > pos {
                self.note_on(i, out);
            }
        }
        self.cursor = self.events.partition_point(|e| e.time < pos);
        self.pos = pos;
    }

    /// Setzt die Position, ohne Events zu senden. Nur gültig, wenn nichts klingt (nach
    /// [`Self::release_all`]). Instrumente und Regler zwischen alter und neuer Position stellt
    /// erst der nächste [`Self::seek`] her; der `Transport` macht das bei Play.
    pub fn set_position(&mut self, pos: f64) {
        debug_assert!(
            !self.sounding.iter().any(|&s| s),
            "set_position mit klingenden Noten"
        );
        let pos = pos.max(0.0);
        self.cursor = self.events.partition_point(|e| e.time < pos);
        self.pos = pos;
    }

    /// Lässt alle klingenden Noten los (mit Release), z. B. bei Pause.
    pub fn release_all(&mut self, out: &mut impl FnMut(MidiEvent)) {
        for i in 0..self.notes.len() {
            self.note_off(i, out);
        }
    }

    /// Lautstärke einer Stimme, 0 = stumm, 1 = original. Wirkt über die Velocity auf neue
    /// Noten; bei 0 verstummen auch die gerade klingenden Noten der Stimme.
    pub fn set_voice_gain(&mut self, voice: usize, gain: f32, out: &mut impl FnMut(MidiEvent)) {
        let Some(g) = self.gains.get_mut(voice) else {
            return;
        };
        *g = if gain.is_finite() {
            gain.clamp(0.0, 1.0)
        } else {
            1.0
        };
        if *g == 0.0 {
            for i in 0..self.notes.len() {
                if self.notes[i].voice == voice {
                    self.note_off(i, out);
                }
            }
        }
    }

    #[cfg(test)]
    pub fn voice_gain(&self, voice: usize) -> Option<f32> {
        self.gains.get(voice).copied()
    }

    fn emit(&mut self, kind: EventKind, out: &mut impl FnMut(MidiEvent)) {
        match kind {
            EventKind::Control(i) => {
                let (_, channel, kind) = self.controls[i];
                out(MidiEvent::Control { channel, kind });
            }
            EventKind::On(i) => self.note_on(i, out),
            EventKind::Off(i) => self.note_off(i, out),
        }
    }

    fn note_on(&mut self, i: usize, out: &mut impl FnMut(MidiEvent)) {
        let n = self.notes[i];
        let gain = self.gains.get(n.voice).copied().unwrap_or(1.0);
        if gain <= 0.0 {
            return;
        }
        let velocity = ((f32::from(n.velocity) * gain).round() as u8).clamp(1, 127);
        self.sounding[i] = true;
        out(MidiEvent::NoteOn {
            channel: n.channel,
            key: n.key,
            velocity,
        });
    }

    fn note_off(&mut self, i: usize, out: &mut impl FnMut(MidiEvent)) {
        if std::mem::take(&mut self.sounding[i]) {
            let n = self.notes[i];
            out(MidiEvent::NoteOff {
                channel: n.channel,
                key: n.key,
            });
        }
    }
}

// ───────────────────────────── Transport ─────────────────────────────

/// Befehle UI → Audio-Thread (über den `rtrb`-Ringpuffer).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Play,
    /// Anhalten an dieser Song-Position: der Stelle, die die UI beim Klick gerade zeigt. Der
    /// Sequencer ist dem Gehörten um Latenz + Puffer voraus; ohne die Position spränge die Roll
    /// beim Anhalten nach vorn.
    Pause(f64),
    /// Song-Sekunden.
    Seek(f64),
    /// Übe-Tempo, 1.0 = Original.
    SetSpeed(f64),
    /// Lautstärke einer Stimme (0 = stumm), siehe [`Sequencer::set_voice_gain`]. Ändert den
    /// Anker nicht.
    SetVoiceGain {
        voice: usize,
        gain: f32,
    },
}

/// Ein Klangerzeuger: nimmt MIDI-Events und rendert Stereo-Samples.
pub trait Synth {
    fn midi(&mut self, event: MidiEvent);
    /// Füllt `left` und `right` (gleich lang) mit den nächsten Samples.
    fn render(&mut self, left: &mut [f32], right: &mut [f32]);
}

/// Granularität, in der Events und Samples abwechseln: Events werden auf 64 Samples genau
/// (bei 48 kHz 1,3 ms) eingeplant. Gleich der Blockgröße von rustysynth.
pub const EVENT_BLOCK: usize = 64;

/// Sequencer + Play/Pause + Tempo. Die Song-Position wächst nur mit gerenderten Samples:
/// `song_dt = frames / sample_rate × speed`. Das Tempo ändert also nur, wie schnell der
/// Sequencer läuft; die Tonhöhe bleibt, weil der Synth die Noten neu spielt.
pub struct Transport {
    seq: Sequencer,
    playing: bool,
    speed: f64,
}

impl Transport {
    pub fn new(seq: Sequencer) -> Transport {
        Transport {
            seq,
            playing: false,
            speed: 1.0,
        }
    }

    pub fn position(&self) -> f64 {
        self.seq.position()
    }
    pub fn is_playing(&self) -> bool {
        self.playing
    }
    pub fn speed(&self) -> f64 {
        self.speed
    }
    #[cfg(test)]
    pub fn sequencer(&self) -> &Sequencer {
        &self.seq
    }

    pub fn apply(&mut self, command: Command, synth: &mut impl Synth) {
        let out = &mut |e| synth.midi(e);
        match command {
            Command::Play if !self.playing => {
                // Was an der Position klingt, neu anschlagen (wurde bei Pause losgelassen).
                let pos = self.seq.position();
                self.seq.seek(pos, out);
                self.playing = true;
            }
            Command::Pause(pos) if self.playing => {
                self.seq.release_all(out);
                self.seq.set_position(pos);
                self.playing = false;
            }
            Command::Play | Command::Pause(_) => {}
            Command::Seek(pos) => {
                self.seq.seek(pos, out);
                if !self.playing {
                    // Pausiert soll nichts klingen; der Zustand (Instrumente) ist aber gesetzt.
                    self.seq.release_all(out);
                }
            }
            Command::SetSpeed(speed) => {
                if speed.is_finite() {
                    self.speed = speed.clamp(0.05, 4.0);
                }
            }
            Command::SetVoiceGain { voice, gain } => self.seq.set_voice_gain(voice, gain, out),
        }
    }

    /// Rendert `left.len()` Frames (in Häppchen zu [`EVENT_BLOCK`]) und rückt die Position
    /// entsprechend vor. Pausiert klingt nur nach, was noch ausschwingt.
    pub fn render(
        &mut self,
        sample_rate: f64,
        synth: &mut impl Synth,
        left: &mut [f32],
        right: &mut [f32],
    ) {
        let mut done = 0;
        while done < left.len() {
            let n = EVENT_BLOCK.min(left.len() - done);
            if self.playing {
                let song_dt = n as f64 / sample_rate * self.speed;
                self.seq.advance(song_dt, &mut |e| synth.midi(e));
            }
            synth.render(&mut left[done..done + n], &mut right[done..done + n]);
            done += n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paused_clock_stands_still() {
        let c = VirtualClock::new();
        c.set_time(5.0);
        assert_eq!(c.position(), 0.0);
        assert!(!c.is_playing());
    }

    #[test]
    fn play_pause_seek_and_speed() {
        let c = VirtualClock::new();
        c.set_time(1.0);
        c.play();
        c.set_time(3.0);
        assert_eq!(c.position(), 2.0);

        c.set_speed(0.5); // ab hier halb so schnell, ohne Sprung
        assert_eq!(c.position(), 2.0);
        c.set_time(5.0);
        assert_eq!(c.position(), 3.0);

        c.pause();
        c.set_time(9.0);
        assert_eq!(c.position(), 3.0);

        c.seek(10.0);
        assert_eq!(c.position(), 10.0);
        c.play();
        c.set_time(10.0);
        assert_eq!(c.position(), 10.5);
        assert_eq!(c.speed(), 0.5);
    }

    #[test]
    fn toggle_flips_playing() {
        let c = VirtualClock::new();
        c.toggle();
        assert!(c.is_playing());
        c.toggle();
        assert!(!c.is_playing());
    }

    #[test]
    fn switch_clock_hands_over_position_speed_and_play_state() {
        let first = std::sync::Arc::new(VirtualClock::new());
        let second = std::sync::Arc::new(VirtualClock::new());
        let clock = SwitchClock::new(first.clone());
        clock.set_speed(0.5);
        clock.play();
        first.set_time(4.0);
        assert_eq!(clock.position(), 2.0);

        second.set_time(100.0);
        clock.switch_to(second.clone());
        assert!(!first.is_playing(), "alte Uhr angehalten");
        assert_eq!(clock.position(), 2.0, "kein Sprung");
        assert!(clock.is_playing());
        assert_eq!(clock.speed(), 0.5);
        second.set_time(102.0);
        assert_eq!(clock.position(), 3.0);

        clock.pause();
        clock.switch_to(first.clone());
        assert!(!clock.is_playing());
        assert_eq!(clock.position(), 3.0);
    }

    #[test]
    fn wall_clock_advances_while_playing() {
        let c = WallClock::new();
        c.play();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let p = c.position();
        assert!((0.015..1.0).contains(&p), "{p}");
        c.pause();
        let p = c.position();
        std::thread::sleep(std::time::Duration::from_millis(10));
        assert_eq!(c.position(), p);
    }

    // ─────────── Sequencer ───────────

    use crate::song::{ControlEvent, Note, Voice};

    /// (midi, start, dauer, stimme, kanal)
    fn song(notes: &[(u8, f64, f64, usize, u8)], controls: &[(f64, u8, ControlKind)]) -> Song {
        let notes: Vec<Note> = notes
            .iter()
            .map(|&(midi, start_s, duration_s, voice, channel)| Note {
                midi,
                start_s,
                duration_s,
                velocity: 100,
                voice,
                channel,
            })
            .collect();
        let voices = notes.iter().map(|n| n.voice).max().map_or(0, |v| v + 1);
        Song {
            voices: (0..voices).map(|i| Voice::for_test(i, 0, 0)).collect(),
            duration_s: notes.iter().map(Note::end_s).fold(0.0, f64::max),
            notes,
            controls: controls
                .iter()
                .map(|&(time_s, channel, kind)| ControlEvent {
                    time_s,
                    channel,
                    kind,
                })
                .collect(),
            beats: Vec::new(),
        }
    }

    fn on(channel: u8, key: u8, velocity: u8) -> MidiEvent {
        MidiEvent::NoteOn {
            channel,
            key,
            velocity,
        }
    }
    fn off(channel: u8, key: u8) -> MidiEvent {
        MidiEvent::NoteOff { channel, key }
    }
    fn program(channel: u8, p: u8) -> MidiEvent {
        MidiEvent::Control {
            channel,
            kind: ControlKind::Program(p),
        }
    }

    fn advance(seq: &mut Sequencer, dt: f64) -> Vec<MidiEvent> {
        let mut v = Vec::new();
        seq.advance(dt, &mut |e| v.push(e));
        v
    }
    fn seek(seq: &mut Sequencer, pos: f64) -> Vec<MidiEvent> {
        let mut v = Vec::new();
        seq.seek(pos, &mut |e| v.push(e));
        v
    }

    /// C4 0–2 s (Spur 0, Programm 0→ Klavier), E4 1–1,5 s (Spur 1, Kanal 1, Streicher),
    /// Snare bei 1 s auf Kanal 10 (Index 9).
    fn demo() -> Sequencer {
        Sequencer::new(&song(
            &[
                (60, 0.0, 2.0, 0, 0),
                (64, 1.0, 0.5, 1, 1),
                (38, 1.0, 0.1, 1, 9),
            ],
            &[
                (0.0, 0, ControlKind::Program(0)),
                (0.0, 1, ControlKind::Program(48)),
                (1.2, 1, ControlKind::Program(40)),
            ],
        ))
    }

    #[test]
    fn advance_emits_events_in_order_within_the_window() {
        let mut s = demo();
        assert_eq!(
            advance(&mut s, 0.5),
            [program(0, 0), program(1, 48), on(0, 60, 100)]
        );
        assert_eq!(advance(&mut s, 0.5), []); // [0,5; 1,0): nichts, 1,0 gehört zum nächsten Fenster
        // Zweierpotenz-Schritte, damit die Summen exakt sind.
        assert_eq!(
            advance(&mut s, 0.125),
            [on(1, 64, 100), on(9, 38, 100), off(9, 38)]
        );
        assert_eq!(advance(&mut s, 0.375), [program(1, 40)]); // E4 endet bei 1,5 = Fensterende
        assert_eq!(advance(&mut s, 0.25), [off(1, 64)]);
        assert_eq!(advance(&mut s, 10.0), [off(0, 60)]);
        assert_eq!(advance(&mut s, 1.0), []);
        assert!((s.position() - 12.75).abs() < 1e-9);
    }

    #[test]
    fn drums_stay_on_channel_ten() {
        let mut s = demo();
        let events = advance(&mut s, 1.05);
        assert!(events.contains(&on(9, 38, 100)), "{events:?}");
    }

    #[test]
    fn small_steps_emit_every_event_exactly_once() {
        let mut big = demo();
        let mut small = demo();
        let all = advance(&mut big, 3.0);
        let mut pieces = Vec::new();
        for _ in 0..3000 {
            pieces.extend(advance(&mut small, 0.001));
        }
        assert_eq!(pieces, all);
    }

    #[test]
    fn note_off_comes_before_a_restrike_of_the_same_key() {
        let mut s = Sequencer::new(&song(&[(60, 0.0, 1.0, 0, 0), (60, 1.0, 1.0, 0, 0)], &[]));
        advance(&mut s, 0.5);
        assert_eq!(advance(&mut s, 1.0), [off(0, 60), on(0, 60, 100)]);
    }

    #[test]
    fn seek_into_held_notes_restrikes_them_and_restores_instruments() {
        let mut s = demo();
        advance(&mut s, 0.2);
        // Bei 1,3 s klingen C4 (seit 0) und E4 (seit 1,0); die Snare ist schon vorbei.
        // Kanal 1 hat inzwischen Programm 40.
        assert_eq!(
            seek(&mut s, 1.3),
            [
                MidiEvent::Reset,
                program(0, 0),
                program(1, 48),
                program(1, 40),
                on(0, 60, 100),
                on(1, 64, 100),
            ]
        );
        // Die neu angeschlagenen Noten enden regulär, die Snare kommt nicht nochmal.
        assert_eq!(advance(&mut s, 0.3), [off(1, 64)]);
        assert_eq!(advance(&mut s, 0.5), [off(0, 60)]);
    }

    #[test]
    fn seek_backwards_replays_and_never_sends_stray_note_offs() {
        let mut s = demo();
        advance(&mut s, 3.0);
        assert_eq!(seek(&mut s, 0.0), [MidiEvent::Reset]);
        // Was genau an der Seek-Position beginnt, kommt mit dem nächsten advance.
        assert_eq!(
            advance(&mut s, 0.1),
            [program(0, 0), program(1, 48), on(0, 60, 100)]
        );
        // Seek an eine Stelle, an der nichts klingt: danach keine NoteOffs für alte Noten.
        seek(&mut s, 5.0);
        assert_eq!(advance(&mut s, 1.0), []);
    }

    #[test]
    fn seek_exactly_to_a_note_end_does_not_restrike_it() {
        let mut s = demo();
        let events = seek(&mut s, 1.5); // E4 endet genau hier
        assert!(!events.contains(&on(1, 64, 100)), "{events:?}");
        assert!(events.contains(&on(0, 60, 100)));
    }

    #[test]
    fn long_notes_far_before_the_seek_position_are_found() {
        let mut notes = vec![(36, 0.0, 30.0, 0, 0)];
        notes.extend((0..200).map(|i| (72, 0.1 * f64::from(i), 0.05, 0, 0)));
        let mut s = Sequencer::new(&song(&notes, &[]));
        assert_eq!(seek(&mut s, 25.0), [MidiEvent::Reset, on(0, 36, 100)]);
    }

    #[test]
    fn voice_gain_scales_velocity_and_mutes() {
        let mut s = demo();
        let mut out = Vec::new();
        s.set_voice_gain(1, 0.5, &mut |e| out.push(e));
        assert!(out.is_empty());
        let events = advance(&mut s, 1.05);
        assert!(events.contains(&on(1, 64, 50)), "{events:?}");
        assert!(events.contains(&on(0, 60, 100)));
        // Stumm schalten: klingende Noten der Spur (E4, Snare) gehen aus, C4 nicht.
        s.set_voice_gain(1, 0.0, &mut |e| out.push(e));
        assert_eq!(out, [off(1, 64), off(9, 38)]);
        // Kein doppeltes NoteOff am regulären Ende, keine neuen Noten der Spur.
        assert_eq!(advance(&mut s, 0.5), [program(1, 40)]);
        assert_eq!(
            seek(&mut s, 1.05),
            [
                MidiEvent::Reset,
                program(0, 0),
                program(1, 48),
                on(0, 60, 100)
            ]
        );
        assert_eq!(s.voice_gain(1), Some(0.0));
        assert_eq!(s.voice_gain(7), None);
    }

    #[test]
    fn quiet_gain_never_turns_a_note_into_a_note_off() {
        let mut s = Sequencer::new(&song(&[(60, 0.0, 1.0, 0, 0)], &[]));
        s.set_voice_gain(0, 0.001, &mut |_| {});
        assert_eq!(advance(&mut s, 0.1), [on(0, 60, 1)]);
    }

    // ─────────── Transport ───────────

    /// Zählt Samples und merkt sich, nach wie vielen Samples welches Event kam.
    #[derive(Default)]
    struct FakeSynth {
        rendered: usize,
        log: Vec<(usize, MidiEvent)>,
    }

    impl Synth for FakeSynth {
        fn midi(&mut self, event: MidiEvent) {
            self.log.push((self.rendered, event));
        }
        fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
            assert_eq!(left.len(), right.len());
            self.rendered += left.len();
        }
    }

    const SR: f64 = 48_000.0;

    fn render_seconds(t: &mut Transport, synth: &mut FakeSynth, seconds: f64) {
        let frames = (seconds * SR) as usize;
        let mut buf = vec![0.0; 512];
        let mut right = vec![0.0; 512];
        let mut done = 0;
        while done < frames {
            let n = 512.min(frames - done);
            t.render(SR, synth, &mut buf[..n], &mut right[..n]);
            done += n;
        }
    }

    fn note_on_times(synth: &FakeSynth) -> Vec<(f64, u8)> {
        synth
            .log
            .iter()
            .filter_map(|&(at, e)| match e {
                MidiEvent::NoteOn { key, .. } => Some((at as f64 / SR, key)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn paused_transport_renders_but_does_not_move() {
        let mut t = Transport::new(demo());
        let mut synth = FakeSynth::default();
        render_seconds(&mut t, &mut synth, 1.0);
        assert_eq!(t.position(), 0.0);
        assert_eq!(synth.rendered, 48_000);
        assert!(synth.log.is_empty());
    }

    #[test]
    fn position_is_rendered_samples_times_speed() {
        let mut t = Transport::new(demo());
        let mut synth = FakeSynth::default();
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 2.0);
        assert!((t.position() - 2.0).abs() < 1e-9);

        t.apply(Command::SetSpeed(0.25), &mut synth);
        render_seconds(&mut t, &mut synth, 2.0);
        assert!((t.position() - 2.5).abs() < 1e-9, "{}", t.position());
    }

    #[test]
    fn at_25_percent_notes_come_four_times_later_at_the_same_pitch() {
        let mut t = Transport::new(Sequencer::new(&song(
            &[
                (60, 0.0, 0.5, 0, 0),
                (67, 0.5, 0.5, 0, 0),
                (72, 1.0, 0.5, 0, 0),
            ],
            &[],
        )));
        let mut synth = FakeSynth::default();
        t.apply(Command::SetSpeed(0.25), &mut synth);
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 5.0);
        let block = EVENT_BLOCK as f64 / SR;
        let times = note_on_times(&synth);
        let keys: Vec<u8> = times.iter().map(|&(_, k)| k).collect();
        assert_eq!(keys, [60, 67, 72], "gleiche Tonhöhen, nur später");
        // Ein Event kommt am Anfang seines 64er-Blocks: höchstens einen Block früh, nie spät.
        let in_block =
            |at: f64, expected: f64| at <= expected + 1e-9 && at > expected - block - 1e-9;
        for (&(at, _), expected) in times.iter().zip([0.0, 2.0, 4.0]) {
            assert!(in_block(at, expected), "{at} statt {expected}");
        }
        // NoteOff der ersten Note nach 0,5 Song-s = 2 s Audio.
        let first_off = synth
            .log
            .iter()
            .find(|(_, e)| *e == off(0, 60))
            .map(|&(at, _)| at as f64 / SR)
            .unwrap();
        assert!(in_block(first_off, 2.0), "{first_off}");
    }

    #[test]
    fn events_are_placed_on_64_sample_blocks() {
        let mut t = Transport::new(Sequencer::new(&song(&[(60, 0.01, 0.5, 0, 0)], &[])));
        let mut synth = FakeSynth::default();
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 0.1);
        // 0,01 s = 480 Samples: das Event fällt in den Block ab 448 und wird davor gesendet.
        assert_eq!(note_on_times(&synth), [(448.0 / SR, 60)]);
    }

    #[test]
    fn pause_releases_and_play_restrikes_held_notes() {
        let mut t = Transport::new(demo());
        let mut synth = FakeSynth::default();
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 0.5);
        synth.log.clear();
        t.apply(Command::Pause(0.5), &mut synth);
        t.apply(Command::Pause(0.2), &mut synth); // doppelt: keine Wirkung
        assert_eq!(t.position(), 0.5);
        assert_eq!(
            synth.log.iter().map(|l| l.1).collect::<Vec<_>>(),
            [off(0, 60)]
        );
        synth.log.clear();
        t.apply(Command::Play, &mut synth);
        let events: Vec<_> = synth.log.iter().map(|l| l.1).collect();
        assert_eq!(
            events,
            [
                MidiEvent::Reset,
                program(0, 0),
                program(1, 48),
                on(0, 60, 100)
            ]
        );
    }

    /// Pause übernimmt die Position der UI (hinter dem Sequencer). Play schlägt dort wieder an,
    /// und was zwischen Anzeige und Sequencer schon gespielt war, kommt erneut.
    #[test]
    fn pause_takes_the_position_the_ui_shows() {
        let mut t = Transport::new(Sequencer::new(&song(
            &[(60, 0.0, 1.0, 0, 0), (64, 1.0, 1.0, 0, 0)],
            &[],
        )));
        let mut synth = FakeSynth::default();
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 1.02); // Sequencer bei 1,02, E4 schon angeschlagen
        synth.log.clear();
        t.apply(Command::Pause(0.99), &mut synth); // UI zeigt wegen der Latenz noch 0,99
        assert_eq!(t.position(), 0.99);
        assert_eq!(
            synth.log.iter().map(|l| l.1).collect::<Vec<_>>(),
            [off(0, 64)]
        );
        render_seconds(&mut t, &mut synth, 0.5);
        assert_eq!(t.position(), 0.99, "pausiert bleibt sie stehen");
        synth.log.clear();
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 0.05);
        let events: Vec<_> = synth.log.iter().map(|l| l.1).collect();
        // C4 klingt bei 0,99 noch: neu anschlagen; E4 (ab 1,0) kommt regulär nochmal.
        assert_eq!(
            events,
            [MidiEvent::Reset, on(0, 60, 100), off(0, 60), on(0, 64, 100)]
        );
    }

    #[test]
    fn seek_while_paused_is_silent() {
        let mut t = Transport::new(demo());
        let mut synth = FakeSynth::default();
        t.apply(Command::Seek(1.3), &mut synth);
        assert!(!t.is_playing());
        assert_eq!(t.position(), 1.3);
        let events: Vec<_> = synth.log.iter().map(|l| l.1).collect();
        // Zustand hergestellt, angeschlagene Noten gleich wieder losgelassen.
        assert_eq!(events.last(), Some(&off(1, 64)));
        assert!(!t.sequencer().sounding.iter().any(|&s| s));
    }

    #[test]
    fn voice_gain_command_reaches_the_sequencer() {
        let mut t = Transport::new(demo());
        let mut synth = FakeSynth::default();
        t.apply(
            Command::SetVoiceGain {
                voice: 0,
                gain: 0.0,
            },
            &mut synth,
        );
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 0.5);
        assert!(note_on_times(&synth).is_empty(), "Stimme 0 ist stumm");
        assert_eq!(t.sequencer().voice_gain(0), Some(0.0));
    }

    #[test]
    fn speed_is_sanitized() {
        let mut t = Transport::new(demo());
        let mut synth = FakeSynth::default();
        t.apply(Command::SetSpeed(f64::NAN), &mut synth);
        assert_eq!(t.speed(), 1.0);
        t.apply(Command::SetSpeed(0.0), &mut synth);
        assert_eq!(t.speed(), 0.05);
    }
}
