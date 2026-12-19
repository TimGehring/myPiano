//! MIDI-Keyboard und Warte-Modus.

use super::*;

/// Hinweis, wenn das Keyboard im Warte-Modus abgezogen wurde.
pub(crate) const DEVICE_LOST: &str = "MIDI-Keyboard getrennt – Wiedergabe angehalten";

/// Wie weit der Watcher ist.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum WatcherState {
    /// Noch nicht gestartet (headless und in Tests bleibt es dabei).
    Idle,
    Running,
    /// CoreMIDI ließ sich nicht starten. `due`: Zeit (`poll`) des nächsten Versuchs, gesetzt
    /// beim ersten `poll` nach dem Fehlschlag.
    Failed {
        failures: usize,
        due: Option<f64>,
    },
}

/// MIDI-Keyboard: Geräte, Warte-Modus, eigene Töne (siehe `input`, `practice`).
pub struct InputState {
    /// Geräte, wie der Watcher sie zuletzt gemeldet hat.
    pub status: DeviceStatus,
    /// Vom Watcher geschrieben, in `poll` gelesen (in Tests vom Test).
    pub slot: Arc<StatusSlot>,
    /// Ring der aktuellen Verbindung (im Fenster liest ihn die Display-Clock).
    pub feed: InputFeed,
    /// Headless: liest den Feed in `poll`. Im Fenster wandert er in `setup` in den
    /// Display-Clock-Thread.
    pub(crate) side: Option<InputSide>,
    /// Warte-Modus eingeschaltet (wirksam nur mit Gerät, siehe [`State::wait_active`]).
    pub wait_on: bool,
    /// „Meine Töne über die App spielen“ (global gespeichert), geteilt mit dem Leser.
    pub play_own: bool,
    sound: Arc<AtomicBool>,
    /// Falsche Noten während der Wiedergabe (zählt `InputSide`, „nur wenn fehlerfrei“).
    wrong: Arc<std::sync::atomic::AtomicU32>,
    /// Hinweis (Gerät im Warte-Modus abgezogen).
    pub notice: Option<String>,
    /// Display-Clock-Thread, sobald er läuft: der Feed weckt ihn nach jedem Anschlag.
    pub(crate) display_thread: Arc<OnceLock<Thread>>,
    /// Gewähltes Keyboard (gespeichert), auch wenn es gerade fehlt.
    pub chosen: Option<String>,
    /// Startet den Watcher (im Fenster `midir_in::MidirWatcher`, in Tests ein Fake).
    pub(crate) starter: Box<dyn KeyboardWatcher>,
    pub(crate) watcher: WatcherState,
}

impl InputState {
    pub(crate) fn new() -> InputState {
        let display_thread: Arc<OnceLock<Thread>> = Arc::default();
        let thread = display_thread.clone();
        let feed = InputFeed::new(Arc::new(move || {
            if let Some(t) = thread.get() {
                t.unpark();
            }
        }));
        let sound = Arc::new(AtomicBool::new(false));
        let wrong = Arc::new(std::sync::atomic::AtomicU32::new(0));
        InputState {
            status: DeviceStatus::default(),
            slot: Arc::default(),
            side: Some(InputSide::new(feed.clone(), sound.clone(), wrong.clone())),
            feed,
            wait_on: false,
            play_own: false,
            sound,
            wrong,
            notice: None,
            display_thread,
            chosen: None,
            starter: Box::new(midir_in::MidirWatcher),
            watcher: WatcherState::Idle,
        }
    }

    pub fn device(&self) -> Option<&str> {
        self.status.connected.as_deref()
    }

    /// Falsche Noten bisher (monoton, läuft über).
    pub fn wrong_notes(&self) -> u32 {
        self.wrong.load(Ordering::Relaxed)
    }
}

impl State {
    // ─────────── MIDI-Keyboard & Warte-Modus ───────────

    /// Wirkt der Warte-Modus gerade? Eingeschaltet, ein Gerät ist verbunden, ein Song offen.
    pub fn wait_active(&self) -> bool {
        self.input.wait_on && self.input.device().is_some() && !self.start_screen
    }

    /// Warte-Plan der sichtbaren Stimmen an die Uhr (oder keinen).
    pub(crate) fn apply_wait(&mut self) {
        let plan = self
            .wait_active()
            .then(|| Arc::new(self.timeline.wait_plan()));
        self.clock.set_wait(plan);
        self.clock_changed();
    }

    /// Taste W und Schalter: Warte-Modus an/aus. Ohne Gerät nichts (der Schalter ist dann
    /// ausgegraut).
    pub fn toggle_wait(&mut self) {
        if self.input.device().is_none() {
            return;
        }
        self.input.wait_on = !self.input.wait_on;
        if !self.input.wait_on {
            self.input.notice = None;
        }
        self.apply_wait();
    }

    pub fn set_play_own(&mut self, on: bool) {
        self.input.play_own = on;
        self.input.sound.store(on, Ordering::Relaxed);
    }

    /// Startet den Watcher. Nur im Main-Thread (`setup`, `poll`): Der erste CoreMIDI-Client
    /// meldet neue Geräte über die Run-Loop des Threads, der ihn anlegt. Scheitert der Start,
    /// versucht es [`Self::retry_watcher`] nach [`input::retry_delay_s`] erneut.
    pub(crate) fn start_watcher(&mut self) {
        let failures = match self.input.watcher {
            WatcherState::Running => return,
            WatcherState::Idle => 0,
            WatcherState::Failed { failures, .. } => failures,
        };
        let changed: Waker = self.wake.clone().unwrap_or_else(|| Arc::new(|| {}));
        let started =
            self.input
                .starter
                .spawn(self.input.feed.clone(), self.input.slot.clone(), changed);
        self.input.watcher = match started {
            Ok(()) => {
                if failures > 0 {
                    eprintln!("MIDI: an (nach {failures} gescheiterten Versuchen)");
                }
                WatcherState::Running
            }
            Err(e) => {
                let failures = failures + 1;
                eprintln!(
                    "MIDI aus: {e} (neuer Versuch in {} s)",
                    input::retry_delay_s(failures)
                );
                WatcherState::Failed {
                    failures,
                    due: None,
                }
            }
        };
    }

    /// Aus `poll`: Nach einem gescheiterten Start zur Zeit `due` erneut versuchen und bis
    /// dahin per `wake_after` wiederkommen.
    pub(crate) fn retry_watcher(&mut self, t: f64, tx: &mut Tx) {
        let WatcherState::Failed { failures, due } = &mut self.input.watcher else {
            return;
        };
        let at = *due.get_or_insert(t + input::retry_delay_s(*failures));
        if t >= at {
            self.start_watcher();
            if let WatcherState::Failed { failures, due } = &mut self.input.watcher {
                let at = t + input::retry_delay_s(*failures);
                *due = Some(at);
                tx.wake_after(Duration::from_secs_f64(at - t));
            }
        } else {
            tx.wake_after(Duration::from_secs_f64(at - t));
        }
    }

    /// Gerät aus dem Popup-Menü (Name).
    pub fn choose_device(&mut self, name: &str) {
        self.input.slot.choose(Some(name.to_owned()));
    }

    /// Neuer Gerätestand vom Watcher (in `poll`). Gerät weg, während der Warte-Modus wirkt:
    /// Wiedergabe anhalten und Hinweis. `true`, wenn sich etwas geändert hat (View neu).
    pub(crate) fn poll_devices(&mut self) -> bool {
        let Some(status) = self.input.slot.take_change() else {
            return false;
        };
        let was_waiting = self.wait_active();
        self.input.chosen.clone_from(&status.chosen);
        let lost = self
            .output
            .clone()
            .filter(|port| !status.outputs.contains(port));
        self.input.status = status;
        if let Some(port) = lost {
            self.output_lost(&port);
        }
        if self.input.device().is_some() {
            self.input.notice = None;
        } else if was_waiting {
            if self.clock.is_playing() {
                self.clock.pause();
            }
            self.input.notice = Some(DEVICE_LOST.into());
        }
        self.apply_wait();
        true
    }
}
