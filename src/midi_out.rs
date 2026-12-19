//! Externes MIDI-Gerät als Klangquelle (Schritt 11b, [[0013-externes-midi-geraet-als-klangquelle]]).
//!
//! ```text
//! Audio-Callback: Engine ── Transport ── OutSink (Synth: Zeitstempel, rendert Stille)
//!                                           │ rtrb (Timed)          live: OutSink (sofort)
//!                                           ▼                              │
//! MIDI-Sende-Thread: wartet bis `at` (Uhr des Streams), sendet ◀───────────┘
//!                                           ▼
//!                                   Port (midir / Fake)
//! ```
//!
//! - Der Audio-Stream läuft weiter und bleibt die Uhr. Jedes Ereignis bekommt den Zeitpunkt,
//!   an dem sein Sample aus dem (stillen) Audiogerät käme. Der Sende-Thread schickt es genau
//!   dann; die Latenz des Geräts gleicht die Anzeige aus (`AudioClock::set_display_delay`).
//! - Rein und ohne Gerät testbar: [`device_song`], [`OutSink`], [`safe`]. Der Sende-Thread
//!   arbeitet gegen das Trait [`Port`]; in Tests ein [`FakePort`].

use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rtrb::{Consumer, Producer, RingBuffer};

use crate::playback::{MidiEvent, Synth};
use crate::song::{ControlKind, DRUM_CHANNEL, Song};

/// Ereignisse auf dem Weg zum Sende-Thread. Ein Seek schickt alle Regler bis zur Stelle neu,
/// dazu `Reset` pro Kanal: großzügig, damit nichts verloren geht (16 Byte pro Eintrag).
pub const RING_CAPACITY: usize = 16 * 1024;
/// So lange schläft der Sende-Thread höchstens am Stück. Ereignisse kommen ≥ Ausgabelatenz
/// (gemessen 14 ms) vor ihrem Zeitpunkt an, 1 ms reicht also immer zum Einplanen.
const IDLE_SLEEP: Duration = Duration::from_millis(1);

/// Eine MIDI-Nachricht mit Sendezeit (Sekunden auf der Uhr des Streams, `-∞` = sofort).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timed {
    pub at: f64,
    len: u8,
    bytes: [u8; 3],
}

impl Timed {
    fn new(at: f64, bytes: &[u8]) -> Timed {
        let mut b = [0u8; 3];
        b[..bytes.len()].copy_from_slice(bytes);
        Timed {
            at,
            len: bytes.len() as u8,
            bytes: b,
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.len)]
    }
}

/// Bitmaske der Kanäle 0–15.
pub type Channels = u16;

/// Iteriert die Kanäle einer Maske, aufsteigend.
pub fn channels(mask: Channels) -> impl Iterator<Item = u8> {
    (0..16u8).filter(move |c| mask & (1 << c) != 0)
}

/// Der Song fürs Gerät: jede Stimme (Spur × Kanal) auf einem eigenen Kanal, damit Lautstärke
/// und Stummschalten pro Stimme über den Kanal gehen. Schlagzeug bleibt auf Kanal 10 (Index 9).
/// Eine Stimme behält ihren Kanal, wenn sie die erste darauf ist, sonst nimmt sie den ersten
/// freien. Gibt es
/// keinen mehr (über 15 Stimmen ohne Schlagzeug), teilt sie sich ihren ursprünglichen Kanal,
/// wie in der Datei. Regler eines Kanals gelten für alle Stimmen, die von ihm kommen (in der
/// Datei teilen sie sich ja das Instrument). Gibt auch die benutzten Kanäle zurück.
pub fn device_song(song: &Song) -> (Song, Channels) {
    // Erst behält jede Stimme ihren Kanal, wo sie die erste darauf ist (so verdrängt eine
    // umgezogene Stimme keine spätere von ihrem eigenen), dann bekommen die übrigen freie.
    let mut taken: Channels = 1 << DRUM_CHANNEL; // Kanal 10 nur für Schlagzeug
    let mut out_channel: Vec<Option<u8>> = song
        .voices
        .iter()
        .map(|v| {
            let src = v.channel & 0x0f;
            if src == DRUM_CHANNEL {
                Some(DRUM_CHANNEL)
            } else if taken & (1 << src) == 0 {
                taken |= 1 << src;
                Some(src)
            } else {
                None
            }
        })
        .collect();
    for (v, c) in song.voices.iter().zip(&mut out_channel) {
        if c.is_none() {
            let free = (0..16u8).find(|c| taken & (1 << c) == 0);
            if let Some(f) = free {
                taken |= 1 << f;
            }
            *c = Some(free.unwrap_or(v.channel & 0x0f));
        }
    }
    let out_channel: Vec<u8> = out_channel.into_iter().flatten().collect();
    let mut used: Channels = 0;
    let mut device = song.clone();
    for n in &mut device.notes {
        if let Some(&c) = out_channel.get(n.voice) {
            n.channel = c;
        }
        used |= 1 << (n.channel & 0x0f);
    }
    // Regler auffächern: von Kanal `src` an alle Zielkanäle der Stimmen mit diesem Kanal.
    let mut controls = Vec::with_capacity(song.controls.len());
    for c in &song.controls {
        let mut targets: Channels = 0;
        for (v, &out) in song.voices.iter().zip(&out_channel) {
            if v.channel & 0x0f == c.channel & 0x0f {
                targets |= 1 << out;
            }
        }
        for t in channels(targets) {
            controls.push(crate::song::ControlEvent { channel: t, ..*c });
        }
    }
    device.controls = controls;
    (device, used)
}

/// Kanal für „Meine Töne über die App spielen“: der höchste, den der Song nicht benutzt (nie
/// Kanal 10), sonst Kanal 16.
pub fn live_channel(used: Channels) -> u8 {
    (0..16u8)
        .rev()
        .find(|&c| c != DRUM_CHANNEL && used & (1 << c) == 0)
        .unwrap_or(15)
}

/// Instrument eines Kanals, wie es zuletzt hinausging (für `Chase`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Patch {
    bank_msb: Option<u8>,
    bank_lsb: Option<u8>,
    program: Option<u8>,
}

/// Der „Synth“ fürs Gerät, im Audio-Callback: rendert Stille und gibt jedes Ereignis mit dem
/// Zeitpunkt seines Samples an den Sende-Thread. Echtzeitsicher (kein Lock, keine Allokation;
/// ist der Ring voll, fällt das Ereignis weg und wird gezählt).
pub struct OutSink {
    ring: Producer<Timed>,
    /// Benutzte Kanäle (für `Reset`, `Chase`, `AllNotesOff`).
    used: Channels,
    /// Alle Ereignisse auf diesen Kanal (eigene Töne vom Keyboard).
    force_channel: Option<u8>,
    /// Sofort senden statt zum Zeitpunkt des Samples (eigene Töne: so wenig Latenz wie möglich).
    immediate: bool,
    sample_rate: f64,
    /// Stream-Zeit des ersten Samples im laufenden Puffer.
    start_s: f64,
    /// Seit Pufferbeginn gerenderte Frames.
    frames: usize,
    patches: [Patch; 16],
    /// Verworfene Ereignisse (Ring voll).
    pub dropped: u64,
}

impl OutSink {
    /// Für den Song: Ereignisse zum Zeitpunkt ihres Samples.
    pub fn song(ring: Producer<Timed>, used: Channels) -> OutSink {
        OutSink::new(ring, used, None, false)
    }

    /// Für die eigenen Töne: alles auf `channel`, sofort. Stellt dort Klavier ein.
    pub fn live(ring: Producer<Timed>, channel: u8) -> OutSink {
        let mut sink = OutSink::new(ring, 1 << channel, Some(channel), true);
        sink.midi(MidiEvent::Control {
            channel,
            kind: ControlKind::Program(0),
        });
        sink.midi(MidiEvent::Control {
            channel,
            kind: ControlKind::Controller {
                controller: 7,
                value: 100,
            },
        });
        sink
    }

    fn new(
        ring: Producer<Timed>,
        used: Channels,
        force_channel: Option<u8>,
        immediate: bool,
    ) -> OutSink {
        OutSink {
            ring,
            used,
            force_channel,
            immediate,
            sample_rate: 48_000.0,
            start_s: 0.0,
            frames: 0,
            patches: [Patch::default(); 16],
            dropped: 0,
        }
    }

    fn at(&self) -> f64 {
        if self.immediate {
            f64::NEG_INFINITY
        } else {
            self.start_s + self.frames as f64 / self.sample_rate
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        let t = Timed::new(self.at(), bytes);
        if self.ring.push(t).is_err() {
            self.dropped += 1;
        }
    }

    fn cc(&mut self, channel: u8, controller: u8, value: u8) {
        self.send(&[0xb0 | channel, controller, value]);
    }

    fn program(&mut self, channel: u8, program: u8) {
        self.send(&[0xc0 | channel, program]);
    }

    /// Instrument (Bank Select + Program Change) eines Kanals so senden, wie es zuletzt galt.
    fn chase(&mut self, channel: u8) {
        let p = self.patches[usize::from(channel)];
        if let Some(msb) = p.bank_msb {
            self.cc(channel, 0, msb);
        }
        if let Some(lsb) = p.bank_lsb {
            self.cc(channel, 32, lsb);
        }
        if let Some(program) = p.program {
            self.program(channel, program);
        }
    }
}

impl Synth for OutSink {
    fn begin_buffer(&mut self, at_s: f64, sample_rate: f64) {
        self.start_s = at_s;
        self.sample_rate = sample_rate;
        self.frames = 0;
    }

    fn midi(&mut self, event: MidiEvent) {
        let force = self.force_channel;
        let ch = |c: u8| force.unwrap_or(c) & 0x0f;
        match event {
            MidiEvent::NoteOn {
                channel,
                key,
                velocity,
            } => {
                let c = ch(channel);
                self.send(&[0x90 | c, key & 0x7f, velocity.clamp(1, 127)]);
            }
            MidiEvent::NoteOff { channel, key } => {
                let c = ch(channel);
                self.send(&[0x80 | c, key & 0x7f, 64]);
            }
            MidiEvent::Control { channel, kind } => {
                let c = ch(channel);
                let patch = &mut self.patches[usize::from(c)];
                match kind {
                    ControlKind::Program(p) => {
                        patch.program = Some(p & 0x7f);
                        self.program(c, p & 0x7f);
                    }
                    ControlKind::Controller { controller, value } => {
                        match controller {
                            0 => patch.bank_msb = Some(value & 0x7f),
                            32 => patch.bank_lsb = Some(value & 0x7f),
                            _ => {}
                        }
                        self.cc(c, controller & 0x7f, value & 0x7f);
                    }
                    ControlKind::PitchBend(v) => {
                        let v = v.min(0x3fff);
                        self.send(&[0xe0 | c, (v & 0x7f) as u8, (v >> 7) as u8]);
                    }
                }
            }
            // Wie der interne Synth nach `reset`: alles aus, Grundzustand. Danach spielt der
            // Sequencer die Regler bis zur Stelle nach (also auch die Instrumente).
            MidiEvent::Reset => {
                for c in channels(self.used) {
                    self.cc(c, 121, 0); // Reset All Controllers (Pedal, Pitch Bend, Expression)
                    self.cc(c, 123, 0); // All Notes Off
                    if c != DRUM_CHANNEL {
                        // Auf Kanal 10 kein Bank Select: XG/GM2-Geräte schalteten ihn sonst auf
                        // ein melodisches Instrument.
                        self.cc(c, 0, 0);
                        self.cc(c, 32, 0);
                    }
                    self.program(c, 0);
                    self.cc(c, 7, 100);
                    self.cc(c, 10, 64);
                    self.patches[usize::from(c)] = Patch {
                        program: Some(0),
                        ..Patch::default()
                    };
                }
            }
            MidiEvent::Chase => {
                for c in channels(self.used) {
                    self.chase(c);
                }
            }
            MidiEvent::AllNotesOff => {
                for c in channels(self.used) {
                    self.cc(c, 123, 0);
                }
            }
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
        self.frames += left.len();
    }
}

/// Nur für Prüfläufe am echten Gerät (`MYPIANO_MIDI_SAFE=1`): lässt nur Note On/Off (Velocity
/// höchstens 70), Program Change und Controller 0, 7, 11, 32, 123 durch. Kein SysEx, nichts
/// anderes.
pub fn safe(bytes: &[u8]) -> Option<[u8; 3]> {
    const MAX_VELOCITY: u8 = 70;
    let status = *bytes.first()?;
    match (status & 0xf0, bytes) {
        (0x80, [_, key, vel]) => Some([status, *key, *vel]),
        (0x90, [_, key, vel]) => Some([status, *key, (*vel).min(MAX_VELOCITY)]),
        (0xc0, [_, p]) => Some([status, *p, 0]),
        (0xb0, [_, c @ (0 | 7 | 11 | 32 | 123), v]) => Some([status, *c, *v]),
        _ => None,
    }
}

fn safe_mode() -> bool {
    std::env::var_os("MYPIANO_MIDI_SAFE").is_some_and(|v| v == "1")
}

// ───────────────────────────── Sende-Thread ─────────────────────────────

/// Ein MIDI-Ausgang.
pub trait Port: Send {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String>;
}

/// midir-Ausgang (CoreMIDI).
struct MidirPort(midir::MidiOutputConnection);

impl Port for MidirPort {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.0.send(bytes).map_err(|e| e.to_string())
    }
}

/// Öffnet den MIDI-Ausgang mit diesem Namen.
pub fn open_port(name: &str) -> Result<Box<dyn Port>, String> {
    let out = midir::MidiOutput::new("myPiano").map_err(|e| format!("CoreMIDI: {e}"))?;
    let port = out
        .ports()
        .into_iter()
        .find(|p| out.port_name(p).is_ok_and(|n| n == name))
        .ok_or_else(|| format!("MIDI-Ausgang „{name}“ nicht gefunden"))?;
    let conn = out
        .connect(&port, "myPiano")
        .map_err(|e| format!("MIDI-Ausgang „{name}“: {e}"))?;
    Ok(Box::new(MidirPort(conn)))
}

/// Was ein Fake-Ausgang empfangen hat: (Uhrzeit beim Senden, Bytes).
#[cfg(test)]
pub type SentLog = Arc<Mutex<Vec<(f64, Vec<u8>)>>>;

/// Fake-Ausgang für Tests: merkt sich jede Nachricht mit der Uhrzeit beim Senden.
#[cfg(test)]
pub struct FakePort {
    pub log: SentLog,
    now: Arc<dyn Fn() -> f64 + Send + Sync>,
}

#[cfg(test)]
impl FakePort {
    pub fn new(now: Arc<dyn Fn() -> f64 + Send + Sync>) -> (FakePort, SentLog) {
        let log = SentLog::default();
        (
            FakePort {
                log: log.clone(),
                now,
            },
            log,
        )
    }
}

#[cfg(test)]
impl Port for FakePort {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        let t = (self.now)();
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((t, bytes.to_vec()));
        Ok(())
    }
}

/// Die Ringe zwischen Audio-Thread und Sende-Thread.
/// Ringe zum Sende-Thread: (Song, eigene Töne).
pub type Rings<T> = (T, T);

pub fn rings() -> (Rings<Producer<Timed>>, Rings<Consumer<Timed>>) {
    let (song_in, song_out) = RingBuffer::new(RING_CAPACITY);
    let (live_in, live_out) = RingBuffer::new(1024);
    ((song_in, live_in), (song_out, live_out))
}

/// Der laufende Sende-Thread. Fällt er (mit der `AudioClock`), schickt der Thread All Notes
/// Off auf alle benutzten Kanäle und schließt den Ausgang; `drop` wartet darauf.
pub struct Sender {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Sender {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}

/// Eine Runde des Sende-Threads: eigene Töne sofort, Song-Ereignisse, deren Zeit gekommen ist.
/// Gibt zurück, wie lange bis zum nächsten fälligen Ereignis (höchstens [`IDLE_SLEEP`]).
fn pump(
    port: &mut dyn Port,
    song: &mut Consumer<Timed>,
    live: &mut Consumer<Timed>,
    now: f64,
    safe_only: bool,
    failed: &mut bool,
) -> Duration {
    let mut send = |t: &Timed| {
        let bytes = t.bytes();
        let result = if safe_only {
            match safe(bytes) {
                Some(b) => port.send(&b[..bytes.len()]),
                None => Ok(()),
            }
        } else {
            port.send(bytes)
        };
        if let Err(e) = result
            && !std::mem::replace(failed, true)
        {
            eprintln!("MIDI-Ausgang: {e}");
        }
    };
    while let Ok(t) = live.pop() {
        send(&t);
    }
    loop {
        let Ok(next) = song.peek() else {
            return IDLE_SLEEP;
        };
        if next.at > now {
            return Duration::from_secs_f64((next.at - now).min(IDLE_SLEEP.as_secs_f64()));
        }
        if let Ok(t) = song.pop() {
            send(&t);
        }
    }
}

/// Startet den Sende-Thread. `now`: Uhr des Streams (dieselbe wie die Zeitstempel). `used`:
/// Kanäle für All Notes Off beim Beenden (Song und eigene Töne).
pub fn spawn_sender(
    mut port: Box<dyn Port>,
    (mut song, mut live): (Consumer<Timed>, Consumer<Timed>),
    now: Arc<dyn Fn() -> f64 + Send + Sync>,
    used: Channels,
) -> Result<Sender, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let safe_only = safe_mode();
    if safe_only {
        eprintln!(
            "MIDI-Ausgang: MYPIANO_MIDI_SAFE=1, nur Noten (Velocity ≤ 70), Program, CC 0/7/11/32/123"
        );
    }
    let thread = thread::Builder::new()
        .name("midi-out".into())
        .spawn(move || {
            let mut failed = false;
            while !stopped.load(Ordering::Acquire) {
                let wait = pump(
                    port.as_mut(),
                    &mut song,
                    &mut live,
                    now(),
                    safe_only,
                    &mut failed,
                );
                thread::park_timeout(wait);
            }
            // Beenden (Quellenwechsel, neuer Song, App zu): Noch Geplantes verfällt, nichts
            // darf hängen bleiben.
            for c in channels(used) {
                let _ = port.send(&[0xb0 | c, 123, 0]);
            }
        })
        .map_err(|e| format!("MIDI-Thread: {e}"))?;
    Ok(Sender {
        stop,
        thread: Some(thread),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::{ControlEvent, Note, SongInfo, Voice};

    fn voice(track: usize, channel: u8) -> Voice {
        Voice {
            track,
            ..Voice::for_test(track, channel, 1)
        }
    }

    fn note(voice: usize, channel: u8) -> Note {
        Note {
            midi: 60,
            start_s: 0.0,
            duration_s: 1.0,
            velocity: 90,
            voice,
            channel,
        }
    }

    fn control(channel: u8, kind: ControlKind) -> ControlEvent {
        ControlEvent {
            time_s: 0.0,
            channel,
            kind,
        }
    }

    fn song(voices: &[(usize, u8)], controls: Vec<ControlEvent>) -> Song {
        Song {
            info: SongInfo::default(),
            voices: voices.iter().map(|&(t, c)| voice(t, c)).collect(),
            notes: voices
                .iter()
                .enumerate()
                .map(|(i, &(_, c))| note(i, c))
                .collect(),
            controls,
            beats: Vec::new(),
            duration_s: 1.0,
        }
    }

    /// Zwei Spuren auf Kanal 1: die zweite bekommt einen freien Kanal, Regler gehen an beide.
    /// Schlagzeug bleibt auf 10, keine andere Stimme landet dort.
    #[test]
    fn voices_get_their_own_channels_and_drums_stay_on_ten() {
        let s = song(
            &[(1, 0), (2, 0), (3, 9), (4, 1)],
            vec![
                control(0, ControlKind::Program(40)),
                control(9, ControlKind::Program(0)),
            ],
        );
        let (d, used) = device_song(&s);
        let chans: Vec<u8> = d.notes.iter().map(|n| n.channel).collect();
        assert_eq!(chans, [0, 2, 9, 1]);
        assert_eq!(used, 0b10_0000_0111);
        let ctl: Vec<(u8, ControlKind)> = d.controls.iter().map(|c| (c.channel, c.kind)).collect();
        assert_eq!(
            ctl,
            [
                (0, ControlKind::Program(40)),
                (2, ControlKind::Program(40)),
                (9, ControlKind::Program(0))
            ]
        );
        assert_eq!(d.voices, s.voices, "Stimmen bleiben (Bibliothek, Anzeige)");
        assert_eq!(live_channel(used), 15);
    }

    /// Mehr als 15 melodische Stimmen: höchstens 16 Kanäle, Kanal 10 bleibt frei, die übrigen
    /// teilen sich ihren Kanal aus der Datei.
    #[test]
    fn more_voices_than_channels_share_their_original_channel() {
        let voices: Vec<(usize, u8)> = (0..20).map(|t| (t, (t % 3) as u8)).collect();
        let (d, used) = device_song(&song(&voices, Vec::new()));
        assert_eq!(used & (1 << 9), 0, "Kanal 10 nur für Schlagzeug");
        assert!(d.notes.iter().all(|n| n.channel < 16 && n.channel != 9));
        let distinct: std::collections::BTreeSet<u8> = d.notes.iter().map(|n| n.channel).collect();
        assert_eq!(distinct.len(), 15);
        // Ab Stimme 16 kein freier Kanal mehr: der ursprüngliche.
        for (i, n) in d.notes.iter().enumerate().skip(15) {
            assert_eq!(n.channel, voices[i].1, "Stimme {i}");
        }
        assert_eq!(live_channel(0xffff), 15);
        assert_eq!(live_channel(1 << 15), 14);
    }

    fn sink(used: Channels) -> (OutSink, Consumer<Timed>) {
        let (p, c) = RingBuffer::new(RING_CAPACITY);
        (OutSink::song(p, used), c)
    }

    fn drain(c: &mut Consumer<Timed>) -> Vec<(f64, Vec<u8>)> {
        let mut v = Vec::new();
        while let Ok(t) = c.pop() {
            v.push((t.at, t.bytes().to_vec()));
        }
        v
    }

    /// Zeitstempel = Stream-Zeit des Samples, an dem das Ereignis kommt; gerendert wird Stille.
    #[test]
    fn events_carry_the_time_of_their_sample() {
        let (mut s, mut c) = sink(1);
        s.begin_buffer(10.0, 48_000.0);
        s.midi(MidiEvent::NoteOn {
            channel: 0,
            key: 60,
            velocity: 90,
        });
        let (mut l, mut r) = (vec![1.0; 480], vec![1.0; 480]);
        s.render(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|&x| x == 0.0), "still");
        s.midi(MidiEvent::NoteOff {
            channel: 0,
            key: 60,
        });
        s.midi(MidiEvent::Control {
            channel: 0,
            kind: ControlKind::PitchBend(8192),
        });
        assert_eq!(
            drain(&mut c),
            [
                (10.0, vec![0x90, 60, 90]),
                (10.01, vec![0x80, 60, 64]),
                (10.01, vec![0xe0, 0, 64])
            ]
        );
        s.begin_buffer(10.02, 48_000.0);
        s.midi(MidiEvent::NoteOn {
            channel: 0,
            key: 61,
            velocity: 1,
        });
        assert_eq!(drain(&mut c)[0].0, 10.02);
    }

    /// Reset: auf jedem benutzten Kanal Regler zurück, All Notes Off, Bank 0 (nicht auf 10),
    /// Programm 0. Chase schickt Bank und Programm so, wie sie zuletzt galten. All Notes Off auf
    /// allen benutzten Kanälen.
    #[test]
    fn reset_chase_and_all_notes_off_cover_every_used_channel() {
        let (mut s, mut c) = sink((1 << 0) | (1 << 9));
        s.midi(MidiEvent::Reset);
        assert_eq!(
            drain(&mut c).into_iter().map(|e| e.1).collect::<Vec<_>>(),
            [
                vec![0xb0, 121, 0],
                vec![0xb0, 123, 0],
                vec![0xb0, 0, 0],
                vec![0xb0, 32, 0],
                vec![0xc0, 0],
                vec![0xb0, 7, 100],
                vec![0xb0, 10, 64],
                vec![0xb9, 121, 0],
                vec![0xb9, 123, 0],
                vec![0xc9, 0],
                vec![0xb9, 7, 100],
                vec![0xb9, 10, 64],
            ]
        );
        for kind in [
            ControlKind::Controller {
                controller: 0,
                value: 121,
            },
            ControlKind::Controller {
                controller: 32,
                value: 1,
            },
            ControlKind::Program(48),
        ] {
            s.midi(MidiEvent::Control { channel: 0, kind });
        }
        s.midi(MidiEvent::Control {
            channel: 9,
            kind: ControlKind::Program(25),
        });
        drain(&mut c);
        s.midi(MidiEvent::Chase);
        assert_eq!(
            drain(&mut c).into_iter().map(|e| e.1).collect::<Vec<_>>(),
            [
                vec![0xb0, 0, 121],
                vec![0xb0, 32, 1],
                vec![0xc0, 48],
                vec![0xc9, 25]
            ]
        );
        s.midi(MidiEvent::AllNotesOff);
        assert_eq!(
            drain(&mut c).into_iter().map(|e| e.1).collect::<Vec<_>>(),
            [vec![0xb0, 123, 0], vec![0xb9, 123, 0]]
        );
    }

    /// Eigene Töne: Klavier auf dem eigenen Kanal, sofort (ohne Zeitstempel).
    #[test]
    fn live_notes_go_out_at_once_on_their_own_channel() {
        let (p, mut c) = RingBuffer::new(64);
        let mut s = OutSink::live(p, 14);
        s.begin_buffer(5.0, 48_000.0);
        s.midi(MidiEvent::NoteOn {
            channel: 0,
            key: 60,
            velocity: 80,
        });
        let got = drain(&mut c);
        assert!(got.iter().all(|e| e.0 == f64::NEG_INFINITY));
        assert_eq!(
            got.into_iter().map(|e| e.1).collect::<Vec<_>>(),
            [vec![0xce, 0], vec![0xbe, 7, 100], vec![0x9e, 60, 80]]
        );
    }

    #[test]
    fn a_full_ring_drops_and_counts_instead_of_blocking() {
        let (p, _c) = RingBuffer::new(2);
        let mut s = OutSink::song(p, 1);
        for _ in 0..5 {
            s.midi(MidiEvent::AllNotesOff);
        }
        assert_eq!(s.dropped, 3);
    }

    #[test]
    fn safe_mode_lets_only_the_allowed_messages_through() {
        assert_eq!(
            safe(&[0x90, 60, 127]),
            Some([0x90, 60, 70]),
            "Velocity ≤ 70"
        );
        assert_eq!(safe(&[0x80, 60, 64]), Some([0x80, 60, 64]));
        assert_eq!(safe(&[0xc3, 5]), Some([0xc3, 5, 0]));
        for cc in [0, 7, 11, 32, 123] {
            assert!(safe(&[0xb0, cc, 1]).is_some(), "CC {cc}");
        }
        for bytes in [
            &[0xb0, 121, 0][..],
            &[0xb0, 64, 127],
            &[0xb0, 10, 64],
            &[0xe0, 0, 64],
            &[0xf0, 0x7e, 0xf7],
            &[0xd0, 5],
        ] {
            assert_eq!(safe(bytes), None, "{bytes:?}");
        }
    }

    /// Der Sende-Thread schickt jedes Ereignis erst, wenn seine Zeit gekommen ist, eigene Töne
    /// sofort, und beim Beenden All Notes Off auf den benutzten Kanälen.
    #[test]
    fn the_sender_waits_for_each_events_time_and_silences_on_drop() {
        use std::sync::atomic::AtomicU64;
        let clock = Arc::new(AtomicU64::new(0)); // µs
        let c2 = clock.clone();
        let now: Arc<dyn Fn() -> f64 + Send + Sync> =
            Arc::new(move || c2.load(Ordering::SeqCst) as f64 / 1e6);
        let (port, log) = FakePort::new(now.clone());
        let ((mut song_in, mut live_in), out) = rings();
        let sender = spawn_sender(Box::new(port), out, now, 0b11).unwrap();
        song_in.push(Timed::new(0.010, &[0x90, 60, 50])).unwrap();
        song_in.push(Timed::new(0.020, &[0x80, 60, 64])).unwrap();
        live_in
            .push(Timed::new(f64::NEG_INFINITY, &[0x9f, 72, 40]))
            .unwrap();
        let wait_for = |n: usize| {
            for _ in 0..500 {
                if log.lock().unwrap().len() >= n {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            }
        };
        wait_for(1);
        thread::sleep(Duration::from_millis(20));
        assert_eq!(log.lock().unwrap().len(), 1, "nur der eigene Ton");
        clock.store(10_000, Ordering::SeqCst);
        wait_for(2);
        thread::sleep(Duration::from_millis(10));
        assert_eq!(log.lock().unwrap().len(), 2, "erst die Note bei 10 ms");
        clock.store(25_000, Ordering::SeqCst);
        wait_for(3);
        drop(sender);
        let log = log.lock().unwrap().clone();
        let sent: Vec<(f64, Vec<u8>)> = log;
        assert_eq!(
            sent,
            [
                (0.0, vec![0x9f, 72, 40]),
                (0.010, vec![0x90, 60, 50]),
                (0.025, vec![0x80, 60, 64]),
                (0.025, vec![0xb0, 123, 0]),
                (0.025, vec![0xb1, 123, 0]),
            ]
        );
    }
}
