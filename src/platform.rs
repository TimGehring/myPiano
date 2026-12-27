//! Plattform-Weichen der App (Schritt 19, siehe docs/windows-port.md): Texte und Schalter, die
//! sich zwischen macOS und Windows unterscheiden. Die Werte für macOS sind genau die von vor
//! Schritt 19. Geräte und Dateien bleiben in ihren Adaptern (`adapters/`), dort mit eigenem
//! `cfg`.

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

/// MIDI-Schnittstelle des Systems, als Vorsatz in Fehlermeldungen von midir.
pub const MIDI_API: &str = if cfg!(any(target_os = "macos", target_os = "ios")) {
    "CoreMIDI"
} else if cfg!(target_os = "windows") {
    "Windows MIDI"
} else {
    "ALSA"
};

#[cfg(test)]
mod tests {
    use super::*;

    /// Auf dem Mac bleibt alles wie vor Schritt 19.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_keeps_its_texts() {
        let t = &crate::i18n::DE.platform;
        assert_eq!(t.file_manager, "Finder");
        const { assert!(NATIVE_MENU) };
        assert_eq!(t.open_cap, "⌘ O");
        assert_eq!(t.open_keys, "⌘O");
        assert_eq!(MIDI_API, "CoreMIDI");
        const { assert!(!TOUCH) };
    }

    #[cfg(target_os = "ios")]
    #[test]
    fn ipad_has_its_own_texts() {
        let t = &crate::i18n::DE.platform;
        assert_eq!(t.file_manager, "Dateien-App");
        const { assert!(TOUCH && !NATIVE_MENU) };
        assert_eq!(t.open_keys, "⌘O");
        assert_eq!(MIDI_API, "CoreMIDI");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_has_its_own_texts() {
        let t = &crate::i18n::DE.platform;
        assert_eq!(t.file_manager, "Explorer");
        const { assert!(!NATIVE_MENU) };
        assert_eq!(t.open_cap, "Strg O");
        assert_eq!(t.soundfont_dir, r"%APPDATA%\myPiano\soundfonts");
    }
}
