//! Geräte-Chip und seine Menüs (Ausgabe, SoundFont, Latenz).

use super::*;
use crate::ChipState;
use crate::i18n::Texts;
use crate::lang::Lang;

/// Chip-Text: Hauptteil (Gerät bzw. Klangquelle) und Zusatz nach „–“, der bei Platzmangel
/// zuerst wegfällt (Spezifikation Abschnitt 1).
pub fn chip_text(t: &Texts, state: &ChipState) -> (String, Option<&'static str>) {
    let t = &t.menus;
    match state {
        ChipState::NoInput => (t.chip_no_input.into(), Some(t.chip_connect)),
        ChipState::PressKey(name) => (name.clone(), Some(t.chip_press_key)),
        ChipState::Connected(name) => (name.clone(), None),
        ChipState::Loading(name) => (name.clone(), Some(t.chip_loading)),
        ChipState::Lost { port, .. } => ((t.chip_lost)(port), None),
    }
}

/// Tooltip des Chips (fett: was, normal: was tun).
pub fn chip_hint(t: &Texts, state: &ChipState) -> Hint {
    let m = &t.menus;
    match state {
        ChipState::NoInput => Hint::new(
            t.toolbar.wait_needs_keyboard,
            t.toolbar.wait_connect_keyboard,
        ),
        ChipState::PressKey(name) => {
            Hint::new(m.hint_press_key_title, (m.hint_press_key_body)(name))
        }
        ChipState::Connected(name) => {
            Hint::new((m.hint_connected_title)(name), m.hint_connected_body)
        }
        ChipState::Loading(_) => Hint::new(m.hint_loading_title, m.hint_loading_body),
        ChipState::Lost { font, .. } => Hint::new(m.hint_lost_title, (m.hint_lost_body)(font)),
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
    let (main, suffix) = chip_text(s.texts(), &state);
    let full = match suffix {
        Some(rest) => format!("{main} – {rest}"),
        None => main.clone(),
    };
    let mut chip = row()
        .key("device")
        .role("button")
        .label((s.texts().menus.device_label)(&full))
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
    hinted(chip, s, "device", chip_hint(s.texts(), &state))
}

/// Menü am Gerät, zwei Abschnitte. **Eingabe (Keyboard):** eine Zeile pro Eingang
/// (`device:N`, das verbundene mit Haken), `play-own`. **Klangquelle:** SoundFonts (`font:N`)
/// und MIDI-Ausgänge (`out:N`), die spielende mit Haken; mit gewähltem Ausgang das Untermenü
/// „Latenz-Ausgleich“ (`latency:MS`, `latency-minus`, `latency-plus`); mit spielender, gemessener
/// SoundFont das Untermenü „Lautstärke“ (`level:DB`, `level-minus`, `level-plus`); `font-add`,
/// `font-folder`, `font-song` („Nur für diesen Song“).
/// Menü „Aa“: Beschriftungen, beide global gespeichert.
/// Menü-Knopf ohne natives Menü (Windows, [`State::native_menu`]): dieselben Funktionen und
/// Ids wie Ablage und Hilfe in `crate::menu` (Öffnen, Zuletzt geöffnet, Liste leeren, Erste
/// Schritte, Tastenkürzel). Fehlende Dateien stehen deaktiviert in der Liste.
pub fn app_menu(s: &State) -> PopupMenu {
    let t = &s.texts().menus;
    let mut menu = PopupMenu::new()
        .item(PopupItem::new(
            "file-open",
            if s.keys_known() {
                (t.open_keys)(s.texts().platform.open_keys)
            } else {
                t.open.to_string()
            },
        ))
        .separator()
        .item(PopupItem::new("recent-header", t.recent).enabled(false));
    if s.recent.is_empty() {
        menu = menu.item(PopupItem::new("recent-none", t.no_entries).enabled(false));
    }
    for (i, r) in s.recent.iter().enumerate() {
        let title = if r.missing {
            (t.missing)(&r.title)
        } else {
            r.title.clone()
        };
        menu = menu.item(PopupItem::new(format!("recent-{i}"), title).enabled(!r.missing));
    }
    let menu = menu
        .item(PopupItem::new("recent-clear", t.clear_list).enabled(!s.recent.is_empty()))
        .separator()
        .item(PopupItem::new("help-welcome", t.welcome));
    // Touch ohne Tastatur: keine Kürzel-Übersicht.
    if s.keys_known() {
        menu.item(PopupItem::new("help-shortcuts", t.shortcuts))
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
    let t = &s.texts().menus;
    let lang = s.ui_lang_choice;
    let naming = s.note_naming_choice;
    PopupMenu::new()
        .item(PopupItem::new("note-names", t.note_names).checked(s.show_note_names))
        .item(PopupItem::new("chord-marks", t.chord_marks).checked(s.show_chord_marks))
        // Ohne Wirkung im Song bleibt der Schalter wählbar und sagt warum (native Menüs haben
        // keine Tooltips, [[ux-pass-2]] Leitregel 1).
        .item(
            PopupItem::new(
                "dynamics",
                if s.dynamics_flat {
                    t.dynamics_flat
                } else {
                    t.dynamics
                },
            )
            .checked(s.show_dynamics),
        )
        .item(
            PopupItem::new("pedal", if s.has_pedal { t.pedal } else { t.pedal_none })
                .checked(s.show_pedal),
        )
        .separator()
        .item(PopupItem::new("lang-header", t.language).enabled(false))
        .item(PopupItem::new("lang-system", t.language_system).checked(lang.is_none()))
        // Die Sprachen heißen immer in ihrer eigenen Sprache.
        .item(PopupItem::new("lang-german", "Deutsch").checked(lang == Some(Lang::German)))
        .item(PopupItem::new("lang-english", "English").checked(lang == Some(Lang::English)))
        .separator()
        .item(PopupItem::new("naming-header", t.naming).enabled(false))
        .item(PopupItem::new("naming-auto", t.naming_auto).checked(naming.is_none()))
        .item(
            PopupItem::new("naming-german", t.naming_german)
                .checked(naming == Some(NoteNaming::German)),
        )
        .item(
            PopupItem::new("naming-english", t.naming_english)
                .checked(naming == Some(NoteNaming::English)),
        )
}

/// Wahl im Menü „Aa“ (Ids siehe [`view_menu`]).
pub fn pick_view_menu(s: &mut State, id: &str) {
    match id {
        "note-names" => s.show_note_names = !s.show_note_names,
        "chord-marks" => s.show_chord_marks = !s.show_chord_marks,
        "dynamics" => s.set_show_dynamics(!s.show_dynamics),
        "pedal" => s.set_show_pedal(!s.show_pedal),
        "lang-system" => s.set_ui_lang(None),
        "lang-german" => s.set_ui_lang(Some(Lang::German)),
        "lang-english" => s.set_ui_lang(Some(Lang::English)),
        "naming-auto" => s.set_note_naming(None),
        "naming-german" => s.set_note_naming(Some(NoteNaming::German)),
        "naming-english" => s.set_note_naming(Some(NoteNaming::English)),
        _ => {}
    }
}

pub fn device_menu(s: &State) -> PopupMenu {
    let connected = s.input.device();
    let t = &s.texts().menus;
    let mut menu =
        PopupMenu::new().item(PopupItem::new("input-header", t.input_header).enabled(false));
    if s.input.status.names.is_empty() {
        menu = menu.item(PopupItem::new("none", t.no_input).enabled(false));
    }
    for (i, name) in s.input.status.names.iter().enumerate() {
        menu = menu.item(
            PopupItem::new(format!("device:{i}"), name.as_str())
                .checked(connected == Some(name.as_str())),
        );
    }
    let menu = menu
        .separator()
        .item(PopupItem::new("play-own", t.play_own).checked(s.input.play_own));
    font_menu(s, menu.separator())
}

pub(super) fn font_menu(s: &State, mut menu: PopupMenu) -> PopupMenu {
    let fonts = &s.fonts;
    let t = &s.texts().menus;
    menu = menu
        .item(PopupItem::new("font-header", t.sound_header).enabled(false))
        // „i“ zur Klangquelle (ein natives Menü kann keine Info-Box zeigen: Unterzeile).
        .item(
            PopupItem::new(
                "font-info",
                if s.touch {
                    t.font_info_touch
                } else {
                    t.font_info
                },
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
        menu = menu.item(PopupItem::new("font-none", t.no_font).enabled(false));
    }
    for (i, f) in fonts.files.iter().enumerate() {
        let title = if loading(&f.name) {
            (t.font_loading)(f.title())
        } else {
            f.title().to_owned()
        };
        menu = menu.item(
            PopupItem::new(format!("font:{i}"), title).checked(chosen == Some(f.name.as_str())),
        );
    }
    for (i, name) in s.input.status.outputs.iter().enumerate() {
        let suffix = if loading(name) { t.output_opening } else { "" };
        menu = menu.item(
            PopupItem::new(format!("out:{i}"), (t.output)(name, suffix))
                .checked(output == Some(name.as_str())),
        );
    }
    // Gewählt, aber gerade nicht in der Liste (z. B. noch nicht gemeldet): trotzdem zeigen.
    if let Some(port) = output
        && !s.input.status.outputs.iter().any(|o| o == port)
    {
        menu = menu.item(
            PopupItem::new("out-chosen", (t.output_missing)(port))
                .checked(true)
                .enabled(false),
        );
    }
    if let Some(port) = output {
        menu = menu.submenu(
            (t.latency)(fonts.latency(port)),
            latency_menu(s.texts(), fonts.latency(port)),
        );
    }
    if let Some(level) = s.font_level() {
        menu = menu.submenu((t.level)(level.trim_db), level_menu(s.texts(), level));
    }
    menu = menu.item(PopupItem::new("font-add", t.font_add));
    // Touch (iPad): Den Ordner zeigt die Dateien-App, ein „Zeigen“ gibt es nicht.
    if !s.touch {
        menu = menu.item(
            PopupItem::new(
                "font-folder",
                if fonts.dir.is_some() {
                    (t.font_folder)(s.texts().platform.file_manager)
                } else {
                    (t.font_folder_none)(s.texts().platform.file_manager)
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

/// „Nur für diesen Song“, ausgegraut mit Grund (native Menüeinträge haben keinen Tooltip).
fn font_song_title(s: &State) -> &'static str {
    let t = &s.texts().menus;
    if s.start_screen {
        t.font_song_no_song
    } else if s.fonts.files.is_empty() && s.fonts.wanted_output().is_none() {
        t.font_song_no_source
    } else {
        t.font_song
    }
}

/// Untermenü „Latenz-Ausgleich“: Erklärung, ±1 ms und feste Stufen, die eingestellte mit
/// Haken. Ein natives Menü kann keinen Schieberegler enthalten (siehe ADR 0013).
pub(super) fn latency_menu(t: &Texts, current: f64) -> PopupMenu {
    let t = &t.menus;
    let mut menu = PopupMenu::new()
        .item(PopupItem::new("latency-info", t.latency_info).enabled(false))
        .separator()
        .item(
            PopupItem::new(
                "latency-minus",
                if current > 0.0 {
                    t.latency_less
                } else {
                    t.latency_less_zero
                },
            )
            .enabled(current > 0.0),
        )
        .item(PopupItem::new("latency-plus", t.latency_more))
        .separator();
    let on_step = crate::LATENCY_STEPS_MS
        .iter()
        .any(|&ms| f64::from(ms) == current);
    if !on_step {
        menu = menu.item(
            PopupItem::new("latency-current", (t.ms)(current))
                .checked(true)
                .enabled(false),
        );
    }
    for ms in crate::LATENCY_STEPS_MS {
        menu = menu.item(
            PopupItem::new(format!("latency:{ms}"), (t.ms)(f64::from(ms)))
                .checked(f64::from(ms) == current),
        );
    }
    menu
}

/// Stufen im Untermenü „Lautstärke“ (dB um den Messwert), dazu ±1 dB bis ±12 dB.
const LEVEL_STEPS_DB: [i32; 9] = [-6, -4, -3, -2, 0, 2, 3, 4, 6];

/// Untermenü „Lautstärke“ der spielenden SoundFont: gemessener Ausgleich, ±1 dB und feste
/// Stufen, die eingestellte mit Haken. Wie beim Latenz-Ausgleich kein Schieberegler (natives
/// Menü, [[0028-limiter-und-lautstaerke-ausgleich]]).
pub fn level_menu(t: &Texts, level: &crate::library::FontLevel) -> PopupMenu {
    let t = &t.menus;
    let trim = level.trim_db;
    let measured = (level.gain_db(crate::adapters::font_level::REFERENCE_LUFS) - trim) * 10.0;
    let max = crate::library::TRIM_MAX_DB;
    let mut menu = PopupMenu::new()
        .item(PopupItem::new("level-info", (t.level_info)(measured.round() / 10.0)).enabled(false))
        .separator()
        .item(
            PopupItem::new(
                "level-minus",
                if trim > -max {
                    t.level_quieter
                } else {
                    t.level_quieter_min
                },
            )
            .enabled(trim > -max),
        )
        .item(
            PopupItem::new(
                "level-plus",
                if trim < max {
                    t.level_louder
                } else {
                    t.level_louder_max
                },
            )
            .enabled(trim < max),
        )
        .separator();
    if !LEVEL_STEPS_DB.iter().any(|&db| f64::from(db) == trim) {
        menu = menu.item(
            PopupItem::new("level-current", (t.level_step)(trim))
                .checked(true)
                .enabled(false),
        );
    }
    for db in LEVEL_STEPS_DB {
        menu = menu.item(
            PopupItem::new(format!("level:{db}"), (t.level_step)(f64::from(db)))
                .checked(f64::from(db) == trim),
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
        "level-minus" | "level-plus" => {
            let step = if id == "level-plus" { 1.0 } else { -1.0 };
            let current = s.font_level().map_or(0.0, |l| l.trim_db);
            return s.set_font_trim(current + step);
        }
        _ => {}
    }
    if let Some(db) = id
        .strip_prefix("level:")
        .and_then(|v| v.parse::<f64>().ok())
    {
        return s.set_font_trim(db);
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
