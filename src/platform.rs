//! Plattform-Weichen der App (Schritt 19, siehe docs/windows-port.md): Texte und Schalter, die
//! sich zwischen macOS und Windows unterscheiden. Die Werte für macOS sind genau die von vor
//! Schritt 19. Geräte und Dateien bleiben in ihren Adaptern (`adapters/`), dort mit eigenem
//! `cfg`.

/// Name des Dateimanagers in Texten („Ordner im Finder zeigen“, „Doppelklick im Finder“).
pub const FILE_MANAGER: &str = if cfg!(target_os = "macos") {
    "Finder"
} else if cfg!(target_os = "ios") {
    "Dateien-App"
} else if cfg!(target_os = "windows") {
    "Explorer"
} else {
    "Dateimanager"
};

/// Gibt es das native Menü der Menüleiste (Ablage, Hilfe)? Nur auf macOS. Windows hängt bei
/// eigener Titelleiste (`App::titlebar`) keine Win32-Menüleiste an (Rune, `App::menu_item`).
/// Ohne natives Menü zeigt die Bedienleiste links den Menü-Knopf (`app-menu`) mit denselben
/// Funktionen, und ⌘-Kürzel laufen über `on_key` (Strg).
pub const NATIVE_MENU: bool = cfg!(target_os = "macos");

/// Touch-Bedienung (Schritt 20 Teil 2, `docs/design/ipad-touch.md`): iPad. Startwert von
/// `State::touch`; ein Feld, damit Tests und Snapshots die iPad-Oberfläche auf dem Mac prüfen.
pub const TOUCH: bool = cfg!(target_os = "ios");

/// Kommen geöffnete Dateien als Startargumente (`mypiano.exe C:\…\x.mid`)? Windows und
/// Linux ja: Rune ruft `App::on_open_files` dort nie (Windows) bzw. nicht für `%F` auf, ein
/// zweiter Start reicht seine Argumente über `rune::single_instance` an `App::on_open_args`
/// des ersten. macOS nein: Dort kommen sie über Launch Services (`on_open_files`), und die
/// Kommandozeile nimmt wie bisher keine bloße Datei an.
pub const FILE_ARGS: bool = !cfg!(target_os = "macos");

/// Name für `rune::single_instance` (= `id` im App-Bundle, Cargo.toml).
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub const INSTANCE_ID: &str = "de.timgehring.mypiano";

/// Tastenkappe für „Song öffnen“ in der Übersicht und in Tooltips.
/// iPad mit Hardware-Tastatur: ⌘ wie am Mac (ohne natives Menü).
pub const OPEN_CAP: &str = if NATIVE_MENU || TOUCH {
    "⌘ O"
} else {
    "Strg O"
};
/// Dasselbe ohne Leerzeichen, für Tooltips („Song öffnen (⌘O)“).
pub const OPEN_KEYS: &str = if NATIVE_MENU || TOUCH {
    "⌘O"
} else {
    "Strg+O"
};

/// MIDI-Schnittstelle des Systems, als Vorsatz in Fehlermeldungen von midir.
pub const MIDI_API: &str = if cfg!(any(target_os = "macos", target_os = "ios")) {
    "CoreMIDI"
} else if cfg!(target_os = "windows") {
    "Windows MIDI"
} else {
    "ALSA"
};

/// Der SoundFont-Ordner, wie er im Hinweis „Ohne Ton“ steht.
pub const SOUNDFONT_DIR_TEXT: &str = if cfg!(target_os = "windows") {
    r"%APPDATA%\myPiano\soundfonts"
} else if cfg!(target_os = "ios") {
    "myPiano › SoundFonts (Finder über USB)"
} else {
    "~/Library/Application Support/myPiano/soundfonts"
};

#[cfg(test)]
mod tests {
    use super::*;

    /// Auf dem Mac bleibt alles wie vor Schritt 19.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_keeps_its_texts() {
        assert_eq!(FILE_MANAGER, "Finder");
        const { assert!(NATIVE_MENU) };
        assert_eq!(OPEN_CAP, "⌘ O");
        assert_eq!(OPEN_KEYS, "⌘O");
        assert_eq!(MIDI_API, "CoreMIDI");
        const { assert!(!TOUCH) };
    }

    #[cfg(target_os = "ios")]
    #[test]
    fn ipad_has_its_own_texts() {
        assert_eq!(FILE_MANAGER, "Dateien-App");
        const { assert!(TOUCH && !NATIVE_MENU) };
        assert_eq!(OPEN_KEYS, "⌘O");
        assert_eq!(MIDI_API, "CoreMIDI");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_has_its_own_texts() {
        assert_eq!(FILE_MANAGER, "Explorer");
        const { assert!(!NATIVE_MENU) };
        assert_eq!(OPEN_CAP, "Strg O");
        assert_eq!(SOUNDFONT_DIR_TEXT, r"%APPDATA%\myPiano\soundfonts");
    }
}
