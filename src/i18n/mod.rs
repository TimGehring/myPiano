//! Texte der Oberfläche als typisierte Tabelle ([[0026-zwei-sprachen-texttabelle]]): ein
//! Struct pro Bereich, Felder sind feste Texte oder Funktionen (Platzhalter, Plural). Eine
//! Sprache ist eine `static` dieses Typs; fehlt ein Feld, kompiliert sie nicht.
//!
//! Zugriff in der View über [`crate::app::State::texts`], sonst über [`current`].

pub mod aids;
#[cfg(test)]
pub(crate) mod check;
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

use crate::lang::Lang;

/// Gilt gerade Englisch? Gesetzt nur von [`set_current`] (aus `State`, wenn die Sprache
/// feststeht oder sich ändert, und in `main` vor der Kommandozeile).
#[cfg(not(test))]
static ENGLISH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// In Tests pro Thread: Die Tests laufen parallel, jeder `Runtime` auf seinem Thread; ein Test,
// der auf Englisch schaltet, darf die anderen nicht treffen.
#[cfg(test)]
thread_local! {
    static ENGLISH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Die Sprache für Stellen ohne `State` (Adapter, Hintergrund-Threads, `main`): siehe
/// [`current`]. Bis `State` sie setzt, deutsch.
pub fn set_current(lang: Lang) {
    let english = lang == Lang::English;
    #[cfg(not(test))]
    ENGLISH.store(english, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    ENGLISH.with(|e| e.set(english));
}

pub fn current_lang() -> Lang {
    #[cfg(not(test))]
    let english = ENGLISH.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    let english = ENGLISH.with(std::cell::Cell::get);
    if english { Lang::English } else { Lang::German }
}

/// Texte für Stellen ohne `State` (Adapter, Hintergrund-Threads, `main` vor dem Start): die
/// Sprache, die gerade gilt. Die View nimmt [`crate::app::State::texts`].
pub fn current() -> &'static Texts {
    texts(current_lang())
}

pub fn texts(lang: Lang) -> &'static Texts {
    match lang {
        Lang::German => &DE,
        Lang::English => &EN,
    }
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

/// Englisch.
pub static EN: Texts = Texts {
    toolbar: toolbar::EN,
    practice: practice::EN,
    voices: voices::EN,
    touch: touch::EN,
    aids: aids::EN,
    songs: songs::EN,
    menus: menus::EN,
    shortcuts: shortcuts::EN,
    platform: platform::EN,
    errors: errors::EN,
    sound: sound::EN,
    cli: cli::EN,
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
