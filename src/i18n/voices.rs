//! Stimmenliste (Seitenleiste und iPad-Panel): Zähler, Vorauswahl, Sehen/Hören, Lautstärke.

use crate::song::mix::Preset;

pub struct Voices {
    pub heading: &'static str,
    /// Sichtbar, hörbar.
    pub counts: fn(usize, usize) -> String,
    pub presets: &'static str,
    pub preset: fn(Preset) -> &'static str,
    pub notes: fn(usize) -> String,
    /// Mit Stimmenname.
    pub see: fn(&str) -> String,
    pub hear: fn(&str) -> String,
    pub no_song: &'static str,
    pub no_notes: &'static str,
    /// Lautstärke in Prozent („80 %“).
    pub percent: fn(u8) -> String,
    /// Regler-Name mit Stimmenname.
    pub volume_of: fn(&str) -> String,
    /// Regler-Name auf dem iPad, mit Stimmenname und Wert.
    pub volume_of_pct: fn(&str, u8) -> String,
    pub volume_pct: fn(u8) -> String,
    pub muted_at: fn(u8) -> String,
    pub muted_body: &'static str,
    pub expand: &'static str,
    pub hide: &'static str,
    pub show: &'static str,
    /// Knopf-Beschriftung stumm (iPad) und Bedienungshilfe.
    pub muted_caption: &'static str,
    pub muted: &'static str,
    pub volume: &'static str,
    pub volume_touch_body: &'static str,
    pub mute: &'static str,
    pub unmute: &'static str,
}

pub const DE: Voices = Voices {
    heading: "Stimmen",
    counts: |shown, heard| format!("{shown} sichtbar · {heard} hörbar"),
    presets: "Vorauswahl",
    preset: |p| match p {
        Preset::PianoOnly => "Nur Klavier",
        Preset::Melody => "Melodie",
        Preset::All => "Alles",
    },
    notes: |n| match n {
        1 => "1 Note".to_string(),
        n => format!("{n} Noten"),
    },
    see: |name| format!("{name} sehen"),
    hear: |name| format!("{name} hören"),
    no_song: "Noch kein Song geöffnet",
    no_notes: "Keine Noten im Song",
    percent: |v| format!("{v} %"),
    volume_of: |name| format!("{name} Lautstärke"),
    volume_of_pct: |name, v| format!("{name} Lautstärke {v} %"),
    volume_pct: |v| format!("Lautstärke {v} %"),
    muted_at: |v| format!("Stumm (Regler auf {v} %)"),
    muted_body: "Klick auf den Lautsprecher oder zieh den Regler, um die Stimme wieder zu hören.",
    expand: "Stimmen einblenden",
    hide: "Ausblenden",
    show: "Einblenden",
    muted_caption: "stumm",
    muted: "Stumm",
    volume: "Lautstärke",
    volume_touch_body: "Tippen: Regler auf und zu. Doppeltippen: stumm oder wieder hörbar.",
    mute: "Stumm schalten",
    unmute: "Wieder hören",
};

pub const EN: Voices = Voices {
    heading: "Voices",
    counts: |shown, heard| format!("{shown} visible · {heard} audible"),
    presets: "Presets",
    preset: |p| match p {
        Preset::PianoOnly => "Piano only",
        Preset::Melody => "Melody",
        Preset::All => "All",
    },
    notes: |n| match n {
        1 => "1 note".to_string(),
        n => format!("{n} notes"),
    },
    see: |name| format!("Show {name}"),
    hear: |name| format!("Hear {name}"),
    no_song: "No song open yet",
    no_notes: "No notes in this song",
    percent: |v| format!("{v}%"),
    volume_of: |name| format!("{name} volume"),
    volume_of_pct: |name, v| format!("{name} volume {v}%"),
    volume_pct: |v| format!("Volume {v}%"),
    muted_at: |v| format!("Muted (slider at {v}%)"),
    muted_body: "Click the speaker or drag the slider to hear this voice again.",
    expand: "Show voices",
    hide: "Hide",
    show: "Show",
    muted_caption: "muted",
    muted: "Muted",
    volume: "Volume",
    volume_touch_body: "Tap: open or close the slider. Double-tap: mute or unmute.",
    mute: "Mute",
    unmute: "Unmute",
};
