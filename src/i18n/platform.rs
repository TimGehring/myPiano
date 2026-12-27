//! Texte, die von Plattform und Sprache abhängen (Dateimanager, Tastenkürzel, Ordner).

pub struct Platform {
    /// Dateimanager in Texten („Ordner im Finder zeigen“).
    pub file_manager: &'static str,
    /// Tastenkappe für „Song öffnen“ in der Übersicht.
    pub open_cap: &'static str,
    /// Kürzel für „Song öffnen“ in Tooltips.
    pub open_keys: &'static str,
    /// Der SoundFont-Ordner, wie er im Hinweis „Ohne Ton“ steht.
    pub soundfont_dir: &'static str,
}

/// iPad mit Hardware-Tastatur: ⌘ wie am Mac (ohne natives Menü).
const CMD: bool = cfg!(any(target_os = "macos", target_os = "ios"));

pub const DE: Platform = Platform {
    file_manager: if cfg!(target_os = "macos") {
        "Finder"
    } else if cfg!(target_os = "ios") {
        "Dateien-App"
    } else if cfg!(target_os = "windows") {
        "Explorer"
    } else {
        "Dateimanager"
    },
    open_cap: if CMD { "⌘ O" } else { "Strg O" },
    open_keys: if CMD { "⌘O" } else { "Strg+O" },
    soundfont_dir: if cfg!(target_os = "windows") {
        r"%APPDATA%\myPiano\soundfonts"
    } else if cfg!(target_os = "ios") {
        "myPiano › SoundFonts (Finder über USB)"
    } else {
        "~/Library/Application Support/myPiano/soundfonts"
    },
};

pub const EN: Platform = Platform {
    file_manager: if cfg!(target_os = "macos") {
        "Finder"
    } else if cfg!(target_os = "ios") {
        "Files app"
    } else if cfg!(target_os = "windows") {
        "Explorer"
    } else {
        "file manager"
    },
    open_cap: if CMD { "⌘ O" } else { "Ctrl O" },
    open_keys: if CMD { "⌘O" } else { "Ctrl+O" },
    soundfont_dir: if cfg!(target_os = "windows") {
        r"%APPDATA%\myPiano\soundfonts"
    } else if cfg!(target_os = "ios") {
        "myPiano › SoundFonts (Finder via USB)"
    } else {
        "~/Library/Application Support/myPiano/soundfonts"
    },
};
