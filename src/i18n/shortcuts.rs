//! Tastenkürzel-Übersicht: Gruppen, Beschreibungen, Tastenkappen mit Wörtern.

use crate::{Action, Group};

pub struct Shortcuts {
    pub title: &'static str,
    pub close_hint: &'static str,
    pub group: fn(Group) -> &'static str,
    pub what: fn(Action) -> &'static str,
    /// Tastenkappe der Leertaste.
    pub space: &'static str,
}

pub const DE: Shortcuts = Shortcuts {
    title: "Tastenkürzel",
    close_hint: "Schließen mit Esc oder ?",
    group: |group| match group {
        Group::Playback => "Wiedergabe",
        Group::Practice => "Üben",
        Group::File => "Datei",
        Group::Help => "Hilfe",
    },
    what: |action| match action {
        Action::PlayPause => "Play / Pause",
        Action::BarBack => "einen Takt zurück",
        Action::BarForward => "einen Takt vor",
        Action::LoopStart => "Loop-Anfang setzen",
        Action::LoopEnd => "Loop-Ende setzen",
        Action::LoopToggle => "Loop an / aus",
        Action::Wait => "Warte-Modus an / aus",
        Action::CountIn => "Vorzähler an / aus",
        Action::Open => "Song öffnen",
        Action::Shortcuts => "diese Übersicht",
    },
    space: "Leertaste",
};

pub const EN: Shortcuts = Shortcuts {
    title: "Keyboard shortcuts",
    close_hint: "Close with Esc or ?",
    group: |group| match group {
        Group::Playback => "Playback",
        Group::Practice => "Practice",
        Group::File => "File",
        Group::Help => "Help",
    },
    what: |action| match action {
        Action::PlayPause => "Play / Pause",
        Action::BarBack => "back one bar",
        Action::BarForward => "forward one bar",
        Action::LoopStart => "set loop start",
        Action::LoopEnd => "set loop end",
        Action::LoopToggle => "loop on / off",
        Action::Wait => "wait mode on / off",
        Action::CountIn => "count-in on / off",
        Action::Open => "open song",
        Action::Shortcuts => "this overview",
    },
    space: "Space",
};
