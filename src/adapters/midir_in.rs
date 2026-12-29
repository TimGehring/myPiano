//! Adapter midir (CoreMIDI), Eingang: Watcher-Thread (Hot-Plug, Mithören an allen Eingängen,
//! Verbindung zum gewählten Keyboard). Die Regeln (welches Gerät, wann verbinden) stehen in
//! [`crate::input::Devices`], die Töne gehen in den [`InputFeed`].

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use rtrb::Producer;

use crate::input::*;
use crate::ports::{KeyboardWatcher, Wake};

/// So oft fragt der Watcher die Eingänge ab (An- und Abstecken).
const SCAN_EVERY: Duration = Duration::from_millis(500);

/// Der Adapter für [`KeyboardWatcher`]: CoreMIDI über midir.
pub struct MidirWatcher;

impl KeyboardWatcher for MidirWatcher {
    fn spawn(&mut self, feed: InputFeed, slot: Arc<StatusSlot>, wake: Wake) -> Result<(), String> {
        spawn_watcher(feed, slot, wake)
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
    let scanner = midir::MidiInput::new("myPiano")
        .map_err(|e| format!("{}: {e}", crate::platform::MIDI_API))?;
    let out_scanner = midir::MidiOutput::new("myPiano Ausgänge")
        .map_err(|e| format!("{}: {e}", crate::platform::MIDI_API))?;
    let watch = slot.clone();
    let handle = thread::Builder::new()
        .name("midi-watcher".into())
        .spawn(move || {
            let mut devices = Devices::default();
            let mut connection: Option<midir::MidiInputConnection<Producer<InputMsg>>> = None;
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
                        name: scanner
                            .port_name(p)
                            .unwrap_or_else(|_| crate::i18n::current().errors.midi_device.into()),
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
    slot.set_watcher(handle.thread().clone());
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
) -> Result<midir::MidiInputConnection<Producer<InputMsg>>, String> {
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
            move |_, bytes, producer: &mut Producer<InputMsg>| {
                // Nie blockieren: Ring voll → Ton verwerfen (passiert nur, wenn niemand liest).
                parse_input(bytes, |m| {
                    let _ = producer.push(m);
                });
                nudge();
            },
            feed.open(),
        )
        .map_err(|e| e.to_string())
}
