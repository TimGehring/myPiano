//! MIDI-Keyboard: Eingang über `midir` (CoreMIDI), Hot-Plug, Weg der Töne in die App (siehe
//! [[0012-midi-keyboard-und-warte-modus]]).
//!
//! ```text
//! midir-Callback ── parse ──▶ rtrb (pro Verbindung) ──▶ InputFeed::drain (Display-Clock / poll)
//!        └── nudge (unpark der Display-Clock)
//! Watcher-Thread: alle 500 ms Ports abfragen → Devices::step → verbinden / trennen
//!        └── DeviceStatus in den StatusSlot, Waker (View neu: Gerätename)
//! ```
//!
//! Rein und ohne Gerät testbar: [`parse`], [`Devices`] (Auswahl, An-/Abstecken), [`InputFeed`]
//! (mit [`InputFeed::open`] als Fake-Keyboard). Nur [`Watcher`] spricht mit CoreMIDI.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, Thread};
use std::time::Duration;

use rtrb::{Consumer, Producer, RingBuffer};

/// Töne, die die Display-Clock noch nicht abgeholt hat. Sie leert den Ring bei jedem Anschlag
/// (geweckt) und alle 8 ms; 1024 reichen für jede Hand.
const FEED_CAPACITY: usize = 1024;
/// So oft fragt der Watcher die Eingänge ab (An- und Abstecken).
const SCAN_EVERY: Duration = Duration::from_millis(500);

/// Ein Ton vom Keyboard: `velocity` 0 = losgelassen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoteMsg {
    pub key: u8,
    pub velocity: u8,
}

/// Zerlegt rohe MIDI-Bytes (ein Paket, auch mehrere Nachrichten und Running Status) und meldet
/// jeden Ton: Note On, Note On mit Velocity 0 und Note Off (als Velocity 0). Alle Kanäle.
/// Andere Nachrichten, SysEx und Realtime-Bytes werden übersprungen.
pub fn parse(bytes: &[u8], mut out: impl FnMut(NoteMsg)) {
    let mut status: Option<u8> = None;
    let mut data = [0u8; 2];
    let mut have = 0;
    let mut in_sysex = false;
    for &b in bytes {
        if b >= 0xf8 {
            continue; // Realtime (Clock, Active Sensing …) darf überall stehen
        }
        if b & 0x80 != 0 {
            in_sysex = b == 0xf0;
            // System Common (0xf1–0xf7) beendet Running Status.
            status = (b < 0xf0).then_some(b);
            have = 0;
            continue;
        }
        if in_sysex {
            continue;
        }
        let Some(st) = status else {
            continue; // Datenbyte ohne Status
        };
        let needed = match st & 0xf0 {
            0xc0 | 0xd0 => 1,
            _ => 2,
        };
        data[have] = b;
        have += 1;
        if have < needed {
            continue;
        }
        have = 0;
        match st & 0xf0 {
            0x90 => out(NoteMsg {
                key: data[0],
                velocity: data[1],
            }),
            0x80 => out(NoteMsg {
                key: data[0],
                velocity: 0,
            }),
            _ => {}
        }
    }
}

// ───────────────────────────── Geräte (rein) ─────────────────────────────

/// Ein MIDI-Eingang, wie CoreMIDI ihn meldet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortInfo {
    /// Eindeutige ID (bleibt, solange das Gerät da ist).
    pub id: String,
    pub name: String,
}

/// Was der Watcher als Nächstes tun soll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Nothing,
    /// Die aktuelle Verbindung (falls eine) schließen und mit diesem Port verbinden.
    Connect(PortInfo),
    /// Die aktuelle Verbindung schließen, es gibt keinen Ersatz.
    Disconnect,
}

/// Was die UI über die Geräte weiß.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceStatus {
    /// Namen aller Eingänge, in der Reihenfolge von CoreMIDI.
    pub names: Vec<String>,
    /// Name des verbundenen Geräts.
    pub connected: Option<String>,
    /// Gewähltes Keyboard (vom Nutzer oder automatisch, weil es Noten geschickt hat), auch
    /// wenn es gerade fehlt. Wird gespeichert.
    pub chosen: Option<String>,
    /// Namen aller MIDI-Ausgänge (Klangquellen), in der Reihenfolge von CoreMIDI.
    pub outputs: Vec<String>,
}

/// Auswahl des Eingangs, rein. Keyboard ist nur ein Eingang, den der Nutzer gewählt hat oder
/// der Noten geschickt hat (dann gilt er als gewählt). Ein Gerät, das nie Noten sendet (z. B.
/// ein Soundmodul mit MIDI-Eingang), wird so nie zum Keyboard. Fehlt das gewählte, ist keins
/// verbunden, bis es zurückkommt oder ein anderer Eingang Noten schickt.
#[derive(Debug, Clone, Default)]
pub struct Devices {
    ports: Vec<PortInfo>,
    /// Gewählt (Name, gespeichert in der Bibliothek).
    chosen: Option<String>,
    connected: Option<PortInfo>,
    /// Verbinden mit diesem Port ist gescheitert: nicht erneut versuchen, bis sich die
    /// Portliste ändert.
    failed: Option<PortInfo>,
    /// Wird nie automatisch gewählt: der Eingang mit dem Namen des MIDI-Ausgangs, der gerade
    /// spielt. Schickt das Gerät gesendete Noten zurück, würde es sonst zum Keyboard (und mit
    /// „Meine Töne über die App spielen“ zur Rückkopplung).
    exclude: Option<String>,
}

impl Devices {
    /// Neue Portliste. Sagt, was zu tun ist; danach [`Self::connected`] oder [`Self::failed`]
    /// bzw. bei `Disconnect` nichts mehr melden.
    pub fn step(&mut self, ports: &[PortInfo]) -> Action {
        if ports != self.ports.as_slice() {
            self.ports = ports.to_vec();
            self.failed = None;
        }
        let want = self.wanted();
        match (&self.connected, want) {
            (Some(c), Some(w)) if *c == w => Action::Nothing,
            (_, Some(w)) if self.failed.as_ref() == Some(&w) => {
                if self.connected.take().is_some() {
                    Action::Disconnect
                } else {
                    Action::Nothing
                }
            }
            (_, Some(w)) => Action::Connect(w),
            (Some(_), None) => {
                self.connected = None;
                Action::Disconnect
            }
            (None, None) => Action::Nothing,
        }
    }

    /// Der Port, mit dem verbunden sein sollte: der gewählte, wenn er da ist.
    fn wanted(&self) -> Option<PortInfo> {
        let name = self.chosen.as_ref()?;
        self.ports.iter().find(|p| &p.name == name).cloned()
    }

    /// Dieser Eingang hat Noten geschickt. Ist gerade kein gewähltes Keyboard da, wird er es
    /// (außer er heißt wie der spielende Ausgang). `true`, wenn sich die Wahl geändert hat.
    pub fn heard(&mut self, name: &str) -> bool {
        let present = self.wanted().is_some();
        if present
            || self.exclude.as_deref() == Some(name)
            || !self.ports.iter().any(|p| p.name == name)
        {
            return false;
        }
        self.chosen = Some(name.to_owned());
        self.failed = None;
        true
    }

    pub fn connected(&mut self, port: PortInfo) {
        self.connected = Some(port);
        self.failed = None;
    }

    pub fn failed(&mut self, port: PortInfo) {
        self.connected = None;
        self.failed = Some(port);
    }

    /// Der Nutzer wählt ein Gerät (Name) bzw. die gespeicherte Wahl beim Start. Wirkt mit dem
    /// nächsten [`Self::step`].
    pub fn choose(&mut self, name: Option<String>) {
        self.chosen = name;
        self.failed = None;
    }

    pub fn set_exclude(&mut self, name: Option<String>) {
        self.exclude = name;
    }

    /// Verbunden ist schon ein Keyboard oder ein Eingang, der als Keyboard taugen könnte?
    pub fn is_keyboard(&self, id: &str) -> bool {
        self.connected.as_ref().is_some_and(|c| c.id == id)
    }

    pub fn status(&self, outputs: &[String]) -> DeviceStatus {
        DeviceStatus {
            names: self.ports.iter().map(|p| p.name.clone()).collect(),
            connected: self.connected.as_ref().map(|p| p.name.clone()),
            chosen: self.chosen.clone(),
            outputs: outputs.to_vec(),
        }
    }
}

// ───────────────────────────── Weg der Töne ─────────────────────────────

/// Der Ring der aktuellen Verbindung, geteilt zwischen Watcher (setzt ihn bei jeder neuen
/// Verbindung) und Leser (Display-Clock oder `poll`). Die Generation zählt jede Änderung: Der
/// Leser lässt dann alle gedrückten Tasten los (ein abgezogenes Gerät schickt kein Note Off).
/// Klone teilen sich den Slot.
#[derive(Clone)]
pub struct InputFeed {
    slot: Arc<Mutex<Option<Consumer<NoteMsg>>>>,
    generation: Arc<AtomicU64>,
    /// Weckt den Leser nach jedem Paket (im Fenster: `unpark` der Display-Clock).
    nudge: Arc<dyn Fn() + Send + Sync>,
}

impl InputFeed {
    pub fn new(nudge: Arc<dyn Fn() + Send + Sync>) -> InputFeed {
        InputFeed {
            slot: Arc::new(Mutex::new(None)),
            generation: Arc::new(AtomicU64::new(0)),
            nudge,
        }
    }

    fn slot(&self) -> std::sync::MutexGuard<'_, Option<Consumer<NoteMsg>>> {
        self.slot.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Neue Verbindung: neuer Ring, der Leser liest ab jetzt ihn. Den Producer bekommt der
    /// midir-Callback (in Tests das Fake-Keyboard, siehe [`FakeKeyboard`]).
    pub fn open(&self) -> Producer<NoteMsg> {
        let (producer, consumer) = RingBuffer::new(FEED_CAPACITY);
        *self.slot() = Some(consumer);
        self.generation.fetch_add(1, Ordering::Relaxed);
        (self.nudge)();
        producer
    }

    /// Keine Verbindung mehr.
    pub fn close(&self) {
        *self.slot() = None;
        self.generation.fetch_add(1, Ordering::Relaxed);
        (self.nudge)();
    }

    pub fn nudge(&self) -> Arc<dyn Fn() + Send + Sync> {
        self.nudge.clone()
    }

    /// Hat die Verbindung seit `generation` (zuletzt gesehen) gewechselt? Aktualisiert sie.
    pub fn reconnected(&self, generation: &mut u64) -> bool {
        let now = self.generation.load(Ordering::Relaxed);
        std::mem::replace(generation, now) != now
    }

    /// Alle Töne der aktuellen Verbindung abholen.
    pub fn drain(&self, mut f: impl FnMut(NoteMsg)) {
        if let Some(consumer) = self.slot().as_mut() {
            while let Ok(msg) = consumer.pop() {
                f(msg);
            }
        }
    }
}

/// Fake-Eingabe für Tests: schreibt wie der midir-Callback in den Ring einer Verbindung.
pub struct FakeKeyboard {
    producer: Producer<NoteMsg>,
    nudge: Arc<dyn Fn() + Send + Sync>,
}

impl FakeKeyboard {
    /// „Steckt an“: öffnet eine Verbindung im Feed.
    pub fn plug(feed: &InputFeed) -> FakeKeyboard {
        FakeKeyboard {
            producer: feed.open(),
            nudge: feed.nudge(),
        }
    }

    /// Rohe MIDI-Bytes, wie vom Gerät.
    pub fn send(&mut self, bytes: &[u8]) {
        let producer = &mut self.producer;
        parse(bytes, |m| {
            let _ = producer.push(m);
        });
        (self.nudge)();
    }

    pub fn down(&mut self, key: u8) {
        self.send(&[0x90, key, 100]);
    }

    #[cfg(test)]
    pub fn up(&mut self, key: u8) {
        self.send(&[0x80, key, 64]);
    }
}

// ───────────────────────────── Watcher (CoreMIDI) ─────────────────────────────

/// Gerätestand für die UI, geteilt zwischen Watcher (schreibt) und `State` (liest in `poll`),
/// dazu die Wahl des Nutzers. In Tests schreibt der Test selbst hinein.
#[derive(Default)]
pub struct StatusSlot {
    status: Mutex<DeviceStatus>,
    changed: AtomicBool,
    choice: Mutex<Option<Option<String>>>,
    exclude: Mutex<Option<Option<String>>>,
    /// Der Watcher-Thread, zum Wecken nach einer Wahl.
    watcher: Mutex<Option<Thread>>,
}

impl StatusSlot {
    fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Neuer Stand. `true`, wenn er sich geändert hat.
    pub fn publish(&self, status: DeviceStatus) -> bool {
        let mut current = StatusSlot::lock(&self.status);
        if *current == status {
            return false;
        }
        *current = status;
        self.changed.store(true, Ordering::Release);
        true
    }

    /// Der neue Stand, wenn er sich seit dem letzten Aufruf geändert hat.
    pub fn take_change(&self) -> Option<DeviceStatus> {
        self.changed
            .swap(false, Ordering::Acquire)
            .then(|| StatusSlot::lock(&self.status).clone())
    }

    /// Wahl des Nutzers an den Watcher.
    pub fn choose(&self, name: Option<String>) {
        *StatusSlot::lock(&self.choice) = Some(name);
        if let Some(t) = StatusSlot::lock(&self.watcher).as_ref() {
            t.unpark();
        }
    }

    fn take_choice(&self) -> Option<Option<String>> {
        StatusSlot::lock(&self.choice).take()
    }

    /// Name des spielenden MIDI-Ausgangs (nie automatisch als Keyboard, siehe [`Devices`]).
    pub fn exclude(&self, name: Option<String>) {
        *StatusSlot::lock(&self.exclude) = Some(name);
        if let Some(t) = StatusSlot::lock(&self.watcher).as_ref() {
            t.unpark();
        }
    }

    fn take_exclude(&self) -> Option<Option<String>> {
        StatusSlot::lock(&self.exclude).take()
    }

    #[cfg(test)]
    pub fn take_choice_for_test(&self) -> Option<Option<String>> {
        self.take_choice()
    }

    #[cfg(test)]
    pub fn take_exclude_for_test(&self) -> Option<Option<String>> {
        self.take_exclude()
    }
}

/// Startet den Watcher-Thread. Im Main-Thread aufrufen: Der erste CoreMIDI-Client meldet neue
/// Geräte über die Run-Loop des Threads, der ihn anlegt (siehe ADR 0012). `changed` wird nach
/// jeder Änderung des Gerätestands aufgerufen (View neu).
pub fn spawn_watcher(
    feed: InputFeed,
    slot: Arc<StatusSlot>,
    changed: Arc<dyn Fn() + Send + Sync>,
) -> Result<(), String> {
    let scanner = midir::MidiInput::new("myPiano").map_err(|e| format!("CoreMIDI: {e}"))?;
    let out_scanner =
        midir::MidiOutput::new("myPiano Ausgänge").map_err(|e| format!("CoreMIDI: {e}"))?;
    let watch = slot.clone();
    let handle = thread::Builder::new()
        .name("midi-watcher".into())
        .spawn(move || {
            let mut devices = Devices::default();
            let mut connection: Option<midir::MidiInputConnection<Producer<NoteMsg>>> = None;
            let mut probes = Probes::default();
            loop {
                if let Some(choice) = watch.take_choice() {
                    devices.choose(choice);
                }
                if let Some(exclude) = watch.take_exclude() {
                    devices.set_exclude(exclude);
                }
                let ports: Vec<PortInfo> = scanner
                    .ports()
                    .iter()
                    .map(|p| PortInfo {
                        id: p.id(),
                        name: scanner.port_name(p).unwrap_or_else(|_| "MIDI-Gerät".into()),
                    })
                    .collect();
                let outputs: Vec<String> = out_scanner
                    .ports()
                    .iter()
                    .filter_map(|p| out_scanner.port_name(p).ok())
                    .collect();
                // Erst die neue Liste übernehmen, dann zählen, wer Noten geschickt hat.
                let _ = devices.step(&ports);
                for name in probes.heard() {
                    if devices.heard(&name) {
                        eprintln!("MIDI: {name} hat Noten geschickt, ist jetzt das Keyboard");
                    }
                }
                match devices.step(&ports) {
                    Action::Nothing => {}
                    Action::Disconnect => {
                        if let Some(c) = connection.take() {
                            c.close();
                        }
                        feed.close();
                        eprintln!("MIDI: getrennt");
                    }
                    Action::Connect(port) => {
                        if let Some(c) = connection.take() {
                            c.close();
                            feed.close();
                        }
                        probes.drop_port(&port.id);
                        match connect(&scanner, &port, &feed) {
                            Ok(c) => {
                                eprintln!("MIDI: verbunden mit {}", port.name);
                                connection = Some(c);
                                devices.connected(port);
                            }
                            Err(e) => {
                                eprintln!("MIDI: {} nicht verbunden: {e}", port.name);
                                feed.close();
                                devices.failed(port);
                            }
                        }
                    }
                }
                probes.update(&scanner, &ports, &devices);
                if watch.publish(devices.status(&outputs)) {
                    changed();
                }
                thread::park_timeout(SCAN_EVERY);
            }
        })
        .map_err(|e| format!("MIDI-Thread: {e}"))?;
    *StatusSlot::lock(&slot.watcher) = Some(handle.thread().clone());
    Ok(())
}

/// Mithören an allen Eingängen, die (noch) nicht das Keyboard sind: Schickt einer Noten, setzt
/// sein Callback ein Flag und weckt den Watcher. Die Töne selbst gehen nirgends hin.
#[derive(Default)]
struct Probes {
    /// Port-ID → (Name, Verbindung, hat Noten geschickt).
    open: Vec<(
        String,
        String,
        midir::MidiInputConnection<()>,
        Arc<AtomicBool>,
    )>,
    /// Gescheiterte Ports (erst wieder versuchen, wenn sich die Liste ändert).
    failed: Vec<String>,
    last: Vec<PortInfo>,
}

impl Probes {
    fn heard(&self) -> Vec<String> {
        self.open
            .iter()
            .filter(|p| p.3.swap(false, Ordering::AcqRel))
            .map(|p| p.1.clone())
            .collect()
    }

    fn drop_port(&mut self, id: &str) {
        if let Some(i) = self.open.iter().position(|p| p.0 == id) {
            let (_, _, conn, _) = self.open.remove(i);
            conn.close();
        }
    }

    fn update(&mut self, scanner: &midir::MidiInput, ports: &[PortInfo], devices: &Devices) {
        if ports != self.last.as_slice() {
            self.last = ports.to_vec();
            self.failed.clear();
        }
        let stale: Vec<String> = self
            .open
            .iter()
            .filter(|p| devices.is_keyboard(&p.0) || !ports.iter().any(|q| q.id == p.0))
            .map(|p| p.0.clone())
            .collect();
        for id in stale {
            self.drop_port(&id);
        }
        for port in ports {
            if devices.is_keyboard(&port.id)
                || self.failed.contains(&port.id)
                || self.open.iter().any(|p| p.0 == port.id)
            {
                continue;
            }
            match probe(scanner, port) {
                Ok((conn, flag)) => {
                    self.open
                        .push((port.id.clone(), port.name.clone(), conn, flag))
                }
                Err(e) => {
                    eprintln!("MIDI: {} nicht abgehört: {e}", port.name);
                    self.failed.push(port.id.clone());
                }
            }
        }
    }
}

/// Hört an `port` mit: Das Flag geht an, sobald ein Note On kommt, und der Watcher wird geweckt.
fn probe(
    scanner: &midir::MidiInput,
    port: &PortInfo,
) -> Result<(midir::MidiInputConnection<()>, Arc<AtomicBool>), String> {
    let found = scanner
        .find_port_by_id(&port.id)
        .ok_or("Gerät nicht mehr da")?;
    let mut input = midir::MidiInput::new("myPiano Mithören").map_err(|e| e.to_string())?;
    input.ignore(midir::Ignore::All);
    let flag = Arc::new(AtomicBool::new(false));
    let set = flag.clone();
    let watcher = thread::current();
    let conn = input
        .connect(
            &found,
            "myPiano Mithören",
            move |_, bytes, _| {
                let mut note = false;
                parse(bytes, |m| note |= m.velocity > 0);
                if note && !set.swap(true, Ordering::AcqRel) {
                    watcher.unpark();
                }
            },
            (),
        )
        .map_err(|e| e.to_string())?;
    Ok((conn, flag))
}

/// Eine Verbindung zu `port`. Eigener CoreMIDI-Client pro Verbindung (`connect` verbraucht
/// ihn), eigener Ring (bei einem Fehler verwirft `connect` das Datenobjekt).
fn connect(
    scanner: &midir::MidiInput,
    port: &PortInfo,
    feed: &InputFeed,
) -> Result<midir::MidiInputConnection<Producer<NoteMsg>>, String> {
    let found = scanner
        .find_port_by_id(&port.id)
        .ok_or("Gerät nicht mehr da")?;
    let mut input = midir::MidiInput::new("myPiano Eingang").map_err(|e| e.to_string())?;
    // Nur Töne interessieren; SysEx, Timing und Active Sensing gar nicht erst zustellen.
    input.ignore(midir::Ignore::All);
    let nudge = feed.nudge();
    input
        .connect(
            &found,
            "myPiano",
            move |_, bytes, producer: &mut Producer<NoteMsg>| {
                // Nie blockieren: Ring voll → Ton verwerfen (passiert nur, wenn niemand liest).
                parse(bytes, |m| {
                    let _ = producer.push(m);
                });
                nudge();
            },
            feed.open(),
        )
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(bytes: &[u8]) -> Vec<(u8, u8)> {
        let mut v = Vec::new();
        parse(bytes, |m| v.push((m.key, m.velocity)));
        v
    }

    #[test]
    fn note_on_off_and_velocity_zero() {
        assert_eq!(parsed(&[0x90, 60, 100]), [(60, 100)]);
        assert_eq!(parsed(&[0x93, 61, 1]), [(61, 1)], "jeder Kanal");
        assert_eq!(
            parsed(&[0x90, 60, 0]),
            [(60, 0)],
            "Velocity 0 = losgelassen"
        );
        assert_eq!(parsed(&[0x80, 60, 64]), [(60, 0)], "Note Off");
    }

    #[test]
    fn several_messages_running_status_and_noise() {
        assert_eq!(
            parsed(&[0x90, 60, 90, 64, 80, 60, 0]),
            [(60, 90), (64, 80), (60, 0)],
            "Running Status"
        );
        assert_eq!(
            parsed(&[
                0xb0, 64, 127, 0x90, 62, 70, 0xc0, 5, 0xe0, 0, 64, 0x80, 62, 0
            ]),
            [(62, 70), (62, 0)],
            "Pedal, Program, Pitch Bend übersprungen"
        );
        assert_eq!(
            parsed(&[0x90, 0xf8, 60, 0xfe, 100]),
            [(60, 100)],
            "Realtime mitten in einer Nachricht"
        );
        assert_eq!(
            parsed(&[0xf0, 0x7e, 0x90, 0xf7, 0x90, 48, 30]),
            [(48, 30)],
            "SysEx (auch mit Bytes, die nach Status aussehen) übersprungen"
        );
        assert_eq!(
            parsed(&[60, 100, 0x90, 61]),
            [],
            "Daten ohne Status, abgeschnitten"
        );
        assert_eq!(parsed(&[0x90, 60, 100, 0xf6, 61, 100]), [(60, 100)]);
    }

    fn port(id: &str, name: &str) -> PortInfo {
        PortInfo {
            id: id.into(),
            name: name.into(),
        }
    }

    /// Ein Eingang, der nie Noten schickt (Soundmodul), wird nie zum Keyboard. Der erste, der
    /// Noten schickt, wird es und gilt als gewählt: Abgesteckt ist keins verbunden, er kommt
    /// beim Wiederanstecken zurück.
    #[test]
    fn a_device_becomes_the_keyboard_only_once_it_sends_notes() {
        let mut d = Devices::default();
        let module = port("1", "MB PRO.DX");
        let piano = port("2", "Digital Piano");
        assert_eq!(d.step(std::slice::from_ref(&module)), Action::Nothing);
        assert_eq!(d.status(&[]).connected, None, "Soundmodul nicht angehakt");
        assert!(!d.heard("Pad"), "unbekannter Eingang");
        let both = [module.clone(), piano.clone()];
        assert_eq!(d.step(&both), Action::Nothing);
        assert!(d.heard("Digital Piano"));
        assert_eq!(d.step(&both), Action::Connect(piano.clone()));
        d.connected(piano.clone());
        assert_eq!(d.status(&[]).chosen.as_deref(), Some("Digital Piano"));
        assert!(!d.heard("MB PRO.DX"), "das Keyboard ist da: bleibt");
        // Abgesteckt: keins (das Modul übernimmt nicht).
        assert_eq!(d.step(std::slice::from_ref(&module)), Action::Disconnect);
        assert_eq!(d.step(std::slice::from_ref(&module)), Action::Nothing);
        // Zurück: wieder verbunden.
        assert_eq!(d.step(&both), Action::Connect(piano.clone()));
        d.connected(piano);
        assert_eq!(d.status(&["Out".into()]).outputs, ["Out"]);
        assert_eq!(d.step(&[]), Action::Disconnect);
    }

    /// Fehlt das gewählte, darf ein anderes durch Noten übernehmen (und wird gewählt); der
    /// Eingang mit dem Namen des spielenden Ausgangs nie automatisch, aber von Hand.
    #[test]
    fn chosen_devices_win_and_the_output_device_is_never_picked_by_itself() {
        let mut d = Devices::default();
        let piano = port("1", "Digital Piano");
        let module = port("2", "MB PRO.DX");
        d.choose(Some("Digital Piano".into()));
        assert_eq!(
            d.step(std::slice::from_ref(&piano)),
            Action::Connect(piano.clone())
        );
        d.connected(piano.clone());
        assert_eq!(d.step(std::slice::from_ref(&module)), Action::Disconnect);
        d.set_exclude(Some("MB PRO.DX".into()));
        assert!(!d.heard("MB PRO.DX"), "Echo des Klangmoduls");
        assert_eq!(d.step(std::slice::from_ref(&module)), Action::Nothing);
        d.set_exclude(None);
        assert!(d.heard("MB PRO.DX"));
        assert_eq!(
            d.step(std::slice::from_ref(&module)),
            Action::Connect(module.clone())
        );
        d.connected(module.clone());
        // Von Hand zurück aufs Klavier.
        d.choose(Some("Digital Piano".into()));
        let both = [piano.clone(), module];
        assert_eq!(d.step(&both), Action::Connect(piano));
    }

    /// Scheitert das Verbinden, nicht alle 500 ms neu versuchen, sondern erst, wenn sich die
    /// Liste ändert.
    #[test]
    fn a_failed_connection_is_retried_only_after_a_change() {
        let mut d = Devices::default();
        let piano = port("1", "Digital Piano");
        d.choose(Some("Digital Piano".into()));
        assert_eq!(
            d.step(std::slice::from_ref(&piano)),
            Action::Connect(piano.clone())
        );
        d.failed(piano.clone());
        assert_eq!(d.step(std::slice::from_ref(&piano)), Action::Nothing);
        assert_eq!(d.status(&[]).connected, None);
        let pad = port("2", "Pad");
        assert_eq!(
            d.step(&[piano.clone(), pad]),
            Action::Connect(piano),
            "neue Liste: neuer Versuch"
        );
    }

    #[test]
    fn the_feed_delivers_notes_and_reports_new_connections() {
        let nudged = Arc::new(AtomicU64::new(0));
        let counter = nudged.clone();
        let feed = InputFeed::new(Arc::new(move || {
            counter.fetch_add(1, Ordering::Relaxed);
        }));
        let mut seen = 0;
        let mut got = Vec::new();
        assert!(!feed.reconnected(&mut seen), "noch nichts");
        feed.drain(|m| got.push(m));
        let mut keys = FakeKeyboard::plug(&feed);
        keys.down(60);
        keys.send(&[0x90, 64, 80, 60, 0]);
        assert!(feed.reconnected(&mut seen), "neue Verbindung");
        feed.drain(|m| got.push(m));
        assert_eq!(
            got,
            [
                NoteMsg {
                    key: 60,
                    velocity: 100
                },
                NoteMsg {
                    key: 64,
                    velocity: 80
                },
                NoteMsg {
                    key: 60,
                    velocity: 0
                },
            ]
        );
        assert!(nudged.load(Ordering::Relaxed) >= 3, "Leser geweckt");
        assert!(!feed.reconnected(&mut seen));
        feed.drain(|_| panic!("leer"));
        feed.close();
        assert!(feed.reconnected(&mut seen), "getrennt");
    }

    #[test]
    fn the_status_slot_reports_changes_once() {
        let slot = StatusSlot::default();
        assert_eq!(slot.take_change(), None);
        let status = DeviceStatus {
            names: vec!["Digital Piano".into()],
            connected: Some("Digital Piano".into()),
            ..DeviceStatus::default()
        };
        assert!(slot.publish(status.clone()));
        assert_eq!(slot.take_change(), Some(status.clone()));
        assert_eq!(slot.take_change(), None);
        assert!(!slot.publish(status));
        assert_eq!(slot.take_change(), None, "unverändert");
        slot.choose(Some("Pad".into()));
        assert_eq!(slot.take_choice(), Some(Some("Pad".into())));
        assert_eq!(slot.take_choice(), None);
    }
}
