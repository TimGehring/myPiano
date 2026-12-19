//! Geräte-Chip und seine Menüs (Ausgabe, SoundFont, Latenz).

use super::*;

pub(super) fn device_chip(s: &State, m: &Metrics) -> El {
    let name = s.input.device();
    let label = name.unwrap_or("Kein MIDI-Keyboard");
    let color = if name.is_some() {
        st::TEXT_2
    } else {
        st::MUTED_ICON
    };
    let mut chip = row()
        .key("device")
        .role("button")
        .label(format!("MIDI-Keyboard und Klangquelle: {label}"))
        .help(format!("MIDI-Keyboard: {label} · Klangquelle wählen"))
        .focusable(true)
        .h(st::SMALL_BTN)
        .gap(6.0)
        .px(8.0)
        .items_center()
        .radius(st::RADIUS_CONTROL)
        .hover(rgba(st::WHITE, st::HOVER_ALPHA))
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.refresh_fonts();
            tx.popup_menu(device_menu(s), "device", |s: &mut State, picked, tx| {
                if let Some(id) = picked {
                    pick_device_menu(s, id, tx);
                }
            });
        })
        .child(icon(&icons::KEYBOARD, st::ICON).color(rgb(color)));
    if !m.narrow {
        // Breit: Der Name kürzt sich, bevor die Leiste umbricht.
        chip = chip.min_w(0.0).shrink().child(
            text(label)
                .key("device-name")
                .font(st::SMALL)
                .color(rgb(color))
                .truncate()
                .max_w(st::DEVICE_MAX_W),
        );
    }
    chip
}

/// Menü am Gerät, zwei Abschnitte. **Eingabe (Keyboard):** eine Zeile pro Eingang
/// (`device:N`, das verbundene mit Haken), `play-own`. **Klangquelle:** SoundFonts (`font:N`)
/// und MIDI-Ausgänge (`out:N`), die spielende mit Haken; mit gewähltem Ausgang das Untermenü
/// „Latenz-Ausgleich“ (`latency:MS`, `latency-minus`, `latency-plus`); `font-add`,
/// `font-folder`, `font-song` („Nur für diesen Song“).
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
    menu = menu.item(PopupItem::new("font-header", "Klangquelle").enabled(false));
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
        menu = menu.item(PopupItem::new("font-none", "Keine SoundFont im Ordner").enabled(false));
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
            PopupItem::new("out-chosen", format!("{port} (MIDI-Ausgang)"))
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
    menu.item(PopupItem::new("font-add", "SoundFont hinzufügen…"))
        .item(PopupItem::new("font-folder", "Ordner im Finder zeigen").enabled(fonts.dir.is_some()))
        .item(
            PopupItem::new("font-song", "Nur für diesen Song")
                .checked(fonts.own())
                .enabled(!s.start_screen && (!fonts.files.is_empty() || output.is_some())),
        )
}

/// Untermenü „Latenz-Ausgleich“: ±1 ms und feste Stufen, die eingestellte mit Haken. Ein
/// natives Menü kann keinen Schieberegler enthalten (siehe ADR 0013).
pub(super) fn latency_menu(current: f64) -> PopupMenu {
    let mut menu = PopupMenu::new()
        .item(PopupItem::new("latency-minus", "1 ms weniger").enabled(current > 0.0))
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
