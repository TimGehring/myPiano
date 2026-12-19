//! MIDI-Keyboard und Warte-Modus.

use super::*;

/// Hinweis, wenn das Keyboard im Warte-Modus abgezogen wurde.
pub(crate) const DEVICE_LOST: &str = "MIDI-Keyboard getrennt – Wiedergabe angehalten";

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
    /// Hinweis (Gerät im Warte-Modus abgezogen).
    pub notice: Option<String>,
    /// Display-Clock-Thread, sobald er läuft: der Feed weckt ihn nach jedem Anschlag.
    pub(crate) display_thread: Arc<OnceLock<Thread>>,
    /// Gewähltes Keyboard (gespeichert), auch wenn es gerade fehlt.
    pub chosen: Option<String>,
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
        InputState {
            status: DeviceStatus::default(),
            slot: Arc::default(),
            side: Some(InputSide::new(feed.clone(), sound.clone())),
            feed,
            wait_on: false,
            play_own: false,
            sound,
            notice: None,
            display_thread,
            chosen: None,
        }
    }

    pub fn device(&self) -> Option<&str> {
        self.status.connected.as_deref()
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
