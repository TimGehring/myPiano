//! Erklären & Orientierung (Schritt 14, `docs/design/ux-pass-2.md`): Tooltips im eigenen
//! Hinweis-Stil, „i“-Info-Boxen, Tastenkürzel-Übersicht, Erster Start, Zustand des
//! Keyboard-Chips.

use super::*;

/// Tooltip unter der Maus: Er erscheint erst, wenn die Maus [`style::HINT_DELAY_S`] auf
/// demselben Element ruht (wie ein nativer Tooltip). `due` setzt das erste `poll` nach dem
/// Betreten (der Handler kennt keine Uhrzeit).
#[derive(Debug, Default, Clone)]
pub struct HintState {
    pub hovered: Option<String>,
    due: Option<f64>,
    pub shown: bool,
}

/// Welche „i“-Box in der Seitenleiste offen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfoTopic {
    Practice,
    Split,
    /// Übe-Hilfen (Vorzähler, Tempo steigern).
    Aids,
}

/// Was der Keyboard-Chip in der Bedienleiste zeigt (Tabelle in Abschnitt 1). Ein Zustand zur
/// Zeit, Vorrang: Ausgang getrennt > Klangquelle lädt > Keyboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChipState {
    /// Kein MIDI-Eingang (außer dem des spielenden Ausgangs).
    NoInput,
    /// Ein Eingang ist da, hat aber noch keine Taste geschickt (Schritt 11b).
    PressKey(String),
    Connected(String),
    /// Neue Klangquelle lädt, die alte spielt weiter (Anzeigename).
    Loading(String),
    /// Der MIDI-Ausgang ist weg (Portname); es spielt die SoundFont (Anzeigename).
    Lost {
        port: String,
        font: String,
    },
}

/// Warum der Warte-Modus nicht geht (für Schalter und Tooltip).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitBlock {
    NoInput,
    PressKey(String),
}

impl State {
    // ─────────── Tooltips ───────────

    /// Maus betritt (`inside`) oder verlässt ein Element mit Tooltip.
    pub fn hover_hint(&mut self, key: &str, inside: bool, tx: &mut Tx) {
        if inside {
            if self.hint.hovered.as_deref() != Some(key) {
                self.hint = HintState {
                    hovered: Some(key.to_owned()),
                    due: None,
                    shown: false,
                };
                tx.wake_after(Duration::from_secs_f64(style::HINT_DELAY_S));
            }
        } else if self.hint.hovered.as_deref() == Some(key) {
            self.hint = HintState::default();
        }
    }

    /// Ein Klick versteckt den Tooltip (wie bei AppKit), bis die Maus das Element verlässt.
    pub fn press_hides_hint(&mut self, key: &str) {
        if self.hint.hovered.as_deref() == Some(key) {
            self.hint.shown = false;
            self.hint.due = Some(f64::INFINITY);
        }
    }

    /// Touch: Tooltip sofort zeigen (langer Druck, siehe [`State::touch_hint`]).
    pub(crate) fn show_hint_now(&mut self, key: &str) {
        self.hint = HintState {
            hovered: Some(key.to_owned()),
            due: Some(f64::INFINITY),
            shown: true,
        };
    }

    /// Touch: Finger losgelassen, der Tooltip von `key` verschwindet.
    pub(crate) fn hide_hint(&mut self, key: &str) {
        if self.hint.hovered.as_deref() == Some(key) {
            self.hint = HintState::default();
        }
    }

    /// Zeigt das Element `key` gerade seinen Tooltip?
    pub fn hint_shown(&self, key: &str) -> bool {
        self.hint.shown && self.hint.hovered.as_deref() == Some(key)
    }

    /// Aus `poll`: Ruht die Maus lange genug, erscheint der Tooltip. `true` = View neu.
    pub(crate) fn poll_hint(&mut self, t: f64, tx: &mut Tx) -> bool {
        if self.hint.hovered.is_none() || self.hint.shown {
            return false;
        }
        let due = *self.hint.due.get_or_insert(t + style::HINT_DELAY_S);
        if t >= due {
            self.hint.shown = true;
            return true;
        }
        if due.is_finite() {
            tx.wake_after(Duration::from_secs_f64(due - t));
        }
        false
    }

    // ─────────── „i“-Boxen, Übersicht, Erster Start ───────────

    /// „i“ neben Üben/Trennpunkt: öffnet die Box, erneuter Klick schließt sie.
    pub fn toggle_info(&mut self, topic: InfoTopic) {
        self.info = (self.info != Some(topic)).then_some(topic);
    }

    /// Taste ? und Menü Hilfe → Tastenkürzel…
    pub fn toggle_shortcuts(&mut self) {
        self.shortcuts_open = !self.shortcuts_open;
    }

    /// Menü Hilfe → Erste Schritte: zeigt den Erster-Start-Bildschirm einmal, auch mit
    /// gefüllter Bibliothek (bis ein Song geöffnet oder er geschlossen wird).
    pub fn show_welcome(&mut self) {
        self.welcome_requested = true;
        self.shortcuts_open = false;
    }

    pub fn close_welcome(&mut self) {
        self.welcome_requested = false;
    }

    /// Erster Start: solange die Bibliothek leer ist (noch nie ein Song geöffnet) und kein Song
    /// offen ist, oder auf Wunsch aus dem Menü.
    pub fn welcome_shown(&self) -> bool {
        self.welcome_requested
            || (self.start_screen && !self.sync_test && self.library.songs.is_empty())
    }

    /// Esc: schließt, was offen ist (Übersicht, „i“-Box, Erste Schritte auf Wunsch). `true`,
    /// wenn etwas zu war.
    pub(crate) fn escape(&mut self) -> bool {
        if self.shortcuts_open {
            self.shortcuts_open = false;
        } else if self.info.is_some() {
            self.info = None;
        } else if self.welcome_requested {
            self.welcome_requested = false;
        } else if self.tap.tempo_open {
            self.tap.tempo_open = false;
        } else if self.tap.panel_open {
            self.close_panel();
        } else {
            return false;
        }
        true
    }

    // ─────────── Keyboard-Chip, Warte-Modus ───────────

    /// Anzeigename einer SoundFont (Dateiname): Titel aus dem Ordner, sonst ohne Endung.
    pub(crate) fn font_title(&self, file: &str) -> String {
        self.fonts
            .files
            .iter()
            .find(|f| f.name == file)
            .map_or_else(
                || soundfonts::title_of(file).to_owned(),
                |f| f.title().to_owned(),
            )
    }

    /// Ein Eingang, der als Keyboard in Frage kommt, aber noch keine Taste geschickt hat: der
    /// erste, der nicht zum gewählten oder spielenden MIDI-Ausgang gehört (ein Soundmodul mit
    /// Eingang wird nie Keyboard, siehe `input::Devices`).
    pub fn input_waiting_for_key(&self) -> Option<&str> {
        if self.input.device().is_some() {
            return None;
        }
        let outputs = [self.output.as_deref(), self.fonts.wanted_output()];
        self.input
            .status
            .names
            .iter()
            .map(String::as_str)
            .find(|n| !outputs.contains(&Some(n)))
    }

    pub fn chip_state(&self) -> ChipState {
        if let Some(port) = &self.lost_output {
            let font = self
                .font
                .as_ref()
                .map(|f| f.name.clone())
                .or_else(|| self.fonts.wanted_file().map(|f| f.name.clone()))
                .map_or_else(
                    || self.texts().menus.the_soundfont.to_owned(),
                    |f| self.font_title(&f),
                );
            return ChipState::Lost {
                port: port.clone(),
                font,
            };
        }
        if let Some(loading) = &self.fonts.loading
            && self.fonts.load_kind != LoadKind::Start
        {
            let name = if self.input.status.outputs.contains(loading)
                || self.fonts.wanted_output() == Some(loading.as_str())
            {
                loading.clone()
            } else {
                self.font_title(loading)
            };
            return ChipState::Loading(name);
        }
        if let Some(name) = self.input.device() {
            return ChipState::Connected(name.to_owned());
        }
        match self.input_waiting_for_key() {
            Some(name) => ChipState::PressKey(name.to_owned()),
            None => ChipState::NoInput,
        }
    }

    /// Warum der Warte-Modus aus ist (`None`: er geht).
    pub fn wait_block(&self) -> Option<WaitBlock> {
        if self.input.device().is_some() {
            return None;
        }
        Some(match self.input_waiting_for_key() {
            Some(name) => WaitBlock::PressKey(name.to_owned()),
            None => WaitBlock::NoInput,
        })
    }

    /// Hinweis über der Roll: „Erneut verbinden“ wählt den verlorenen Ausgang wieder.
    pub fn reconnect_output(&mut self) {
        if let Some(port) = self.lost_output.clone() {
            self.choose_output(&port);
        }
    }

    /// Ist der verlorene Ausgang wieder angeschlossen (Button „Erneut verbinden“ aktiv)?
    pub fn lost_output_back(&self) -> bool {
        self.lost_output
            .as_ref()
            .is_some_and(|p| self.input.status.outputs.contains(p))
    }
}
