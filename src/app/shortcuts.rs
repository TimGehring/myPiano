//! Tastenbelegung an EINER Stelle (Schritt 14): `on_key_capture`/`on_key` lösen Tasten nur über
//! [`action_for`] auf, die Tastenkürzel-Übersicht und das Menü (⌘O) lesen dieselbe Tabelle
//! [`SHORTCUTS`]. Neue Taste = neue Zeile hier, dann steht sie automatisch in der Übersicht.

use super::*;

/// Was eine Taste tut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    PlayPause,
    BarBack,
    BarForward,
    LoopStart,
    LoopEnd,
    LoopToggle,
    Wait,
    CountIn,
    Open,
    Shortcuts,
}

/// Gruppe in der Übersicht (Reihenfolge = Reihenfolge der Spalten, zeilenweise).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Playback,
    Practice,
    File,
    Help,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Playback, Group::Practice, Group::File, Group::Help];

    pub fn title(self) -> &'static str {
        match self {
            Group::Playback => "Wiedergabe",
            Group::Practice => "Üben",
            Group::File => "Datei",
            Group::Help => "Hilfe",
        }
    }
}

/// Welche Taste: ein Zeichen (ohne Groß-/Kleinschreibung), eine Pfeiltaste, oder ⌘ + Zeichen
/// (das löst das native Menü aus, nicht `on_key`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keys {
    Text(&'static str),
    Left,
    Right,
    Cmd(&'static str),
}

/// Eine Zeile der Belegung. `capture`: läuft vor dem fokussierten Element (`on_key_capture`),
/// sonst danach (`on_key`, ein fokussierter Regler behält ← / →). `repeat`: gilt auch beim
/// Gedrückthalten.
#[derive(Debug, Clone, Copy)]
pub struct Shortcut {
    pub keys: &'static [Keys],
    /// Beschriftung der Tastenkappe(n) in der Übersicht.
    pub caps: &'static [&'static str],
    pub what: &'static str,
    pub group: Group,
    pub action: Action,
    pub capture: bool,
    pub repeat: bool,
}

/// Die ganze Belegung (Spezifikation Abschnitt 4).
pub const SHORTCUTS: &[Shortcut] = &[
    Shortcut {
        keys: &[Keys::Text(" ")],
        caps: &["Leertaste"],
        what: "Play / Pause",
        group: Group::Playback,
        action: Action::PlayPause,
        capture: true,
        repeat: false,
    },
    Shortcut {
        keys: &[Keys::Left],
        caps: &["←"],
        what: "einen Takt zurück",
        group: Group::Playback,
        action: Action::BarBack,
        capture: false,
        repeat: true,
    },
    Shortcut {
        keys: &[Keys::Right],
        caps: &["→"],
        what: "einen Takt vor",
        group: Group::Playback,
        action: Action::BarForward,
        capture: false,
        repeat: true,
    },
    Shortcut {
        keys: &[Keys::Text("a")],
        caps: &["A"],
        what: "Loop-Anfang setzen",
        group: Group::Practice,
        action: Action::LoopStart,
        capture: false,
        repeat: false,
    },
    Shortcut {
        keys: &[Keys::Text("b")],
        caps: &["B"],
        what: "Loop-Ende setzen",
        group: Group::Practice,
        action: Action::LoopEnd,
        capture: false,
        repeat: false,
    },
    Shortcut {
        keys: &[Keys::Text("l")],
        caps: &["L"],
        what: "Loop an / aus",
        group: Group::Practice,
        action: Action::LoopToggle,
        capture: false,
        repeat: false,
    },
    Shortcut {
        keys: &[Keys::Text("w")],
        caps: &["W"],
        what: "Warte-Modus an / aus",
        group: Group::Practice,
        action: Action::Wait,
        capture: false,
        repeat: false,
    },
    Shortcut {
        keys: &[Keys::Text("v")],
        caps: &["V"],
        what: "Vorzähler an / aus",
        group: Group::Practice,
        action: Action::CountIn,
        capture: false,
        repeat: false,
    },
    Shortcut {
        keys: &[Keys::Cmd("o")],
        caps: &[crate::platform::OPEN_CAP],
        what: "Song öffnen",
        group: Group::File,
        action: Action::Open,
        capture: false,
        repeat: false,
    },
    Shortcut {
        keys: &[Keys::Text("?")],
        caps: &["?"],
        what: "diese Übersicht",
        group: Group::Help,
        action: Action::Shortcuts,
        capture: true,
        repeat: false,
    },
];

impl Keys {
    /// Passt das Ereignis zu dieser Taste? ⌘-Tasten nur ohne natives Menü (`native_menu`,
    /// sonst nimmt sie das Menü): dann ⌘ bzw. Strg (Runes `Mods::cmd`) + Zeichen.
    fn matches(self, ev: &KeyEvent, native_menu: bool) -> bool {
        if let Keys::Cmd(want) = self {
            return !native_menu
                && ev.mods.cmd
                && !ev.mods.alt
                && matches!(&ev.key, Key::Text(t) if t.eq_ignore_ascii_case(want));
        }
        if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
            return false;
        }
        match (self, &ev.key) {
            (Keys::Text(want), Key::Text(t)) => t.eq_ignore_ascii_case(want),
            (Keys::Left, Key::Left) => true,
            (Keys::Right, Key::Right) => true,
            _ => false,
        }
    }

    /// Kürzel für das native Menü (`"cmd+o"`).
    pub fn menu_shortcut(self) -> Option<String> {
        match self {
            Keys::Cmd(c) => Some(format!("cmd+{c}")),
            _ => None,
        }
    }
}

/// Die Zeile für dieses Ereignis in dieser Phase (`capture` = vor dem Fokus). `native_menu`:
/// siehe [`State::native_menu`].
pub fn shortcut_for(ev: &KeyEvent, capture: bool, native_menu: bool) -> Option<&'static Shortcut> {
    SHORTCUTS
        .iter()
        .filter(|s| s.capture == capture)
        .find(|s| s.keys.iter().any(|k| k.matches(ev, native_menu)))
}

/// Die Taste einer Aktion fürs Menü (`"cmd+o"`).
pub fn menu_shortcut(action: Action) -> Option<String> {
    SHORTCUTS
        .iter()
        .find(|s| s.action == action)
        .and_then(|s| s.keys.iter().find_map(|k| k.menu_shortcut()))
}

impl State {
    /// Führt eine Aktion aus (Tasten und Menü).
    pub fn run(&mut self, action: Action, tx: &mut Tx) {
        match action {
            Action::PlayPause => self.toggle_play(),
            Action::BarBack => self.bar_back(),
            Action::BarForward => self.bar_forward(),
            Action::LoopStart => self.mark_loop_start(),
            Action::LoopEnd => self.mark_loop_end(),
            Action::LoopToggle => self.toggle_loop(),
            Action::Wait => self.toggle_wait(),
            Action::CountIn => self.toggle_count_in(),
            Action::Open => crate::ui::open_dialog(self, tx),
            Action::Shortcuts => self.toggle_shortcuts(),
        }
    }
}
