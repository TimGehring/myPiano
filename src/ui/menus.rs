//! Geräte-Chip und seine Menüs (Ausgabe, SoundFont, Latenz).

use super::*;
use crate::ChipState;

/// Chip-Text: Hauptteil (Gerät bzw. Klangquelle) und Zusatz nach „–“, der bei Platzmangel
/// zuerst wegfällt (Spezifikation Abschnitt 1).
pub fn chip_text(state: &ChipState) -> (String, Option<&'static str>) {
    match state {
        ChipState::NoInput => ("Kein MIDI-Keyboard".into(), Some("anschließen")),
        ChipState::PressKey(name) => (name.clone(), Some("Taste drücken")),
        ChipState::Connected(name) => (name.clone(), None),
        ChipState::Loading(name) => (name.clone(), Some("lädt…")),
        ChipState::Lost { port, .. } => (format!("{port} getrennt"), None),
    }
}

/// Tooltip des Chips (fett: was, normal: was tun).
pub fn chip_hint(state: &ChipState) -> Hint {
    match state {
        ChipState::NoInput => Hint::new(
            "Warte-Modus braucht ein MIDI-Keyboard",
            "Schließ ein Keyboard per USB an und drück eine Taste. Dann wartet myPiano bei \
             jeder Note auf dich.",
        ),
        ChipState::PressKey(name) => Hint::new(
            "Noch nicht verbunden",
            format!(
                "Drück eine Taste am „{name}“, damit myPiano es als Keyboard nutzt. Geräte, \
                 die keine Noten senden (z. B. Soundmodule), werden so nicht verwechselt."
            ),
        ),
        ChipState::Connected(name) => Hint::new(
            format!("MIDI-Keyboard: {name}"),
            "Klick für Eingang und Klangquelle.",
        ),
        ChipState::Loading(_) => Hint::new(
            "Neue Klänge werden geladen",
            "Bis dahin spielt die bisherige Klangquelle weiter. Die Wiedergabe läuft ohne \
             Unterbrechung.",
        ),
        ChipState::Lost { font, .. } => Hint::new(
            "MIDI-Ausgang nicht mehr erreichbar",
            format!(
                "myPiano spielt jetzt mit „{font}“. Steck das Gerät wieder ein und wähl es \
                 unter Klangquelle."
            ),
        ),
    }
}

pub(super) fn chip_look(state: &ChipState) -> st::ChipLook {
    match state {
        ChipState::NoInput => st::CHIP_NONE,
        ChipState::PressKey(_) => st::CHIP_PRESS_KEY,
        ChipState::Connected(_) => st::CHIP_CONNECTED,
        ChipState::Loading(_) => st::CHIP_LOADING,
        ChipState::Lost { .. } => st::CHIP_LOST,
    }
}

/// Keyboard-Chip: Punkt in der Farbe des Zustands und Text (schmal: Keyboard-Icon in der
/// Farbe des Zustands, der Text steht im Tooltip). Ein Klick öffnet das Menü mit Eingängen und Klangquelle.
pub(super) fn device_chip(s: &State, m: &Metrics) -> El {
    let state = s.chip_state();
    let look = chip_look(&state);
    let (main, suffix) = chip_text(&state);
    let full = match suffix {
        Some(rest) => format!("{main} – {rest}"),
        None => main.clone(),
    };
    let mut chip = row()
        .key("device")
        .role("button")
        .label(format!("MIDI-Keyboard und Klangquelle: {full}"))
        .focusable(true)
        .h(st::SMALL_BTN)
        .gap(6.0)
        .px(if m.toolbar_narrow { 8.0 } else { 10.0 })
        .items_center()
        .radius(st::RADIUS_CONTROL)
        .fill(rgb(look.bg))
        .border(1.0, rgb(look.border))
        .hover(rgba(st::WHITE, st::HOVER_ALPHA))
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.refresh_fonts();
            tx.popup_menu(device_menu(s), "device", |s: &mut State, picked, tx| {
                if let Some(id) = picked {
                    pick_device_menu(s, id, tx);
                }
            });
        });
    if m.toolbar_narrow {
        // Schmal: nur das Keyboard-Icon in der Farbe des Zustands (Fläche und Rand wie breit),
        // der Text steht im Tooltip.
        chip = chip.child(
            icon(&icons::KEYBOARD, st::ICON)
                .key("device-icon")
                .color(rgb(look.dot)),
        );
    } else {
        chip = chip.child(
            el().key("device-dot")
                .size(st::CHIP_DOT, st::CHIP_DOT)
                .radius(st::CHIP_DOT / 2.0)
                .fill(rgb(look.dot)),
        );
        // Breit: Der Name kürzt sich, bevor die Leiste umbricht; der Zusatz nach „–“ fällt
        // zuerst weg.
        let mut label = row().min_w(0.0).shrink().items_center().child(
            text(main.as_str())
                .key("device-name")
                .font(st::SMALL)
                .color(rgb(look.text))
                .truncate()
                .max_w(st::DEVICE_MAX_W),
        );
        if let Some(rest) = suffix {
            label = label.child(
                // Schrumpft viel stärker als der Name: Bei Platzmangel wird zuerst der Zusatz
                // gekürzt (bis ganz weg), dann erst der Name. Ohne Lücke zum Namen, der
                // Abstand ist das geschützte Leerzeichen.
                text(format!("\u{a0}– {rest}"))
                    .key("device-suffix")
                    .font(st::SMALL)
                    .color(rgb(look.text))
                    .truncate()
                    .shrink_by(1000.0),
            );
        }
        chip = chip.min_w(0.0).shrink().child(label);
    }
    hinted(chip, s, "device", chip_hint(&state))
}

/// Menü am Gerät, zwei Abschnitte. **Eingabe (Keyboard):** eine Zeile pro Eingang
/// (`device:N`, das verbundene mit Haken), `play-own`. **Klangquelle:** SoundFonts (`font:N`)
/// und MIDI-Ausgänge (`out:N`), die spielende mit Haken; mit gewähltem Ausgang das Untermenü
/// „Latenz-Ausgleich“ (`latency:MS`, `latency-minus`, `latency-plus`); `font-add`,
/// `font-folder`, `font-song` („Nur für diesen Song“).
/// Menü „Aa“: Beschriftungen, beide global gespeichert.
/// Menü-Knopf ohne natives Menü (Windows, [`State::native_menu`]): dieselben Funktionen und
/// Ids wie Ablage und Hilfe in `crate::menu` (Öffnen, Zuletzt geöffnet, Liste leeren, Erste
/// Schritte, Tastenkürzel). Fehlende Dateien stehen deaktiviert in der Liste.
pub fn app_menu(s: &State) -> PopupMenu {
    let mut menu = PopupMenu::new()
        .item(PopupItem::new(
            "file-open",
            if s.keys_known() {
                format!("Öffnen… ({})", platform::OPEN_KEYS)
            } else {
                "Öffnen…".to_string()
            },
        ))
        .separator()
        .item(PopupItem::new("recent-header", crate::menu::RECENT_MENU).enabled(false));
    if s.recent.is_empty() {
        menu = menu.item(PopupItem::new("recent-none", "Keine Einträge").enabled(false));
    }
    for (i, r) in s.recent.iter().enumerate() {
        let title = if r.missing {
            format!("{} (nicht gefunden)", r.title)
        } else {
            r.title.clone()
        };
        menu = menu.item(PopupItem::new(format!("recent-{i}"), title).enabled(!r.missing));
    }
    let menu = menu
        .item(PopupItem::new("recent-clear", "Liste leeren").enabled(!s.recent.is_empty()))
        .separator()
        .item(PopupItem::new("help-welcome", "Erste Schritte"));
    // Touch ohne Tastatur: keine Kürzel-Übersicht.
    if s.keys_known() {
        menu.item(PopupItem::new("help-shortcuts", "Tastenkürzel… (?)"))
    } else {
        menu
    }
}

/// Wahl im Menü-Knopf (Ids siehe [`app_menu`]).
pub fn pick_app_menu(s: &mut State, id: &str, tx: &mut Tx) {
    match id {
        "file-open" => open_dialog(s, tx),
        "recent-clear" => s.clear_recent(),
        "help-welcome" => s.show_welcome(),
        "help-shortcuts" => s.toggle_shortcuts(),
        _ => {
            let recent = id
                .strip_prefix("recent-")
                .and_then(|i| i.parse::<usize>().ok());
            if let Some(path) = recent.and_then(|i| s.recent.get(i)).map(|r| r.path.clone()) {
                s.open_song(&path);
            }
        }
    }
}

pub fn view_menu(s: &State) -> PopupMenu {
    let naming = s.note_naming();
    PopupMenu::new()
        .item(PopupItem::new("note-names", "Notennamen").checked(s.show_note_names))
        .item(PopupItem::new("chord-marks", "Akkorde in der Roll").checked(s.show_chord_marks))
        .separator()
        .item(PopupItem::new("naming-header", "Tonnamen").enabled(false))
        .item(
            PopupItem::new("naming-german", "Deutsch (H, B)").checked(naming == NoteNaming::German),
        )
        .item(
            PopupItem::new("naming-english", "Englisch (B, Bb)")
                .checked(naming == NoteNaming::English),
        )
}

/// Wahl im Menü „Aa“ (Ids siehe [`view_menu`]).
pub fn pick_view_menu(s: &mut State, id: &str) {
    match id {
        "note-names" => s.show_note_names = !s.show_note_names,
        "chord-marks" => s.show_chord_marks = !s.show_chord_marks,
        "naming-german" => s.set_note_naming(Some(NoteNaming::German)),
        "naming-english" => s.set_note_naming(Some(NoteNaming::English)),
        _ => {}
    }
}

pub fn device_menu(s: &State) -> PopupMenu {
    let connected = s.input.device();
    let mut menu =
        PopupMenu::new().item(PopupItem::new("input-header", "Eingabe (Keyboard)").enabled(false));
    if s.input.status.names.is_empty() {
        menu = menu.item(PopupItem::new("none", "Kein MIDI-Eingang gefunden").enabled(false));
    }
    for (i, name) in s.input.status.names.iter().enumerate() {
        menu = menu.item(
            PopupItem::new(format!("device:{i}"), name.as_str())
                .checked(connected == Some(name.as_str())),
        );
    }
    let menu = menu.separator().item(
        PopupItem::new("play-own", "Meine Töne über die App spielen").checked(s.input.play_own),
    );
    font_menu(s, menu.separator())
}

pub(super) fn font_menu(s: &State, mut menu: PopupMenu) -> PopupMenu {
    let fonts = &s.fonts;
    menu = menu
        .item(PopupItem::new("font-header", "Klangquelle").enabled(false))
        // „i“ zur Klangquelle (ein natives Menü kann keine Info-Box zeigen: Unterzeile).
        .item(
            PopupItem::new(
                "font-info",
                if s.touch { FONT_INFO_TOUCH } else { FONT_INFO },
            )
            .enabled(false),
        );
    let loading = |name: &str| fonts.loading.as_deref() == Some(name);
    if let Some(cli) = &fonts.cli {
        let name = cli.file_name().map_or_else(
            || cli.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        menu = menu.item(
            PopupItem::new(
                "font-cli",
                format!("{} (--soundfont)", soundfonts::title_of(&name)),
            )
            .checked(true)
            .enabled(false),
        );
    }
    let output = fonts.wanted_output();
    let chosen = (fonts.cli.is_none() && output.is_none())
        .then(|| fonts.wanted_file().map(|f| f.name.as_str()))
        .flatten();
    if fonts.files.is_empty() {
        menu = menu.item(
            PopupItem::new(
                "font-none",
                "Keine SoundFont im Ordner – „SoundFont hinzufügen…“ wählen",
            )
            .enabled(false),
        );
    }
    for (i, f) in fonts.files.iter().enumerate() {
        let title = if loading(&f.name) {
            format!("{} (lädt…)", f.title())
        } else {
            f.title().to_owned()
        };
        menu = menu.item(
            PopupItem::new(format!("font:{i}"), title).checked(chosen == Some(f.name.as_str())),
        );
    }
    for (i, name) in s.input.status.outputs.iter().enumerate() {
        let suffix = if loading(name) { " (öffnet…)" } else { "" };
        menu = menu.item(
            PopupItem::new(format!("out:{i}"), format!("{name} (MIDI-Ausgang){suffix}"))
                .checked(output == Some(name.as_str())),
        );
    }
    // Gewählt, aber gerade nicht in der Liste (z. B. noch nicht gemeldet): trotzdem zeigen.
    if let Some(port) = output
        && !s.input.status.outputs.iter().any(|o| o == port)
    {
        menu = menu.item(
            PopupItem::new(
                "out-chosen",
                format!("{port} (MIDI-Ausgang, nicht angeschlossen)"),
            )
            .checked(true)
            .enabled(false),
        );
    }
    if let Some(port) = output {
        menu = menu.submenu(
            format!("Latenz-Ausgleich: {} ms", fonts.latency(port)),
            latency_menu(fonts.latency(port)),
        );
    }
    menu = menu.item(PopupItem::new("font-add", "SoundFont hinzufügen…"));
    // Touch (iPad): Den Ordner zeigt die Dateien-App, ein „Zeigen“ gibt es nicht.
    if !s.touch {
        menu = menu.item(
            PopupItem::new(
                "font-folder",
                if fonts.dir.is_some() {
                    format!("Ordner im {} zeigen", platform::FILE_MANAGER)
                } else {
                    format!("Ordner im {} zeigen (kein Ordner)", platform::FILE_MANAGER)
                },
            )
            .enabled(fonts.dir.is_some()),
        );
    }
    menu.item(
        PopupItem::new("font-song", font_song_title(s))
            .checked(fonts.own())
            .enabled(!s.start_screen && (!fonts.files.is_empty() || output.is_some())),
    )
}

/// Unterzeile unter „Klangquelle“ (Spezifikation Abschnitt 2, „i“ zur Klangquelle).
pub const FONT_INFO: &str = "SoundFonts liegen auf dem Mac, MIDI-Ausgänge schicken die Noten \
                             an ein Gerät wie das MB PRO.DX.";

/// [`FONT_INFO`] auf dem iPad.
pub const FONT_INFO_TOUCH: &str = "SoundFonts kommen über „SoundFont hinzufügen…“ oder aus der \
                                   Dateien-App per „Teilen › myPiano“, MIDI-Ausgänge schicken \
                                   die Noten an ein Gerät wie das MB PRO.DX.";

/// Erklärung zum Latenz-Ausgleich (Untermenü und Sync-Test).
pub const LATENCY_INFO: &str = "Externe Geräte klingen etwas später. Stell den Wert so ein, \
                                dass Klang und Aufleuchten der Taste zusammenfallen (typisch \
                                10–20 ms).";

/// „Nur für diesen Song“, ausgegraut mit Grund (native Menüeinträge haben keinen Tooltip).
fn font_song_title(s: &State) -> &'static str {
    if s.start_screen {
        "Nur für diesen Song (erst einen Song öffnen)"
    } else if s.fonts.files.is_empty() && s.fonts.wanted_output().is_none() {
        "Nur für diesen Song (keine Klangquelle)"
    } else {
        "Nur für diesen Song"
    }
}

/// Untermenü „Latenz-Ausgleich“: Erklärung, ±1 ms und feste Stufen, die eingestellte mit
/// Haken. Ein natives Menü kann keinen Schieberegler enthalten (siehe ADR 0013).
pub(super) fn latency_menu(current: f64) -> PopupMenu {
    let mut menu = PopupMenu::new()
        .item(PopupItem::new("latency-info", LATENCY_INFO).enabled(false))
        .separator()
        .item(
            PopupItem::new(
                "latency-minus",
                if current > 0.0 {
                    "1 ms weniger"
                } else {
                    "1 ms weniger (schon 0 ms)"
                },
            )
            .enabled(current > 0.0),
        )
        .item(PopupItem::new("latency-plus", "1 ms mehr"))
        .separator();
    let on_step = crate::LATENCY_STEPS_MS
        .iter()
        .any(|&ms| f64::from(ms) == current);
    if !on_step {
        menu = menu.item(
            PopupItem::new("latency-current", format!("{current} ms"))
                .checked(true)
                .enabled(false),
        );
    }
    for ms in crate::LATENCY_STEPS_MS {
        menu = menu.item(
            PopupItem::new(format!("latency:{ms}"), format!("{ms} ms"))
                .checked(f64::from(ms) == current),
        );
    }
    menu
}

/// Wahl im Menü am Gerät (Ids siehe [`device_menu`]). `font-add` öffnet den Dialog, daher `tx`.
pub fn pick_device_menu(s: &mut State, id: &str, tx: &mut Tx) {
    match id {
        "font-add" => return add_soundfont_dialog(s, tx),
        "font-folder" => return s.reveal_fonts(),
        "font-song" => return s.toggle_font_for_song(),
        "latency-minus" | "latency-plus" => {
            let step = if id == "latency-plus" { 1.0 } else { -1.0 };
            let current = s.fonts.wanted_output().map_or(0.0, |p| s.fonts.latency(p));
            return s.set_latency(current + step);
        }
        _ => {}
    }
    if let Some(ms) = id
        .strip_prefix("latency:")
        .and_then(|v| v.parse::<f64>().ok())
    {
        return s.set_latency(ms);
    }
    if let Some(port) = id
        .strip_prefix("out:")
        .and_then(|i| i.parse::<usize>().ok())
        .and_then(|i| s.input.status.outputs.get(i).cloned())
    {
        return s.choose_output(&port);
    }
    if let Some(name) = id
        .strip_prefix("font:")
        .and_then(|i| i.parse::<usize>().ok())
        .and_then(|i| s.fonts.files.get(i))
        .map(|f| f.name.clone())
    {
        s.choose_font(&name);
    } else if id == "play-own" {
        let on = !s.input.play_own;
        s.set_play_own(on);
    } else if let Some(name) = id
        .strip_prefix("device:")
        .and_then(|i| i.parse::<usize>().ok())
        .and_then(|i| s.input.status.names.get(i).cloned())
    {
        s.choose_device(&name);
    }
}
