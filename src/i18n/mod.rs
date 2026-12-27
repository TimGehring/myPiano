//! Texte der Oberfläche als typisierte Tabelle ([[0026-zwei-sprachen-texttabelle]]): ein
//! Struct pro Bereich, Felder sind feste Texte oder Funktionen (Platzhalter, Plural). Eine
//! Sprache ist eine `static` dieses Typs; fehlt ein Feld, kompiliert sie nicht.
//!
//! Zugriff in der View über [`crate::app::State::texts`]. Bis Phase c gibt es nur [`DE`].

pub mod aids;
pub mod cli;
pub mod errors;
pub mod menus;
pub mod platform;
pub mod practice;
pub mod shortcuts;
pub mod songs;
pub mod sound;
pub mod toolbar;
pub mod touch;
pub mod voices;

/// Texte für Stellen ohne `State` (Adapter, Hintergrund-Threads, `main` vor dem Start): die
/// Sprache, die gerade gilt. Bis Phase c immer [`DE`]; danach setzt `State` sie, wenn sich die
/// Sprache ändert. Die View nimmt [`crate::app::State::texts`].
pub fn current() -> &'static Texts {
    &DE
}

/// Alle Texte einer Sprache.
pub struct Texts {
    pub toolbar: toolbar::Toolbar,
    pub practice: practice::Practice,
    pub voices: voices::Voices,
    pub touch: touch::Touch,
    pub aids: aids::Aids,
    pub songs: songs::Songs,
    pub menus: menus::Menus,
    pub shortcuts: shortcuts::Shortcuts,
    pub platform: platform::Platform,
    pub errors: errors::Errors,
    pub sound: sound::Sound,
    pub cli: cli::Cli,
}

/// Deutsch.
pub static DE: Texts = Texts {
    toolbar: toolbar::DE,
    practice: practice::DE,
    voices: voices::DE,
    touch: touch::DE,
    aids: aids::DE,
    songs: songs::DE,
    menus: menus::DE,
    shortcuts: shortcuts::DE,
    platform: platform::DE,
    errors: errors::DE,
    sound: sound::DE,
    cli: cli::DE,
};

#[cfg(test)]
mod tests {
    use super::*;

    /// Aus dem Kern hierher gezogen: Der Kern liefert nur noch Daten.
    #[test]
    fn texts_built_from_core_data() {
        use crate::aids::RampStatus;
        use crate::library::Ago;
        use crate::song::mix::Preset;
        let ramp = DE.aids.ramp_status;
        let running = RampStatus::Running {
            pass: 1,
            pct: 60.0,
            target: 100,
        };
        assert_eq!(
            ramp(running),
            "Tempo steigern: **Durchlauf 1 · 60 % → 100 %**"
        );
        let reached = RampStatus::Reached {
            pass: 9,
            target: 100,
        };
        assert_eq!(
            ramp(reached),
            "Tempo steigern: **Durchlauf 9 · Zieltempo erreicht**"
        );
        let ago = |a| (DE.songs.recent_detail)("3:25", a);
        assert_eq!(ago(Ago::JustNow), "3:25 · zuletzt geübt gerade eben");
        assert_eq!(ago(Ago::Minutes(1)), "3:25 · zuletzt geübt vor 1 Minute");
        assert_eq!(ago(Ago::Hours(5)), "3:25 · zuletzt geübt vor 5 Stunden");
        assert_eq!(ago(Ago::Yesterday), "3:25 · zuletzt geübt gestern");
        assert_eq!(ago(Ago::Days(3)), "3:25 · zuletzt geübt vor 3 Tagen");
        assert_eq!(ago(Ago::Weeks(1)), "3:25 · zuletzt geübt vor 1 Woche");
        assert_eq!(ago(Ago::Months(2)), "3:25 · zuletzt geübt vor 2 Monaten");
        assert_eq!(ago(Ago::Years(1)), "3:25 · zuletzt geübt vor 1 Jahr");
        let missing = DE.sound.instruments_missing;
        assert_eq!(missing(1), "1 Instrument fehlt in dieser SoundFont");
        assert_eq!(missing(2), "2 Instrumente fehlen in dieser SoundFont");
        let presets = Preset::ALL.map(DE.voices.preset);
        assert_eq!(presets, ["Nur Klavier", "Melodie", "Alles"]);
    }

    /// Jeder Schalter hat eine Beschreibung.
    #[test]
    fn every_cli_flag_is_described() {
        for name in crate::cli::WITH_VALUE.iter().chain(&crate::cli::FLAGS) {
            assert!(!(DE.cli.flag)(name).is_empty(), "{name}");
        }
    }
}
