//! Natives Menü: Ablage → „Öffnen…“ und „Zuletzt geöffnet“ (dieselben Einträge wie der
//! Startbildschirm, dazu „Liste leeren“). Rune benennt Menüs und Standardeinträge englisch;
//! [`set_german_labels`] übersetzt sie. Der Menüname bleibt intern `"File"`, damit macOS es an
//! die richtige Stelle (vor „Bearbeiten“) setzt. Siehe [[0011-bibliothek-pro-song]].

use rune::{Label, MenuItem};

use crate::{RecentItem, State, ui};

/// Interner Name des Menüs „Ablage“ (übersetzt in [`set_german_labels`]).
pub const FILE_MENU: &str = "File";
pub const RECENT_MENU: &str = "Zuletzt geöffnet";

/// Einträge des Menüs „Ablage“. Fehlende Dateien stehen deaktiviert in der Liste.
pub fn items(recent: &[RecentItem]) -> Vec<MenuItem<State>> {
    let mut entries: Vec<MenuItem<State>> = recent
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let path = r.path.clone();
            let title = if r.missing {
                format!("{} (nicht gefunden)", r.title)
            } else {
                r.title.clone()
            };
            MenuItem::with_action(title, move |s: &mut State, _| s.open_song(&path))
                .id(format!("recent-{i}"))
                .enabled(!r.missing)
        })
        .collect();
    if entries.is_empty() {
        entries.push(
            MenuItem::new("Keine Einträge", |_: &mut State, _| {})
                .id("recent-none")
                .enabled(false),
        );
    }
    entries.push(MenuItem::separator());
    entries.push(
        MenuItem::new("Liste leeren", |s: &mut State, _| s.clear_recent())
            .id("recent-clear")
            .enabled(!recent.is_empty()),
    );
    let mut open = MenuItem::new("Öffnen…", ui::open_dialog)
        .id("file-open")
        .menu(FILE_MENU);
    if let Ok(cmd_o) = "cmd+o".parse() {
        open = open.key_equivalent(cmd_o);
    }
    vec![
        open,
        MenuItem::submenu(RECENT_MENU, entries)
            .id("file-recent")
            .menu(FILE_MENU),
    ]
}

/// Deutsche Namen für Runes Menüs und Standardeinträge (wie macOS sie auf Deutsch nennt).
pub fn set_german_labels() {
    rune::set_labels(|label| {
        let name = match label {
            Label::Menu(FILE_MENU) => "Ablage",
            Label::Menu("Edit") => "Bearbeiten",
            Label::Menu("Window") => "Fenster",
            Label::Menu("Help") => "Hilfe",
            Label::Cut => "Ausschneiden",
            Label::Copy => "Kopieren",
            Label::Paste => "Einsetzen",
            Label::SelectAll => "Alles auswählen",
            Label::Undo => "Widerrufen",
            Label::Redo => "Wiederholen",
            Label::Minimize => "Im Dock ablegen",
            Label::Zoom => "Zoomen",
            Label::Close => "Schließen",
            Label::BringAllToFront => "Alle nach vorne bringen",
            Label::StartDictation => "Diktat starten …",
            Label::EmojiAndSymbols => "Emoji & Symbole",
            Label::Services => "Dienste",
            Label::HideOthers => "Andere ausblenden",
            Label::ShowAll => "Alle einblenden",
            Label::About(app) => return Some(format!("Über {app}")),
            Label::Hide(app) => return Some(format!("{app} ausblenden")),
            Label::Quit(app) => return Some(format!("{app} beenden")),
            _ => return None,
        };
        Some(name.to_string())
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::SongKey;
    use std::path::PathBuf;

    fn item(title: &str, missing: bool) -> RecentItem {
        RecentItem {
            key: SongKey(title.into()),
            title: title.into(),
            path: PathBuf::from(format!("/x/{title}.mid")),
            detail: String::new(),
            missing,
        }
    }

    #[test]
    fn the_file_menu_lists_the_recent_songs() {
        let menu = items(&[item("A", false), item("B", true)]);
        assert_eq!(menu.len(), 2);
        assert_eq!(menu[0].title(), "Öffnen…");
        assert!(menu[0].key_equivalent_shortcut().is_some());
        let recent = &menu[1];
        assert!(recent.is_submenu());
        assert_eq!(recent.title(), RECENT_MENU);
        let children = recent.children().unwrap();
        let titles: Vec<&str> = children.iter().map(MenuItem::title).collect();
        assert_eq!(titles, ["A", "B (nicht gefunden)", "", "Liste leeren"]);
        assert!(children[0].is_enabled());
        assert!(!children[1].is_enabled());
        assert!(children[2].is_separator());
        assert!(children[3].is_enabled());
    }

    #[test]
    fn an_empty_list_has_a_disabled_placeholder() {
        let menu = items(&[]);
        let children = menu[1].children().unwrap();
        assert_eq!(children[0].title(), "Keine Einträge");
        assert!(!children[0].is_enabled());
        assert!(!children[2].is_enabled(), "Liste leeren");
    }
}
