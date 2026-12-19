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
//! - [`LoopSpan`]: Loop A–B. Der Sequencer bricht an B sample-genau auf A um, die Anker tragen
//!   den aktiven Loop und falten ihre Extrapolation (siehe [[0008-loop-und-fortschrittsleiste]]).
//! - Warte-Modus: Mit einem [`WaitPlan`] hält die Uhr vor jedem Haltepunkt, bis seine Tasten
//!   angeschlagen sind (`practice::Waiter`). Der `Transport` hält sample-genau, die Anker tragen
//!   die Grenze als `until` (siehe [[0012-midi-keyboard-und-warte-modus]]).

use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::practice::{self, WaitPlan, Waiter};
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
    /// Loop A–B (oder keiner). Greift, wenn die Position vor B liegt (siehe [`LoopSpan`]).
    fn set_loop(&self, span: Option<LoopSpan>);
    /// Der eingestellte Loop, ob gerade aktiv oder nicht.
    fn loop_span(&self) -> Option<LoopSpan>;
    /// Ein Loop ist aktiv: Die Position bricht an seinem Ende um (also kein Songende).
    fn is_looping(&self) -> bool;
    /// Warte-Modus: Haltepunkte (`None` = aus). Ab jetzt hält die Uhr vor jedem, bis seine
    /// Tasten angeschlagen sind ([`Clock::note_input`]).
    fn set_wait(&self, plan: Option<Arc<WaitPlan>>);
    /// Der eingestellte Plan (für [`SwitchClock::switch_to`]).
    fn wait_plan(&self) -> Option<Arc<WaitPlan>>;
    /// Ein Ton vom MIDI-Keyboard (`velocity` 0 = losgelassen). `sound`: über die App spielen
    /// (nur mit Ton wirksam). Zählt für den Warte-Modus.
    fn note_input(&self, key: u8, velocity: u8, sound: bool);
    /// Latenz-Ausgleich für ein externes Gerät: Die Anzeige läuft um so viele Sekunden hinter
    /// der Uhr her. Nur die Audio-Uhr kennt ihn.
    fn set_display_delay(&self, _delay_s: f64) {}
    fn display_delay(&self) -> f64 {
        0.0
    }

    fn toggle(&self) {
        if self.is_playing() {
            self.pause()
        } else {
            self.play()
        }
    }
}

/// Kürzester Loop (Song-Sekunden). Kürzere Bereiche gelten nicht als Loop.
pub const MIN_LOOP_S: f64 = 0.05;

/// Loop A–B in Song-Sekunden, `end > start`.
///
/// **Aktiv** ist ein Loop, wenn die Position beim Beginn eines Abschnitts (Play, Seek, Pause,
/// Loop setzen) vor `end` lag; dann bricht sie an `end` auf `start` um. Wer hinter `end`
/// springt, spielt normal weiter. Sequencer, Audio-Anker und die UI-Uhren wenden dieselbe
/// Regel an, damit Ton und Bild zusammenbleiben.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoopSpan {
    pub start: f64,
    pub end: f64,
}

impl LoopSpan {
    /// `None`, wenn der Bereich kürzer als [`MIN_LOOP_S`] oder nicht endlich ist.
    pub fn new(start: f64, end: f64) -> Option<LoopSpan> {
        let start = start.max(0.0);
        (start.is_finite() && end.is_finite() && end - start >= MIN_LOOP_S)
            .then_some(LoopSpan { start, end })
    }

    pub fn len(&self) -> f64 {
        self.end - self.start
    }

    /// Lineare (ungefaltete) Position → Position im Song: unverändert vor `end`, danach
    /// periodisch in `[start, end)`.
    pub fn fold(&self, x: f64) -> f64 {
        if x < self.end {
            x
        } else {
            self.start + (x - self.end).rem_euclid(self.len())
        }
    }

    pub fn contains(&self, x: f64) -> bool {
        (self.start..self.end).contains(&x)
    }

    /// Der Loop greift für einen Abschnitt, der bei `pos` beginnt.
    pub fn engages_at(span: Option<LoopSpan>, pos: f64) -> Option<LoopSpan> {
        span.filter(|l| pos < l.end)
    }
}

/// Bezugspunkt: Bei Uhrzeit `at` war die Position `pos`; seitdem läuft sie mit `speed`,
/// falls `playing`. Jede Zustandsänderung setzt einen neuen Anker, so gibt es keine Sprünge.
/// Auch das Format, in dem der Audio-Thread seine Position veröffentlicht; dort ist `pos`
/// **linear** (ohne Loop-Umbruch gezählt), hier auf der UI-Seite schon gefaltet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClockAnchor {
    pub pos: f64,
    pub at: f64,
    pub speed: f64,
    pub playing: bool,
    /// Aktiver Loop: Die Position wird mit [`LoopSpan::fold`] gefaltet.
    pub looping: Option<LoopSpan>,
    /// Warte-Modus: Weiter als bis hierher (in denselben Koordinaten wie `pos`, vor dem Falten)
    /// läuft die Position nicht, der nächste Haltepunkt. ∞ = keiner.
    pub until: f64,
}

impl ClockAnchor {
    pub const START: ClockAnchor = ClockAnchor {
        pos: 0.0,
        at: 0.0,
        speed: 1.0,
        playing: false,
        looping: None,
        until: f64::INFINITY,
    };

    pub fn position(&self, now: f64) -> f64 {
        self.fold(self.linear(now))
    }

    /// Ungefaltete Position bei `now`, höchstens `until`.
    pub fn linear(&self, now: f64) -> f64 {
        let linear = if self.playing {
            self.pos + (now - self.at).max(0.0) * self.speed
        } else {
            self.pos
        };
        linear.min(self.until)
    }

    /// Lineare Position → Song-Position mit dem aktiven Loop.
    pub fn fold(&self, linear: f64) -> f64 {
        self.looping.map_or(linear, |l| l.fold(linear))
    }

    /// Derselbe Anker mit dem Loop `span`, aktiv nur, wenn `pos` vor dessen Ende liegt. Nach
    /// jeder Änderung aufrufen (`pos` ist dann schon gefaltet).
    pub fn engage(&self, span: Option<LoopSpan>) -> ClockAnchor {
        ClockAnchor {
            looping: LoopSpan::engages_at(span, self.pos),
            ..*self
        }
    }

    /// Neuer Anker bei `now`, der an der aktuellen Position weiterläuft.
    pub fn rebase(&self, now: f64) -> ClockAnchor {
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

/// Song-Sekunden von `pos` bis zur nächsten Stelle, an der der Warte-Modus hält, über einen
/// aktiven Loop hinweg (nach dem Umbruch ist nichts angeschlagen, es hält am ersten Haltepunkt in
/// [A, B)). `pos` darf auf oder hinter B liegen (Umbruch steht an). ∞ = hält nirgends.
pub fn hold_distance(pos: f64, looping: Option<LoopSpan>, waiter: &Waiter) -> f64 {
    if !waiter.is_active() {
        return f64::INFINITY;
    }
    let after_wrap = |l: LoopSpan| waiter.first_gate_in(l.start, l.end);
    let d = match looping {
        Some(l) if pos >= l.end => {
            after_wrap(l).map_or(f64::INFINITY, |g| g - l.start - (pos - l.end))
        }
        Some(l) => match waiter.barrier() {
            Some(b) if b < l.end => b - pos,
            _ => after_wrap(l).map_or(f64::INFINITY, |g| (l.end - pos) + (g - l.start)),
        },
        None => waiter.barrier().map_or(f64::INFINITY, |b| b - pos),
    };
    d.max(0.0)
}

/// Zustand einer Anker-Uhr: Anker, eingestellter Loop, Warte-Modus.
struct Anchored {
    anchor: ClockAnchor,
    span: Option<LoopSpan>,
    waiter: Waiter,
}

impl Anchored {
    /// Warte-Modus: Position bis `now` nachziehen. Haltepunkte, über die sie gelaufen ist, sind
    /// passiert (sie waren frei, sonst stünde sie davor), ein Loop-Umbruch setzt den `Waiter`
    /// auf A. Danach steht der Anker auf (Position, `now`) mit neuer Grenze. Ohne Warte-Modus
    /// nichts (der Anker bleibt, wie er ist).
    fn sync(&mut self, now: f64) {
        if !self.waiter.is_active() {
            return;
        }
        let a = self.anchor;
        let linear = a.linear(now);
        if let Some(l) = a.looping
            && linear >= l.end
        {
            self.waiter.seek(l.start);
        }
        let pos = a.fold(linear);
        self.waiter.advance_to(pos, practice::window(a.speed));
        self.anchor = ClockAnchor { pos, at: now, ..a };
        self.bound();
    }

    /// `until` neu: nächster Haltepunkt ab der Anker-Position.
    fn bound(&mut self) {
        let a = &mut self.anchor;
        a.until = a.pos + hold_distance(a.pos, a.looping, &self.waiter);
    }
}

/// Anker plus Zeitquelle; `WallClock` und `VirtualClock` unterscheiden sich nur in `now`.
struct AnchoredClock<F> {
    now: F,
    state: Mutex<Anchored>,
}

impl<F: Fn() -> f64 + Send + Sync> AnchoredClock<F> {
    fn new(now: F) -> Self {
        AnchoredClock {
            now,
            state: Mutex::new(Anchored {
                anchor: ClockAnchor::START,
                span: None,
                waiter: Waiter::default(),
            }),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, Anchored> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn anchor(&self) -> ClockAnchor {
        self.state().anchor
    }

    /// Neuer Anker; danach entscheidet [`ClockAnchor::engage`] neu, ob der Loop greift.
    /// `seeks`: Die Position springt, der Warte-Modus fängt dort neu an.
    fn update(&self, seeks: bool, f: impl FnOnce(&ClockAnchor, f64) -> ClockAnchor) {
        let now = (self.now)();
        let mut state = self.state();
        state.sync(now);
        let span = state.span;
        state.anchor = f(&state.anchor, now).engage(span);
        if seeks {
            let pos = state.anchor.pos;
            state.waiter.seek(pos);
        }
        state.bound();
    }
}

impl<F: Fn() -> f64 + Send + Sync> Clock for AnchoredClock<F> {
    fn position(&self) -> f64 {
        let now = (self.now)();
        let mut state = self.state();
        state.sync(now);
        state.anchor.position(now)
    }
    fn is_playing(&self) -> bool {
        self.anchor().playing
    }
    fn speed(&self) -> f64 {
        self.anchor().speed
    }
    fn play(&self) {
        self.update(false, |a, now| a.play(now));
    }
    fn pause(&self) {
        self.update(false, |a, now| a.pause(now));
    }
    fn seek(&self, pos_s: f64) {
        self.update(true, |a, now| a.seek(now, pos_s));
    }
    fn set_speed(&self, speed: f64) {
        self.update(false, |a, now| a.set_speed(now, speed));
    }
    fn set_loop(&self, span: Option<LoopSpan>) {
        let now = (self.now)();
        let mut state = self.state();
        state.sync(now);
        state.span = span;
        state.anchor = state.anchor.rebase(now).engage(span);
        state.bound();
    }
    fn loop_span(&self) -> Option<LoopSpan> {
        self.state().span
    }
    fn is_looping(&self) -> bool {
        self.anchor().looping.is_some()
    }
    fn set_wait(&self, plan: Option<Arc<WaitPlan>>) {
        let now = (self.now)();
        let mut state = self.state();
        state.sync(now);
        state.anchor = state.anchor.rebase(now);
        let pos = state.anchor.pos;
        state.waiter.set_plan(plan, pos);
        state.bound();
    }
    fn wait_plan(&self) -> Option<Arc<WaitPlan>> {
        self.state().waiter.plan().cloned()
    }
    /// Zählt für den Warte-Modus. Gibt der Anschlag den Haltepunkt frei, an dem die Uhr steht,
    /// läuft sie ab jetzt weiter (der Anker steht nach `sync` auf jetzt).
    fn note_input(&self, key: u8, velocity: u8, _sound: bool) {
        let now = (self.now)();
        let mut state = self.state();
        if !state.waiter.is_active() || velocity == 0 {
            return;
        }
        state.sync(now);
        let (pos, speed) = (state.anchor.pos, state.anchor.speed);
        state.waiter.press(key, pos, practice::window(speed));
        state.bound();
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
            fn set_loop(&self, span: Option<LoopSpan>) { self.$($field)+.set_loop(span) }
            fn loop_span(&self) -> Option<LoopSpan> { self.$($field)+.loop_span() }
            fn is_looping(&self) -> bool { self.$($field)+.is_looping() }
            fn set_wait(&self, plan: Option<Arc<WaitPlan>>) { self.$($field)+.set_wait(plan) }
            fn wait_plan(&self) -> Option<Arc<WaitPlan>> { self.$($field)+.wait_plan() }
            fn note_input(&self, key: u8, velocity: u8, sound: bool) {
                self.$($field)+.note_input(key, velocity, sound)
            }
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

    /// Wechselt zu `next` und übergibt Tempo, Loop, Warte-Plan, Position und Play/Pause: Die
    /// neue Uhr macht dort weiter, wo die alte gerade steht (die alte wird angehalten).
    /// Angeschlagene Tasten eines Haltepunkts gehen dabei verloren.
    /// Gibt die alte Uhr zurück (angehalten), damit sie der Aufrufer fallen lässt, wann er
    /// will (siehe `retire_clock` in `main`).
    pub fn switch_to(&self, next: std::sync::Arc<dyn Clock>) -> std::sync::Arc<dyn Clock> {
        let mut inner = self.inner.write().unwrap_or_else(|e| e.into_inner());
        let old = inner.clone();
        let playing = old.is_playing();
        if playing {
            old.pause();
        }
        next.set_speed(old.speed());
        next.set_loop(old.loop_span());
        next.set_wait(old.wait_plan());
        next.seek(old.position());
        if playing {
            next.play();
        }
        *inner = next;
        old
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
    fn set_loop(&self, span: Option<LoopSpan>) {
        self.current().set_loop(span)
    }
    fn loop_span(&self) -> Option<LoopSpan> {
        self.current().loop_span()
    }
    fn is_looping(&self) -> bool {
        self.current().is_looping()
    }
    fn set_wait(&self, plan: Option<Arc<WaitPlan>>) {
        self.current().set_wait(plan)
    }
    fn wait_plan(&self) -> Option<Arc<WaitPlan>> {
        self.current().wait_plan()
    }
    fn note_input(&self, key: u8, velocity: u8, sound: bool) {
        self.current().note_input(key, velocity, sound)
    }
    fn set_display_delay(&self, delay_s: f64) {
        self.current().set_display_delay(delay_s)
    }
    fn display_delay(&self) -> f64 {
        self.current().display_delay()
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
    /// Loop-Umbruch: Instrumente (Bank Select + Program Change) aller benutzten Kanäle neu
    /// senden. Nur für ein externes Gerät (`midi_out`), der interne Synth ignoriert es.
    Chase,
    /// Pause oder Haltepunkt: All Notes Off auf allen benutzten Kanälen. Die Noten hat der
    /// Sequencer schon einzeln losgelassen; das ist die Sicherung für ein externes Gerät
    /// (`midi_out`), der interne Synth ignoriert es.
    AllNotesOff,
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

/// Regler pro Kanal: Controller 0–119, dann Pitch Bend, zuletzt Program (so kommt beim
/// Wiederherstellen Bank Select vor Program Change).
const SLOTS_PER_CHANNEL: usize = 122;
const CONTROL_SLOTS: usize = 16 * SLOTS_PER_CHANNEL;

/// Slot eines Reglers, `None` für Kanäle ≥ 16.
fn control_slot(channel: u8, kind: ControlKind) -> Option<usize> {
    let index = match kind {
        ControlKind::Controller { controller, .. } => usize::from(controller.min(119)),
        ControlKind::PitchBend(_) => 120,
        ControlKind::Program(_) => 121,
    };
    (channel < 16).then(|| usize::from(channel) * SLOTS_PER_CHANNEL + index)
}

/// RPN/NRPN-Auswahl und Data Entry: Folgen, deren Reihenfolge zählt. Ein einzelner
/// zurückgesetzter Wert (z. B. Data Entry 0 bei gewähltem RPN 0) verstellte den Pitch-Bend-
/// Bereich. Diese Regler stellt der Loop nicht wieder her.
fn is_parameter_controller(controller: u8) -> bool {
    matches!(controller, 6 | 38 | 96..=101)
}

/// Grundwert eines Reglers (wie nach `Reset`), wenn er vor A nie gesetzt wurde.
fn control_default(slot: usize) -> Option<ControlKind> {
    match slot % SLOTS_PER_CHANNEL {
        121 => Some(ControlKind::Program(0)),
        120 => Some(ControlKind::PitchBend(8192)),
        c => {
            let controller = c as u8;
            let value = match controller {
                7 => 100,
                10 => 64,
                11 => 127,
                c if is_parameter_controller(c) => return None,
                _ => 0,
            };
            Some(ControlKind::Controller { controller, value })
        }
    }
}

/// CC7-Wert × Gain, gerundet (0–127).
fn scaled_volume(value: u8, gain: f32) -> u8 {
    (f32::from(value.min(127)) * gain.clamp(0.0, 1.0)).round() as u8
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
    /// Position; bei aktivem Loop kann sie zwischen zwei `advance` genau auf B stehen (der
    /// Umbruch kommt dann am Anfang des nächsten, siehe [`Self::advance`]).
    pos: f64,
    /// Eingestellter Loop.
    loop_span: Option<LoopSpan>,
    /// Der Loop greift im laufenden Abschnitt (siehe [`LoopSpan`]).
    engaged: bool,
    /// Regler-Werte, die beim Umbruch den Stand bei A herstellen (vorab angelegt, Kapazität
    /// [`CONTROL_SLOTS`]).
    restore: Vec<(u8, ControlKind)>,
    /// Arbeitsspeicher für [`Self::set_loop`]: letzter Wert vor A pro Slot, Slot in [A, B)
    /// geändert.
    slot_before: Vec<Option<ControlKind>>,
    slot_touched: Vec<bool>,
    /// Externes Gerät: Lautstärke pro Kanal über CC7 statt über die Velocity (siehe
    /// [`Sequencer::with_channel_volume`]).
    volume: Option<ChannelVolume>,
}

/// Lautstärke einer Stimme als CC7 ihres Kanals (externes Gerät, [[0013-externes-midi-geraet-als-klangquelle]]).
/// Die Velocity bleibt, wie sie im Song steht; gesendet wird `CC7 des Songs × Gain`.
#[derive(Debug, Clone)]
struct ChannelVolume {
    /// Kanal jeder Stimme (Index = Stimme).
    voice_channel: Vec<u8>,
    /// Letzter CC7 des Songs pro Kanal (Grundwert 100 wie nach `Reset`).
    song_cc7: [u8; 16],
    /// Kanäle, die seit dem letzten Seek einen CC7 bekommen haben (Bit = Kanal).
    sent: u16,
}

/// CC7 nach `Reset` (General MIDI).
const DEFAULT_VOLUME: u8 = 100;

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
            loop_span: None,
            engaged: false,
            restore: Vec::with_capacity(CONTROL_SLOTS),
            slot_before: vec![None; CONTROL_SLOTS],
            slot_touched: vec![false; CONTROL_SLOTS],
            volume: None,
        }
    }

    /// Für ein externes Gerät: Gains pro Stimme wirken über CC7 ihres Kanals (`round(CC7 des
    /// Songs × Gain)`), nicht über die Velocity. Stumm (Gain 0) heißt: Noten der Stimme werden
    /// nicht gesendet. `song` sollte schon auf eigene Kanäle pro Stimme verteilt sein
    /// (`midi_out::device_song`); teilen sich Stimmen einen Kanal, gilt der größte Gain.
    pub fn with_channel_volume(song: &Song) -> Sequencer {
        let mut seq = Sequencer::new(song);
        let mut voice_channel = vec![0u8; seq.gains.len()];
        for n in &song.notes {
            if let Some(c) = voice_channel.get_mut(n.voice) {
                *c = n.channel & 0x0f;
            }
        }
        seq.volume = Some(ChannelVolume {
            voice_channel,
            song_cc7: [DEFAULT_VOLUME; 16],
            sent: 0,
        });
        seq
    }

    /// Gain eines Kanals im CC7-Modus: der größte seiner Stimmen (1, wenn keine darauf liegt).
    fn channel_gain(&self, channel: u8) -> f32 {
        let Some(v) = &self.volume else {
            return 1.0;
        };
        v.voice_channel
            .iter()
            .zip(&self.gains)
            .filter(|(c, _)| **c == channel)
            .map(|(_, g)| *g)
            .reduce(f32::max)
            .unwrap_or(1.0)
    }

    /// Ein Regler an den Synth. Im CC7-Modus wird die Lautstärke mit dem Gain des Kanals
    /// skaliert (und der Wert des Songs gemerkt).
    fn control(&mut self, channel: u8, kind: ControlKind, out: &mut impl FnMut(MidiEvent)) {
        let kind = match (kind, self.volume.is_some()) {
            (
                ControlKind::Controller {
                    controller: 7,
                    value,
                },
                true,
            ) => {
                if let Some(v) = self.volume.as_mut() {
                    v.song_cc7[usize::from(channel & 0x0f)] = value;
                    v.sent |= 1 << (channel & 0x0f);
                }
                ControlKind::Controller {
                    controller: 7,
                    value: scaled_volume(value, self.channel_gain(channel)),
                }
            }
            _ => kind,
        };
        out(MidiEvent::Control { channel, kind });
    }

    /// CC7-Modus: Kanäle, deren Gain nicht 1 ist, bekommen ihre skalierte Lautstärke (nach
    /// `Reset` steht das Gerät auf dem ungeskalierten Grundwert).
    fn send_channel_volumes(&mut self, out: &mut impl FnMut(MidiEvent)) {
        let Some(v) = &self.volume else {
            return;
        };
        let mut channels: Vec<u8> = Vec::new();
        for &c in &v.voice_channel {
            if !channels.contains(&c) {
                channels.push(c);
            }
        }
        let (song_cc7, sent) = (v.song_cc7, v.sent);
        for c in channels {
            let gain = self.channel_gain(c);
            if gain < 1.0 && sent & (1 << c) == 0 {
                out(MidiEvent::Control {
                    channel: c,
                    kind: ControlKind::Controller {
                        controller: 7,
                        value: scaled_volume(song_cc7[usize::from(c)], gain),
                    },
                });
            }
        }
    }

    /// Aktuelle Position in Song-Sekunden (steht sie genau auf B eines aktiven Loops, ist das
    /// schon A).
    pub fn position(&self) -> f64 {
        match self.engaged_loop() {
            Some(l) => l.fold(self.pos),
            None => self.pos,
        }
    }

    /// Position ohne Falten: Bei aktivem Loop kann sie auf oder (nach einem Loop-Wechsel)
    /// hinter B liegen; der Umbruch kommt mit dem nächsten `advance`.
    pub fn unfolded_position(&self) -> f64 {
        self.pos
    }

    /// Der Loop, wenn er im laufenden Abschnitt greift.
    pub fn engaged_loop(&self) -> Option<LoopSpan> {
        self.loop_span.filter(|_| self.engaged)
    }

    /// Geht `song_dt` Song-Sekunden weiter und gibt alle Events in `[pos, pos + song_dt)` aus.
    /// Mit aktivem Loop: Events bis B, dann der Umbruch ([`Self::wrap`]), dann weiter ab A.
    /// Endet der Schritt genau auf B, kommt der Umbruch erst am Anfang des nächsten Aufrufs:
    /// Der `Transport` sendet Events am Anfang eines Render-Blocks, so fällt der Umbruch auf
    /// das Sample, an dem B erreicht ist.
    pub fn advance(&mut self, song_dt: f64, out: &mut impl FnMut(MidiEvent)) {
        let mut remaining = song_dt.max(0.0);
        loop {
            let Some(l) = self.engaged_loop() else {
                let end = self.pos + remaining;
                self.emit_until(end, out);
                self.pos = end;
                return;
            };
            if self.pos >= l.end {
                remaining += self.pos - l.end;
                self.wrap(l, out);
            }
            let end = self.pos + remaining;
            if end <= l.end {
                self.emit_until(end, out);
                self.pos = end;
                return;
            }
            self.emit_until(l.end, out);
            remaining = end - l.end;
            self.pos = l.end;
        }
    }

    fn emit_until(&mut self, end: f64, out: &mut impl FnMut(MidiEvent)) {
        while let Some(&event) = self.events.get(self.cursor) {
            if event.time >= end {
                break;
            }
            self.cursor += 1;
            self.emit(event.kind, out);
        }
    }

    /// Bis genau `target` vorrücken (Events < `target`), ohne Loop-Umbruch: `target` darf
    /// höchstens B eines aktiven Loops sein. Für den Warte-Modus, der genau vor einem
    /// Haltepunkt stehen muss (`pos + Abstand` träfe ihn nicht immer auf das Bit genau).
    pub fn advance_to(&mut self, target: f64, out: &mut impl FnMut(MidiEvent)) {
        debug_assert!(target >= self.pos, "advance_to rückwärts");
        debug_assert!(
            self.engaged_loop().is_none_or(|l| target <= l.end),
            "advance_to über B"
        );
        self.emit_until(target, out);
        self.pos = target;
    }

    /// Steht ein Umbruch an (Position auf oder hinter B eines aktiven Loops), jetzt umbrechen.
    /// `true`, wenn umgebrochen wurde.
    pub fn wrap_if_due(&mut self, out: &mut impl FnMut(MidiEvent)) -> bool {
        let Some(l) = self.engaged_loop() else {
            return false;
        };
        if self.pos < l.end {
            return false;
        }
        let over = self.pos - l.end;
        self.wrap(l, out);
        self.emit_until(self.pos + over, out);
        self.pos += over;
        true
    }

    /// Schlägt neu an, was an der Position klingt (Start davor, Ende danach). Nur gültig, wenn
    /// nichts klingt (nach [`Self::release_all`]); der Warte-Modus nach dem Halten.
    pub fn restrike_held(&mut self, out: &mut impl FnMut(MidiEvent)) {
        self.strike_held(self.pos, out);
    }

    /// Umbruch an B: klingende Noten mit NoteOff loslassen (kein `Reset`, damit sie
    /// ausklingen), Regler auf den Stand bei A, gehaltene Noten bei A neu anschlagen. Was genau
    /// auf A beginnt, kommt regulär über den Cursor.
    fn wrap(&mut self, l: LoopSpan, out: &mut impl FnMut(MidiEvent)) {
        self.release_all(out);
        // Erst die Instrumente der Stelle B (= bei A, außer sie ändern sich in [A, B)), dann
        // die Wiederherstellung der in [A, B) geänderten.
        out(MidiEvent::Chase);
        for i in 0..self.restore.len() {
            let (channel, kind) = self.restore[i];
            self.control(channel, kind, out);
        }
        self.strike_held(l.start, out);
        self.cursor = self.events.partition_point(|e| e.time < l.start);
        self.pos = l.start;
    }

    /// Schlägt an, was an `pos` klingt (Start vor `pos`, Ende danach).
    fn strike_held(&mut self, pos: f64, out: &mut impl FnMut(MidiEvent)) {
        let upto = self.notes.partition_point(|n| n.start < pos);
        let from = self.notes[..upto].partition_point(|n| n.start < pos - self.max_duration);
        for i in from..upto {
            if self.notes[i].end > pos {
                self.note_on(i, out);
            }
        }
    }

    /// Loop setzen (`None` = keiner). Greift, wenn `shown` vor B liegt: die Position, die die
    /// UI gerade zeigt. Der Sequencer ist dem Gehörten um Latenz + Puffer voraus und kann B
    /// schon hinter sich haben; dann bricht er beim nächsten `advance` sofort um. Steht ein
    /// Umbruch des alten Loops an (Position genau auf B), kommt er vorher. Bereitet die
    /// Regler-Wiederherstellung vor: Für jeden Regler, der in [A, B) geändert wird, der Wert
    /// vor A, sonst der Grundwert. Echtzeitsicher: nur vorab angelegte Puffer.
    pub fn set_loop(
        &mut self,
        span: Option<LoopSpan>,
        shown: f64,
        out: &mut impl FnMut(MidiEvent),
    ) {
        if let Some(l) = self.engaged_loop()
            && self.pos >= l.end
        {
            let over = self.pos - l.end;
            self.wrap(l, out);
            self.emit_until(self.pos + over, out);
            self.pos += over;
        }
        self.loop_span = span;
        self.engaged = LoopSpan::engages_at(span, shown.min(self.pos)).is_some();
        self.restore.clear();
        let Some(l) = span else {
            return;
        };
        self.slot_before.fill(None);
        self.slot_touched.fill(false);
        for &(time, channel, kind) in &self.controls {
            if time >= l.end {
                break;
            }
            if let Some(slot) = control_slot(channel, kind) {
                if time < l.start {
                    self.slot_before[slot] = Some(kind);
                } else {
                    self.slot_touched[slot] = true;
                }
            }
        }
        for (slot, &touched) in self.slot_touched.iter().enumerate() {
            let index = slot % SLOTS_PER_CHANNEL;
            if !touched || (index < 120 && is_parameter_controller(index as u8)) {
                continue;
            }
            if let Some(kind) = self.slot_before[slot].or_else(|| control_default(slot)) {
                self.restore.push(((slot / SLOTS_PER_CHANNEL) as u8, kind));
            }
        }
    }

    /// Springt nach `pos`: [`MidiEvent::Reset`], dann Instrumente und Regler wie an `pos`,
    /// dann neu angeschlagen, was an `pos` klingt (Start vor `pos`, Ende danach). Was genau
    /// bei `pos` beginnt, kommt mit dem nächsten `advance`.
    pub fn seek(&mut self, pos: f64, out: &mut impl FnMut(MidiEvent)) {
        let pos = pos.max(0.0);
        out(MidiEvent::Reset);
        self.sounding.fill(false);
        if let Some(v) = self.volume.as_mut() {
            v.song_cc7 = [DEFAULT_VOLUME; 16];
            v.sent = 0;
        }
        for i in 0..self.controls.len() {
            let (time, channel, kind) = self.controls[i];
            if time >= pos {
                break;
            }
            self.control(channel, kind, out);
        }
        self.send_channel_volumes(out);
        self.strike_held(pos, out);
        self.cursor = self.events.partition_point(|e| e.time < pos);
        self.pos = pos;
        self.engaged = LoopSpan::engages_at(self.loop_span, pos).is_some();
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
        self.engaged = LoopSpan::engages_at(self.loop_span, pos).is_some();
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
        if let Some(v) = &self.volume
            && let Some(&channel) = v.voice_channel.get(voice)
        {
            let value = scaled_volume(v.song_cc7[usize::from(channel)], self.channel_gain(channel));
            out(MidiEvent::Control {
                channel,
                kind: ControlKind::Controller {
                    controller: 7,
                    value,
                },
            });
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
                self.control(channel, kind, out);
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
        // Im CC7-Modus regelt der Kanal die Lautstärke, die Velocity bleibt die des Songs.
        let scale = if self.volume.is_some() { 1.0 } else { gain };
        let velocity = ((f32::from(n.velocity) * scale).round() as u8).clamp(1, 127);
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
    /// Loop A–B oder keiner, und die Position, die die UI dabei zeigt (entscheidet, ob er
    /// greift), siehe [`Sequencer::set_loop`]. Ändert den Anker (neuer Abschnitt).
    SetLoop {
        span: Option<LoopSpan>,
        shown: f64,
    },
    /// Lautstärke einer Stimme (0 = stumm), siehe [`Sequencer::set_voice_gain`]. Ändert den
    /// Anker nicht.
    SetVoiceGain {
        voice: usize,
        gain: f32,
    },
    /// Ein Ton vom MIDI-Keyboard (`velocity` 0 = losgelassen). Zählt für den Warte-Modus; die
    /// `Engine` spielt ihn mit `sound` über einen eigenen Synth. Ändert den Anker nicht direkt
    /// (gibt er einen Haltepunkt frei, kommt das mit dem nächsten Puffer).
    NoteInput {
        key: u8,
        velocity: u8,
        sound: bool,
    },
}

/// Ein Klangerzeuger: nimmt MIDI-Events und rendert Stereo-Samples.
pub trait Synth {
    /// Ein neuer Audio-Puffer beginnt; sein erstes Sample ist zur Stream-Zeit `at_s` zu hören.
    /// Für ein externes Gerät (Zeitstempel der Ereignisse, `midi_out::OutSink`), der interne
    /// Synth braucht es nicht.
    fn begin_buffer(&mut self, _at_s: f64, _sample_rate: f64) {}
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
///
/// Neben der Sequencer-Position zählt er eine **lineare** Position: ab jedem Play, Seek, Pause
/// oder Loop-Wechsel gleich der Sequencer-Position, danach ohne Loop-Umbruch weitergezählt. Der
/// Audio-Thread veröffentlicht sie im Anker; gefaltet mit dem aktiven Loop ergibt sie die
/// Sequencer-Position, und die Extrapolation der Anzeige bleibt über den Umbruch stetig.
///
/// **Warte-Modus:** Mit einem Plan hält er vor jedem Haltepunkt, der nicht frei ist: Der
/// Render-Block endet genau dort, klingende Noten bekommen ein NoteOff, die Position steht. Ist
/// er frei ([`Command::NoteInput`]), werden gehaltene Noten neu angeschlagen, und es geht weiter.
pub struct Transport {
    seq: Sequencer,
    playing: bool,
    speed: f64,
    linear: f64,
    /// Lineare Position des letzten Play/Seek oder Haltepunkts: Davor ist nichts mehr zu hören.
    floor: f64,
    waiter: Waiter,
    /// Steht gerade an einem Haltepunkt (Noten sind losgelassen).
    holding: bool,
}

impl Transport {
    pub fn new(seq: Sequencer) -> Transport {
        Transport {
            seq,
            playing: false,
            speed: 1.0,
            linear: 0.0,
            floor: 0.0,
            waiter: Waiter::default(),
            holding: false,
        }
    }

    /// Warte-Plan setzen (`None` = aus). Gibt den alten zurück: Im Audio-Thread darf er nicht
    /// fallen gelassen werden (siehe `audio::Engine`).
    pub fn set_wait_plan(&mut self, plan: Option<Arc<WaitPlan>>) -> Option<Arc<WaitPlan>> {
        let pos = self.seq.position();
        self.waiter.set_plan(plan, pos)
    }

    #[cfg(test)]
    pub fn waiter_plan(&self) -> Option<&Arc<WaitPlan>> {
        self.waiter.plan()
    }

    /// Steht an einem Haltepunkt.
    #[cfg(test)]
    pub fn is_holding(&self) -> bool {
        self.holding
    }

    /// Weiter als bis zu dieser linearen Position kommt die Wiedergabe nicht, solange der
    /// nächste Haltepunkt nicht frei ist (∞ = keiner). Für den Anker (`ClockAnchor::until`).
    pub fn until_linear(&self) -> f64 {
        self.linear
            + hold_distance(
                self.seq.unfolded_position(),
                self.seq.engaged_loop(),
                &self.waiter,
            )
    }

    fn window(&self) -> f64 {
        practice::window(self.speed)
    }

    #[cfg(test)]
    pub fn position(&self) -> f64 {
        self.seq.position()
    }
    /// Lineare Position (siehe oben).
    pub fn linear(&self) -> f64 {
        self.linear
    }
    /// Lineare Position des letzten Play/Seek.
    pub fn floor(&self) -> f64 {
        self.floor
    }
    /// Der Loop, wenn er gerade greift.
    pub fn engaged_loop(&self) -> Option<LoopSpan> {
        self.seq.engaged_loop()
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
                self.restart_linear();
            }
            Command::Pause(pos) if self.playing => {
                self.seq.release_all(out);
                out(MidiEvent::AllNotesOff);
                self.seq.set_position(pos);
                self.playing = false;
                self.holding = false;
                self.waiter.seek(self.seq.position());
                self.restart_linear();
            }
            Command::Play | Command::Pause(_) => {}
            Command::Seek(pos) => {
                self.seq.seek(pos, out);
                if !self.playing {
                    // Pausiert soll nichts klingen; der Zustand (Instrumente) ist aber gesetzt.
                    self.seq.release_all(out);
                }
                self.holding = false;
                self.waiter.seek(self.seq.position());
                self.restart_linear();
            }
            Command::SetLoop { span, shown } => {
                self.seq.set_loop(span, shown, out);
                // Kann umgebrochen haben; Angeschlagenes für den nächsten Haltepunkt verfällt.
                self.waiter.seek(self.seq.position());
                // Neuer Abschnitt: linear = Sequencer-Position, ungefaltet (liegt sie schon
                // hinter B, faltet die Anzeige erst, wenn das Gehörte B erreicht), `floor` um
                // dieselbe Differenz mit (er begrenzt nur die Extrapolation nach Play/Seek).
                let pos = self.seq.unfolded_position();
                self.floor -= self.linear - pos;
                self.linear = pos;
            }
            Command::SetSpeed(speed) => {
                if speed.is_finite() {
                    self.speed = speed.clamp(0.05, 4.0);
                }
            }
            Command::SetVoiceGain { voice, gain } => self.seq.set_voice_gain(voice, gain, out),
            Command::NoteInput { key, velocity, .. } => {
                if velocity > 0 {
                    let (pos, window) = (self.seq.position(), self.window());
                    self.waiter.press(key, pos, window);
                }
            }
        }
    }

    fn restart_linear(&mut self) {
        self.linear = self.seq.position();
        self.floor = self.linear;
    }

    /// Rendert `left.len()` Frames (in Häppchen zu [`EVENT_BLOCK`]) und rückt die Position
    /// entsprechend vor. Pausiert klingt nur nach, was noch ausschwingt. Mit aktivem Loop endet
    /// ein Häppchen spätestens an B, damit der Umbruch auf das Sample genau kommt. Im
    /// Warte-Modus endet es am nächsten Haltepunkt, der nicht frei ist, und steht dort.
    pub fn render(
        &mut self,
        sample_rate: f64,
        synth: &mut impl Synth,
        left: &mut [f32],
        right: &mut [f32],
    ) {
        let mut done = 0;
        while done < left.len() {
            let mut n = EVENT_BLOCK.min(left.len() - done);
            if self.playing && !self.step(sample_rate, &mut n, synth) {
                // Hält (Häppchen klingt nur aus) oder ist ohne Samples auf eine Grenze gerückt.
                if n == 0 {
                    continue;
                }
            }
            synth.render(&mut left[done..done + n], &mut right[done..done + n]);
            done += n;
        }
    }

    /// Ein Häppchen weiter, höchstens `n` Samples (wird gekürzt). `false`, wenn die Position
    /// dabei steht: Halten am Haltepunkt (Häppchen rendert nur den Ausklang) oder `n = 0` (auf
    /// eine Grenze gerückt, die näher als ein Sample lag, ohne Samples zu rendern).
    fn step(&mut self, sample_rate: f64, n: &mut usize, synth: &mut impl Synth) -> bool {
        let out = &mut |e| synth.midi(e);
        let step = self.speed / sample_rate;
        let waiting = self.waiter.is_active();
        if waiting && self.seq.wrap_if_due(out) {
            self.waiter.seek(self.seq.position());
        }
        let pos = self.seq.unfolded_position();
        let looping = self.seq.engaged_loop();
        // Haltepunkt in diesem Durchlauf (vor B)?
        let barrier = self
            .waiter
            .barrier()
            .filter(|&b| looping.is_none_or(|l| b < l.end));
        if let Some(b) = barrier {
            let room = b - pos;
            if room <= 0.0 {
                if !self.holding {
                    self.seq.release_all(out);
                    out(MidiEvent::AllNotesOff);
                    self.holding = true;
                }
                // Die Anzeige extrapoliert vom Anker auch rückwärts (die Latenz ist länger als
                // ein Puffer). Während des Haltens und direkt danach ist aber der Haltepunkt zu
                // hören, nicht eine Stelle davor.
                self.floor = self.linear;
                return false;
            }
            if self.holding {
                self.holding = false;
                self.seq.restrike_held(out);
            }
            let to_gate = (room / step).floor();
            if to_gate < 1.0 {
                // Näher als ein Sample: genau bis davor, gehalten wird im nächsten Häppchen.
                self.seq.advance_to(b, out);
                self.linear += room;
                self.waiter.advance_to(b, self.window());
                *n = 0;
                return false;
            }
            if to_gate < *n as f64 {
                *n = to_gate as usize;
            }
        } else if self.holding {
            self.holding = false;
            self.seq.restrike_held(out);
        }
        if let Some(l) = looping {
            // Ganze Samples bis B (mindestens 1: liegt B näher als ein Sample, bricht dieses
            // Häppchen um, weniger als ein Sample zu früh).
            let to_end = ((l.end - pos) / step).floor();
            if to_end < 1.0 && waiting {
                // Im Warte-Modus nicht über B hinaus: Ein Haltepunkt auf A darf beim Umbruch
                // nicht angeschlagen werden. Genau bis B, umgebrochen wird im nächsten.
                self.seq.advance_to(l.end, out);
                self.linear += l.end - pos;
                self.waiter.advance_to(l.end, self.window());
                *n = 0;
                return false;
            }
            if to_end < *n as f64 {
                *n = (to_end as usize).max(1);
            }
        }
        let song_dt = *n as f64 * step;
        let before = self.seq.position();
        self.seq.advance(song_dt, out);
        self.linear += song_dt;
        if waiting {
            let after = self.seq.position();
            if let Some(l) = looping
                && after < before
            {
                self.waiter.seek(l.start);
            }
            self.waiter.advance_to(after, self.window());
        }
        true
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

    use crate::song::{ControlEvent, Note, SongInfo, Voice};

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
            info: SongInfo::default(),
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

    /// Was ein interner Synth sieht: `Chase` und `AllNotesOff` sind nur fürs externe Gerät
    /// (eigene Tests unten).
    fn internal(e: &MidiEvent) -> bool {
        !matches!(e, MidiEvent::Chase | MidiEvent::AllNotesOff)
    }

    fn advance(seq: &mut Sequencer, dt: f64) -> Vec<MidiEvent> {
        let mut v = Vec::new();
        seq.advance(dt, &mut |e| v.push(e));
        v.retain(internal);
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
        /// `Chase` und `AllNotesOff` (nur fürs externe Gerät).
        external: Vec<(usize, MidiEvent)>,
    }

    impl Synth for FakeSynth {
        fn midi(&mut self, event: MidiEvent) {
            if internal(&event) {
                self.log.push((self.rendered, event));
            } else {
                self.external.push((self.rendered, event));
            }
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

    // ─────────── Loop ───────────

    fn span(start: f64, end: f64) -> Option<LoopSpan> {
        LoopSpan::new(start, end)
    }
    fn cc(channel: u8, controller: u8, value: u8) -> MidiEvent {
        MidiEvent::Control {
            channel,
            kind: ControlKind::Controller { controller, value },
        }
    }
    fn set_loop(seq: &mut Sequencer, l: Option<LoopSpan>) -> Vec<MidiEvent> {
        let mut v = Vec::new();
        let shown = seq.position();
        seq.set_loop(l, shown, &mut |e| v.push(e));
        v
    }

    /// Loop 1–2 s: C3 hält über den ganzen Loop, E4 (1,5–2,5) klingt an B noch, das Pedal geht
    /// im Loop runter, das Instrument wechselt im Loop.
    fn loop_song() -> Sequencer {
        Sequencer::new(&song(
            &[
                (48, 0.0, 3.0, 0, 0),
                (60, 1.0, 0.5, 0, 0),
                (64, 1.5, 1.0, 0, 0),
                (67, 2.5, 0.5, 0, 0),
            ],
            &[
                (0.0, 0, ControlKind::Program(0)),
                (
                    1.2,
                    0,
                    ControlKind::Controller {
                        controller: 64,
                        value: 127,
                    },
                ),
                (1.6, 0, ControlKind::Program(5)),
            ],
        ))
    }

    // ─────────── Externes Gerät: Chase, All Notes Off, CC7 ───────────

    fn cc7(channel: u8, value: u8) -> MidiEvent {
        cc(channel, 7, value)
    }

    /// Pause und Haltepunkt schicken nach dem Loslassen All Notes Off, der Loop-Umbruch vor der
    /// Regler-Wiederherstellung ein `Chase` (Instrumente neu senden).
    #[test]
    fn pause_hold_and_wrap_signal_the_external_device() {
        let mut t = Transport::new(demo());
        let mut synth = FakeSynth::default();
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 0.5);
        assert!(synth.external.is_empty());
        t.apply(Command::Pause(0.5), &mut synth);
        assert_eq!(
            synth.external.last().map(|e| e.1),
            Some(MidiEvent::AllNotesOff)
        );

        let mut seq = loop_song();
        let _ = set_loop(&mut seq, span(1.0, 2.0));
        let mut all = Vec::new();
        seq.advance(1.5, &mut |e| all.push(e));
        seq.advance(1.0, &mut |e| all.push(e));
        let chase = all
            .iter()
            .position(|e| *e == MidiEvent::Chase)
            .expect("Chase");
        let restore = all
            .iter()
            .rposition(|e| *e == program(0, 0))
            .expect("Program bei A wiederhergestellt");
        assert!(chase < restore, "{all:?}");
        let last_off = all
            .iter()
            .rposition(|e| matches!(e, MidiEvent::NoteOff { .. }));
        assert!(
            last_off.is_some_and(|i| i < chase),
            "erst loslassen: {all:?}"
        );

        let mut t = Transport::new(Sequencer::new(&song(&[(60, 0.1, 0.5, 0, 0)], &[])));
        let mut synth = FakeSynth::default();
        t.set_wait_plan(plan(&[(0.1, 60)]));
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 0.3);
        assert!(t.is_holding());
        assert_eq!(
            synth
                .external
                .iter()
                .filter(|e| e.1 == MidiEvent::AllNotesOff)
                .count(),
            1
        );
    }

    /// CC7-Modus: Velocity bleibt, stumm = keine Noten, Lautstärke = CC7 des Songs × Gain, auch
    /// nach Seek (Reset) und beim Umschalten.
    #[test]
    fn channel_volume_mode_scales_cc7_instead_of_velocity() {
        let s = song(
            &[
                (60, 0.0, 2.0, 0, 0),
                (64, 0.0, 2.0, 1, 1),
                (67, 1.0, 0.5, 0, 0),
            ],
            &[(
                0.0,
                0,
                ControlKind::Controller {
                    controller: 7,
                    value: 80,
                },
            )],
        );
        let mut seq = Sequencer::with_channel_volume(&s);
        let mut v = Vec::new();
        seq.set_voice_gain(0, 0.5, &mut |e| v.push(e));
        assert_eq!(v, [cc7(0, 50)], "Grundwert 100 × 0,5");
        let first = advance(&mut seq, 0.5);
        assert_eq!(first, [cc7(0, 40), on(0, 60, 100), on(1, 64, 100)]);
        // Stumm: klingende Note los, neue nicht, CC7 0.
        let mut v = Vec::new();
        seq.set_voice_gain(1, 0.0, &mut |e| v.push(e));
        assert_eq!(v, [off(1, 64), cc7(1, 0)]);
        // Seek nach Reset: CC7 des Songs skaliert, Kanal 1 bekommt seinen Wert (0) neu.
        let after = seek(&mut seq, 1.2);
        assert_eq!(
            after,
            [
                MidiEvent::Reset,
                cc7(0, 40),
                cc7(1, 0),
                on(0, 60, 100),
                on(0, 67, 100)
            ]
        );
        let mut v = Vec::new();
        seq.set_voice_gain(1, 1.0, &mut |e| v.push(e));
        assert_eq!(v, [cc7(1, 100)], "wieder an: Grundwert");
        // Intern (ohne CC7-Modus) unverändert: Velocity skaliert, CC7 unberührt.
        let mut seq = Sequencer::new(&s);
        let mut v = Vec::new();
        seq.set_voice_gain(0, 0.5, &mut |e| v.push(e));
        assert!(v.is_empty());
        assert_eq!(advance(&mut seq, 0.5)[..2], [cc7(0, 80), on(0, 60, 50)]);
    }

    #[test]
    fn loop_span_folds_linear_positions() {
        let l = span(1.0, 3.0).unwrap();
        assert_eq!(l.fold(0.5), 0.5, "vor dem Loop unverändert");
        assert_eq!(l.fold(2.5), 2.5);
        assert_eq!(l.fold(3.0), 1.0);
        assert_eq!(l.fold(3.5), 1.5);
        assert_eq!(l.fold(7.25), 1.25, "mehrere Durchläufe");
        assert_eq!(span(1.0, 1.01), None, "zu kurz");
        assert_eq!(span(1.0, f64::NAN), None);
    }

    /// An B: klingende Noten mit NoteOff los (kein Reset), Regler auf den Stand bei A, die
    /// über A gehaltene Note neu anschlagen; die Note genau auf A kommt regulär.
    #[test]
    fn loop_wraps_cleanly_at_b() {
        let mut s = loop_song();
        assert_eq!(set_loop(&mut s, span(1.0, 2.0)), []);
        advance(&mut s, 1.75); // bis 1,75: C3, C4 (vorbei), E4 klingen, Pedal unten, Programm 5
        let events = advance(&mut s, 0.5); // über B = 2,0 bis 2,25 ≙ 1,25
        assert_eq!(
            events,
            [
                off(0, 48),
                off(0, 64),
                cc(0, 64, 0),  // Pedal hoch: vor A nie gesetzt → Grundwert
                program(0, 0), // Programm wie vor A
                on(0, 48, 100),
                on(0, 60, 100), // genau auf A
                cc(0, 64, 127), // 1,2: Pedal im zweiten Durchlauf
            ]
        );
        assert!(!events.contains(&MidiEvent::Reset));
        assert!((s.position() - 1.25).abs() < 1e-9);
        // Weiter wie im ersten Durchlauf: C4 aus, E4, Programm.
        assert_eq!(
            advance(&mut s, 0.5),
            [off(0, 60), on(0, 64, 100), program(0, 5)]
        );
    }

    #[test]
    fn many_small_steps_wrap_like_one_big_step() {
        let mut big = loop_song();
        let mut small = loop_song();
        set_loop(&mut big, span(1.0, 2.0));
        set_loop(&mut small, span(1.0, 2.0));
        let all = advance(&mut big, 5.5);
        let mut pieces = Vec::new();
        for _ in 0..5500 {
            pieces.extend(advance(&mut small, 0.001));
        }
        assert_eq!(pieces, all);
        assert!((big.position() - 1.5).abs() < 1e-9, "{}", big.position());
        assert!(
            (small.position() - 1.5).abs() < 1e-6,
            "{}",
            small.position()
        );
        let wraps = all.iter().filter(|e| **e == off(0, 48)).count();
        assert_eq!(wraps, 4, "1→2 viermal umgebrochen");
    }

    /// Ein Schritt, der genau auf B endet, bricht erst am Anfang des nächsten um (dann, wenn
    /// das Sample bei B gerendert wird). Die Position gilt aber schon als A.
    #[test]
    fn a_step_ending_exactly_on_b_wraps_with_the_next_step() {
        let mut s = loop_song();
        set_loop(&mut s, span(1.0, 2.0));
        advance(&mut s, 1.0);
        let at_b = advance(&mut s, 1.0);
        assert!(!at_b.contains(&off(0, 48)), "{at_b:?}");
        assert_eq!(s.position(), 1.0);
        let next = advance(&mut s, 0.01);
        assert_eq!(next[0], off(0, 48));
        assert!(next.contains(&on(0, 60, 100)));
    }

    /// RPN/Data Entry bleiben unberührt: Data Entry 0 bei gewähltem RPN 0 stellte sonst den
    /// Pitch-Bend-Bereich auf 0.
    #[test]
    fn parameter_controllers_are_not_restored() {
        let kind = |controller, value| ControlKind::Controller { controller, value };
        let mut s = Sequencer::new(&song(
            &[(60, 0.0, 0.1, 0, 0)],
            &[
                (1.1, 0, kind(101, 0)),
                (1.1, 0, kind(100, 0)),
                (1.1, 0, kind(6, 12)),
                (1.2, 0, kind(7, 80)),
                (1.3, 0, ControlKind::PitchBend(9000)),
            ],
        ));
        set_loop(&mut s, span(1.0, 2.0));
        advance(&mut s, 1.5);
        let events = advance(&mut s, 0.6);
        let restored: Vec<_> = events
            .iter()
            .take_while(|e| !matches!(e, MidiEvent::NoteOn { .. }))
            .copied()
            .collect();
        assert_eq!(
            &restored[..2],
            [
                cc(0, 7, 100),
                MidiEvent::Control {
                    channel: 0,
                    kind: ControlKind::PitchBend(8192)
                }
            ]
        );
    }

    /// Hinter B gesprungen: kein Loop, normal weiter. Wieder davor: Loop greift.
    #[test]
    fn loop_engages_only_before_b() {
        let mut s = loop_song();
        set_loop(&mut s, span(1.0, 2.0));
        seek(&mut s, 2.2);
        assert_eq!(s.engaged_loop(), None);
        advance(&mut s, 1.0);
        assert!((s.position() - 3.2).abs() < 1e-9);
        seek(&mut s, 0.5);
        assert!(
            s.engaged_loop().is_some(),
            "vor A: läuft in den Loop hinein"
        );
        advance(&mut s, 2.0);
        assert!((s.position() - 1.5).abs() < 1e-9);
        set_loop(&mut s, None);
        advance(&mut s, 1.0);
        assert!((s.position() - 2.5).abs() < 1e-9);
    }

    #[test]
    fn changing_the_loop_on_b_wraps_first() {
        let mut s = loop_song();
        set_loop(&mut s, span(1.0, 2.0));
        advance(&mut s, 2.0); // steht genau auf B, Umbruch steht aus
        let events = set_loop(&mut s, span(0.5, 3.0));
        assert_eq!(events[0], off(0, 48), "{events:?}");
        assert_eq!(s.position(), 1.0);
        assert_eq!(s.engaged_loop(), span(0.5, 3.0));
    }

    fn loop_transport(speed: f64, l: Option<LoopSpan>) -> (Transport, FakeSynth) {
        let mut t = Transport::new(Sequencer::new(&song(
            &[(48, 0.0, 3.0, 0, 0), (60, 0.5, 0.25, 0, 0)],
            &[],
        )));
        let mut synth = FakeSynth::default();
        t.apply(Command::SetSpeed(speed), &mut synth);
        t.apply(
            Command::SetLoop {
                span: l,
                shown: 0.0,
            },
            &mut synth,
        );
        t.apply(Command::Play, &mut synth);
        (t, synth)
    }

    /// Bei 25 % dauert der Loop 0,5–1,0 s im Song 2 s Audio. Der Umbruch fällt genau auf das
    /// Sample, an dem B erreicht ist (4 s, 6 s, 8 s), nicht auf den Anfang eines 64er-Blocks.
    #[test]
    fn loop_wrap_is_sample_exact_at_25_percent() {
        let (mut t, mut synth) = loop_transport(0.25, span(0.5, 1.0));
        render_seconds(&mut t, &mut synth, 9.0);
        let restarts: Vec<usize> = synth
            .log
            .iter()
            .filter(|(_, e)| *e == on(0, 60, 100))
            .map(|&(at, _)| at)
            .collect();
        // Erster Anschlag regulär am Anfang seines 64er-Blocks (2 s = 96 000 liegt im Block ab
        // 95 936), danach genau auf B.
        assert_eq!(restarts, [95_936, 192_000, 288_000, 384_000]);
        let held: Vec<usize> = synth
            .log
            .iter()
            .filter(|(_, e)| *e == on(0, 48, 100))
            .map(|&(at, _)| at)
            .collect();
        assert_eq!(held, [0, 192_000, 288_000, 384_000], "C3 neu bei A");
        // Linear zählt weiter, gefaltet ist es die Sequencer-Position.
        assert!((t.linear() - 2.25).abs() < 1e-9, "{}", t.linear());
        let folded = t.engaged_loop().unwrap().fold(t.linear());
        assert!((folded - t.position()).abs() < 1e-9);
        assert!((t.position() - 0.75).abs() < 1e-9, "{}", t.position());
    }

    /// Der Umbruch kommt auch ohne Zweierpotenzen auf das Sample genau (Gleitkomma-Rest).
    #[test]
    fn loop_wrap_is_sample_exact_with_odd_numbers() {
        let (mut t, mut synth) = loop_transport(0.7, span(0.5, 0.9137));
        render_seconds(&mut t, &mut synth, 3.0);
        let len_samples = (0.9137 - 0.5) / 0.7 * SR;
        let first_b = 0.9137 / 0.7 * SR;
        let restarts: Vec<f64> = synth
            .log
            .iter()
            .filter(|(_, e)| *e == on(0, 48, 100))
            .skip(1)
            .map(|&(at, _)| at as f64)
            .collect();
        assert!(restarts.len() >= 3, "{restarts:?}");
        for (k, &at) in restarts.iter().enumerate() {
            let exact = first_b + k as f64 * len_samples;
            assert!(
                (at - exact.ceil()).abs() <= 1.0,
                "Umbruch {k}: {at} statt {exact}"
            );
        }
    }

    #[test]
    fn set_loop_rebases_linear_and_floor() {
        let (mut t, mut synth) = loop_transport(1.0, span(0.5, 1.0));
        render_seconds(&mut t, &mut synth, 1.75); // 0 → 1,0 → 0,5 → 1,0 → 0,5…: bei 0,75
        assert!((t.linear() - 1.75).abs() < 1e-9);
        assert_eq!(t.floor(), 0.0);
        t.apply(
            Command::SetLoop {
                span: None,
                shown: 0.75,
            },
            &mut synth,
        );
        assert!((t.linear() - 0.75).abs() < 1e-9);
        assert!((t.floor() + 1.0).abs() < 1e-9, "um dieselbe Differenz");
        assert_eq!(t.engaged_loop(), None);
    }

    // ─────────── Uhren mit Loop ───────────

    #[test]
    fn clock_folds_at_the_loop_end() {
        let c = VirtualClock::new();
        c.set_loop(span(1.0, 2.0));
        c.play();
        c.set_time(1.5);
        assert_eq!(c.position(), 1.5);
        assert!(c.is_looping());
        c.set_time(2.0);
        assert_eq!(c.position(), 1.0);
        c.set_time(4.75);
        assert_eq!(c.position(), 1.75);
        c.set_speed(0.25); // Neuer Anker an der gefalteten Position, Loop bleibt.
        c.set_time(5.75);
        assert_eq!(c.position(), 1.0);
        c.seek(2.5);
        assert!(!c.is_looping(), "hinter B: kein Loop");
        c.set_time(9.75);
        assert_eq!(c.position(), 3.5);
        c.seek(0.0);
        assert!(c.is_looping());
        c.set_loop(None);
        assert!(!c.is_looping());
        assert_eq!(c.loop_span(), None);
    }

    #[test]
    fn switch_clock_hands_over_the_loop() {
        let first = std::sync::Arc::new(VirtualClock::new());
        let second = std::sync::Arc::new(VirtualClock::new());
        let clock = SwitchClock::new(first.clone());
        clock.set_loop(span(1.0, 2.0));
        clock.play();
        first.set_time(2.5);
        assert_eq!(clock.position(), 1.5);
        clock.switch_to(second.clone());
        assert_eq!(second.loop_span(), span(1.0, 2.0));
        second.set_time(0.75);
        assert_eq!(clock.position(), 1.25, "weiter im Loop");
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

    // ─────────── Warte-Modus ───────────

    fn plan(gates: &[(f64, u8)]) -> Option<Arc<WaitPlan>> {
        Some(Arc::new(WaitPlan::build(gates.iter().copied())))
    }

    /// Melodie (Stimme 0): C4 bei 0,5 s, E4 bei 1,0 s. Begleitung (Stimme 1, Kanal 1): G3
    /// lang 0–2 s, C3 kurz bei 0,75 s. Gewartet wird auf die Melodie.
    fn melody_and_accompaniment() -> Transport {
        Transport::new(Sequencer::new(&song(
            &[
                (60, 0.5, 0.5, 0, 0),
                (64, 1.0, 0.5, 0, 0),
                (55, 0.0, 2.0, 1, 1),
                (48, 0.75, 0.1, 1, 1),
            ],
            &[],
        )))
    }

    fn press(t: &mut Transport, synth: &mut FakeSynth, key: u8) {
        t.apply(
            Command::NoteInput {
                key,
                velocity: 90,
                sound: false,
            },
            synth,
        );
    }

    fn events_since(synth: &FakeSynth, from: usize) -> Vec<MidiEvent> {
        synth.log[from..].iter().map(|&(_, e)| e).collect()
    }

    /// Vor dem Haltepunkt hält alles: Melodie und Begleitung schlagen nichts an, klingende
    /// Noten werden losgelassen, die Position steht genau am Haltepunkt.
    #[test]
    fn wait_holds_before_the_gate_until_its_keys_are_pressed() {
        let mut t = melody_and_accompaniment();
        let mut synth = FakeSynth::default();
        t.set_wait_plan(plan(&[(0.5, 60), (1.0, 64)]));
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 1.0);
        assert_eq!(t.position(), 0.5, "steht genau am Haltepunkt");
        assert!(t.is_holding());
        assert_eq!(
            events_since(&synth, 0)
                .into_iter()
                .filter(|e| !matches!(e, MidiEvent::Reset))
                .collect::<Vec<_>>(),
            [on(1, 55, 100), off(1, 55)],
            "G3 klang und ist losgelassen, C4 und C3 kamen nicht"
        );
        assert_eq!(synth.rendered, 48_000, "der Ausklang wird weiter gerendert");

        // Falscher Ton: weiter warten.
        press(&mut t, &mut synth, 62);
        let mark = synth.log.len();
        render_seconds(&mut t, &mut synth, 0.5);
        assert_eq!(t.position(), 0.5);
        assert!(events_since(&synth, mark).is_empty());

        // Richtiger Ton: G3 neu, dann C4 am Haltepunkt, dann C3 bei 0,75.
        press(&mut t, &mut synth, 60);
        let mark = synth.log.len();
        render_seconds(&mut t, &mut synth, 0.3);
        assert!(!t.is_holding());
        assert!((t.position() - 0.8).abs() < 1e-9, "{}", t.position());
        assert_eq!(
            events_since(&synth, mark),
            [on(1, 55, 100), on(0, 60, 100), on(1, 48, 100)]
        );
        // Und vor E4 bei 1,0 wieder halten.
        render_seconds(&mut t, &mut synth, 1.0);
        assert_eq!(t.position(), 1.0);
        assert!(t.is_holding());
    }

    #[test]
    fn a_chord_waits_for_every_key_in_any_order() {
        let mut t = Transport::new(Sequencer::new(&song(
            &[
                (60, 0.5, 1.0, 0, 0),
                (64, 0.52, 1.0, 0, 0),
                (67, 0.54, 1.0, 0, 0),
            ],
            &[],
        )));
        let mut synth = FakeSynth::default();
        t.set_wait_plan(plan(&[(0.5, 60), (0.52, 64), (0.54, 67)]));
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 1.0);
        assert_eq!(t.position(), 0.5);
        for key in [67, 61, 60, 59] {
            press(&mut t, &mut synth, key);
            render_seconds(&mut t, &mut synth, 0.1);
            assert_eq!(t.position(), 0.5, "nach {key}: E fehlt noch");
        }
        press(&mut t, &mut synth, 64);
        render_seconds(&mut t, &mut synth, 0.1);
        assert!((t.position() - 0.6).abs() < 1e-9, "{}", t.position());
        let keys: Vec<u8> = note_on_times(&synth).iter().map(|&(_, k)| k).collect();
        assert_eq!(
            keys,
            [60, 64, 67],
            "der ganze Akkord, gestaffelt wie im Song"
        );
    }

    /// Wer pünktlich (knapp vor dem Haltepunkt) spielt, merkt den Warte-Modus nicht.
    #[test]
    fn keys_pressed_in_time_never_stop_playback() {
        let mut t = melody_and_accompaniment();
        let mut synth = FakeSynth::default();
        t.set_wait_plan(plan(&[(0.5, 60), (1.0, 64)]));
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 0.3);
        press(&mut t, &mut synth, 60); // 0,2 s vor dem Haltepunkt
        for _ in 0..60 {
            render_seconds(&mut t, &mut synth, 0.01);
            assert!(!t.is_holding(), "bei {}", t.position());
        }
        assert!((t.position() - 0.9).abs() < 1e-9);
        press(&mut t, &mut synth, 64); // 0,1 s davor
        render_seconds(&mut t, &mut synth, 0.5);
        assert!((t.position() - 1.4).abs() < 1e-9);
        // Zu früh (0,3 s) zählt nicht.
        let mut t = melody_and_accompaniment();
        t.set_wait_plan(plan(&[(0.5, 60)]));
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 0.2);
        press(&mut t, &mut synth, 60);
        render_seconds(&mut t, &mut synth, 1.0);
        assert_eq!(t.position(), 0.5);
    }

    /// Ein Haltepunkt genau am Start: Play hält sofort.
    #[test]
    fn a_gate_at_the_start_holds_right_away() {
        let mut t = Transport::new(Sequencer::new(&song(&[(60, 0.0, 1.0, 0, 0)], &[])));
        let mut synth = FakeSynth::default();
        t.set_wait_plan(plan(&[(0.0, 60)]));
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 0.5);
        assert_eq!(t.position(), 0.0);
        assert!(note_on_times(&synth).is_empty());
        press(&mut t, &mut synth, 60);
        render_seconds(&mut t, &mut synth, 0.5);
        assert_eq!(
            note_on_times(&synth),
            [(0.5, 60)],
            "Ton beim ersten Sample danach"
        );
    }

    #[test]
    fn turning_wait_off_or_seeking_while_holding() {
        let mut t = melody_and_accompaniment();
        let mut synth = FakeSynth::default();
        t.set_wait_plan(plan(&[(0.5, 60), (1.0, 64)]));
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 1.0);
        // Seek zurück: hält wieder bei 0,5, auch wenn 60 vorher angeschlagen war.
        press(&mut t, &mut synth, 60);
        t.apply(Command::Seek(0.25), &mut synth);
        render_seconds(&mut t, &mut synth, 1.0);
        assert_eq!(t.position(), 0.5, "Seek vergisst den Anschlag");
        // Aus: läuft weiter (G3 neu angeschlagen).
        let old = t.set_wait_plan(None);
        assert!(old.is_some());
        let mark = synth.log.len();
        render_seconds(&mut t, &mut synth, 0.5);
        assert!((t.position() - 1.0).abs() < 1e-9);
        assert_eq!(
            events_since(&synth, mark)[..2],
            [on(1, 55, 100), on(0, 60, 100)]
        );
        // Pause am Haltepunkt und wieder Play: hält weiter.
        t.set_wait_plan(plan(&[(1.5, 67)]));
        render_seconds(&mut t, &mut synth, 1.0);
        assert_eq!(t.position(), 1.5);
        t.apply(Command::Pause(1.5), &mut synth);
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 0.2);
        assert_eq!(t.position(), 1.5);
    }

    /// Loop A–B mit Haltepunkten bei A und mitten drin: In jedem Durchlauf neu anschlagen.
    #[test]
    fn wait_mode_inside_a_loop_waits_again_on_every_pass() {
        let mut t = melody_and_accompaniment();
        let mut synth = FakeSynth::default();
        t.set_wait_plan(plan(&[(0.5, 60), (1.0, 64)]));
        let span = LoopSpan::new(0.5, 1.5);
        t.apply(Command::SetLoop { span, shown: 0.0 }, &mut synth);
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 1.0);
        assert_eq!(t.position(), 0.5);
        press(&mut t, &mut synth, 60);
        render_seconds(&mut t, &mut synth, 1.0);
        assert_eq!(t.position(), 1.0);
        press(&mut t, &mut synth, 64);
        render_seconds(&mut t, &mut synth, 0.25);
        assert!((t.position() - 1.25).abs() < 1e-9);
        // Grenze für die Anzeige über den Umbruch: bis B (0,25 s), dann 0 bis zum Haltepunkt A.
        assert!((t.until_linear() - (t.linear() + 0.25)).abs() < 1e-9);
        let ons_before = note_on_times(&synth).len();
        render_seconds(&mut t, &mut synth, 1.0);
        assert_eq!(t.position(), 0.5, "nach dem Umbruch wartet A wieder");
        assert!(t.is_holding());
        assert_eq!(
            note_on_times(&synth).len(),
            ons_before + 1,
            "nur G3 bei A neu angeschlagen, C4 nicht"
        );
        assert_eq!(note_on_times(&synth).last().unwrap().1, 55);
        assert!((t.until_linear() - t.linear()).abs() < 1e-12);
        press(&mut t, &mut synth, 60);
        render_seconds(&mut t, &mut synth, 0.25);
        assert!((t.position() - 0.75).abs() < 1e-9);
    }

    /// Der Haltepunkt liegt bei jedem Tempo an derselben Song-Stelle; das Fenster für frühe
    /// Anschläge ist in Echtzeit gleich (in Song-Zeit also kürzer).
    #[test]
    fn wait_mode_at_half_speed() {
        let mut t = melody_and_accompaniment();
        let mut synth = FakeSynth::default();
        t.set_wait_plan(plan(&[(0.5, 60), (1.0, 64)]));
        t.apply(Command::SetSpeed(0.5), &mut synth);
        t.apply(Command::Play, &mut synth);
        render_seconds(&mut t, &mut synth, 0.7); // Song 0,35: 0,3 s Echtzeit vor dem Haltepunkt
        press(&mut t, &mut synth, 60);
        render_seconds(&mut t, &mut synth, 1.0);
        assert_eq!(t.position(), 0.5, "0,3 s Echtzeit zu früh zählt nicht");
        press(&mut t, &mut synth, 60);
        render_seconds(&mut t, &mut synth, 0.8); // Song 0,9: 0,2 s Echtzeit vor E4
        press(&mut t, &mut synth, 64);
        render_seconds(&mut t, &mut synth, 0.4);
        assert!((t.position() - 1.1).abs() < 1e-9, "{}", t.position());
    }

    #[test]
    fn note_input_does_not_change_anything_without_a_plan() {
        let mut t = melody_and_accompaniment();
        let mut synth = FakeSynth::default();
        t.apply(Command::Play, &mut synth);
        press(&mut t, &mut synth, 60);
        render_seconds(&mut t, &mut synth, 1.0);
        assert!((t.position() - 1.0).abs() < 1e-9);
        assert_eq!(t.until_linear(), f64::INFINITY);
    }

    // ─────────── Warte-Modus in der virtuellen Uhr ───────────

    fn key_down(c: &dyn Clock, key: u8) {
        c.note_input(key, 90, false);
    }

    #[test]
    fn virtual_clock_holds_at_the_gate_and_resumes_when_pressed() {
        let c = VirtualClock::new();
        c.set_wait(plan(&[(1.0, 60), (2.0, 64), (2.01, 67)]));
        c.play();
        c.set_time(5.0);
        assert_eq!(c.position(), 1.0);
        assert!(c.is_playing(), "wartet, ist aber nicht angehalten");
        key_down(&c, 61);
        assert_eq!(c.position(), 1.0, "falscher Ton");
        c.set_time(6.0);
        key_down(&c, 60);
        assert_eq!(c.position(), 1.0, "läuft ab jetzt weiter");
        c.set_time(6.5);
        assert_eq!(c.position(), 1.5);
        c.set_time(9.0);
        assert_eq!(c.position(), 2.0);
        key_down(&c, 67);
        key_down(&c, 64);
        c.set_time(9.25);
        assert_eq!(c.position(), 2.25);
        // Rückwärts: wieder warten.
        c.seek(0.5);
        c.set_time(12.0);
        assert_eq!(c.position(), 1.0);
        // Aus: läuft weiter.
        c.set_wait(None);
        c.set_time(12.5);
        assert_eq!(c.position(), 1.5);
    }

    #[test]
    fn virtual_clock_waits_on_every_loop_pass_and_respects_the_tempo() {
        let c = VirtualClock::new();
        c.set_wait(plan(&[(1.0, 60), (2.0, 64)]));
        c.set_loop(LoopSpan::new(1.0, 3.0));
        c.set_speed(0.5);
        c.play();
        c.set_time(10.0);
        assert_eq!(c.position(), 1.0);
        key_down(&c, 60);
        c.set_time(12.0);
        assert_eq!(c.position(), 2.0);
        key_down(&c, 64);
        c.set_time(13.0);
        assert_eq!(c.position(), 2.5);
        c.set_time(20.0);
        assert_eq!(c.position(), 1.0, "nach dem Umbruch wartet A wieder");
        // Anschlag zu früh (0,3 s Echtzeit bei halbem Tempo = 0,15 Song-s vor 2,0) zählt nicht.
        key_down(&c, 60);
        c.set_time(21.7);
        assert!((c.position() - 1.85).abs() < 1e-9);
        key_down(&c, 64);
        c.set_time(25.0);
        assert_eq!(c.position(), 2.0);
    }

    #[test]
    fn switching_clocks_keeps_the_wait_plan() {
        let first = Arc::new(VirtualClock::new());
        let clock = SwitchClock::new(first.clone());
        clock.set_wait(plan(&[(1.0, 60)]));
        let second = Arc::new(VirtualClock::new());
        clock.switch_to(second.clone());
        assert!(second.wait_plan().is_some());
        clock.play();
        second.set_time(3.0);
        assert_eq!(clock.position(), 1.0);
    }
}
