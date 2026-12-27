//! Sprache der Oberfläche ([[0026-zwei-sprachen-texttabelle]]). Der Kern kennt sie nur als
//! Parameter reiner Funktionen (Stimmen- und Instrumentnamen); die Texte selbst stehen in der
//! App.

use crate::theory::NoteNaming;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    German,
    /// Standard, wenn das System weder Deutsch noch Englisch bevorzugt.
    #[default]
    English,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::German, Lang::English];

    /// Aus den bevorzugten Sprachen des Systems (BCP-47, wichtigste zuerst, z. B. `de-AT`,
    /// `en-US`): Die erste, die Deutsch oder Englisch ist, entscheidet. Sonst Englisch, auch
    /// bei `fr-FR` allein.
    pub fn from_system<S: AsRef<str>>(preferred: &[S]) -> Lang {
        preferred
            .iter()
            .find_map(|tag| {
                let primary = tag.as_ref().split(['-', '_']).next()?.to_ascii_lowercase();
                match primary.as_str() {
                    "de" => Some(Lang::German),
                    "en" => Some(Lang::English),
                    _ => None,
                }
            })
            .unwrap_or_default()
    }

    /// Tonnamen, wenn keine eigene Wahl getroffen ist: wie die Sprache.
    pub fn note_naming(self) -> NoteNaming {
        match self {
            Lang::German => NoteNaming::German,
            Lang::English => NoteNaming::English,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_language_picks_the_first_german_or_english_tag() {
        assert_eq!(Lang::from_system(&["de-DE"]), Lang::German);
        assert_eq!(Lang::from_system(&["de-AT", "en-US"]), Lang::German);
        assert_eq!(Lang::from_system(&["en-GB", "de-DE"]), Lang::English);
        assert_eq!(Lang::from_system(&["fr-FR", "de-CH"]), Lang::German);
        assert_eq!(Lang::from_system(&["fr-FR"]), Lang::English);
        assert_eq!(Lang::from_system(&["DE_de"]), Lang::German);
        assert_eq!(Lang::from_system::<&str>(&[]), Lang::English);
        // „dea“ ist nicht Deutsch.
        assert_eq!(Lang::from_system(&["dea", "de"]), Lang::German);
        assert_eq!(Lang::from_system(&["dea"]), Lang::English);
    }

    #[test]
    fn note_naming_follows_the_language() {
        assert_eq!(Lang::German.note_naming(), NoteNaming::German);
        assert_eq!(Lang::English.note_naming(), NoteNaming::English);
    }
}
