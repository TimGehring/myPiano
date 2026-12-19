//! Aufbau der View (Schritt 7, `docs/design/ui-redesign.md`): Bedienleiste in drei Gruppen,
//! Fortschrittsleiste, Stimmen-Seitenleiste (einklappbar), Notenrolle (ohne Song: Startbildschirm
//! mit den zuletzt geöffneten Songs), Akkordzeile, Klaviatur.
//! Nur Aufbau, keine Logik. Farben, Maße und Schriften kommen aus [`crate::style`].
//!
//! Die Notenrolle ist EINE Ebene in Song-Koordinaten in einem geclippten Viewport. Bewegt wird sie
//! ausschließlich über `live_offset`, der Tasten-Glow über `live_opacity` (siehe
//! `display_clock`). Während der Wiedergabe läuft `view()` deshalb nicht.

use rune::{
    Cx, Drag, El, FileDialogOptions, Icon, PopupItem, PopupMenu, ScrollSpec, Shape, Spring, Tx,
    canvas, col, el, icon, row, text,
};

use crate::icons;
use crate::keys::{KeyLayout, is_black};
use crate::song::mix::Preset;
use crate::soundfonts;
use crate::style::{self as st, rgb, rgba};
use crate::theory::{note_label, note_name};
use crate::{DROP_EXTENSIONS, MIDI_EXTENSIONS, ProgressDrag, RecentItem, State};

/// Was die View aus Fenstergröße und Zustand ableitet (eine Stelle für alle Maße).
struct Metrics {
    window_w: f32,
    /// Freiraum links in der Bedienleiste für die Ampel (0 im Vollbild und ohne Ampel).
    traffic_lights: f32,
    narrow: bool,
    sidebar_open: bool,
    /// Höhe unter Bedien- und Fortschrittsleiste.
    body_h: f32,
    stage_w: f32,
    roll_h: f32,
    chord_h: f32,
    keyboard_h: f32,
    keys: KeyLayout,
}

impl Metrics {
    fn of(s: &State, (w, h): (f32, f32), traffic_lights: f32) -> Metrics {
        let narrow = st::is_narrow(w);
        let open = s.sidebar_open_at(w);
        let sidebar_w = if open {
            st::SIDEBAR_W
        } else {
            st::SIDEBAR_COLLAPSED_W
        };
        let stage_w = (w - sidebar_w - 2.0 * st::MAIN_PADDING).max(200.0);
        let keys = KeyLayout::fit_zoomed(
            s.timeline.range,
            s.timeline.note_span,
            stage_w,
            st::MIN_WHITE_KEY_W,
            st::MAX_WHITE_KEY_W,
        );
        let (chord_h, keyboard_h) = if narrow {
            (st::CHORD_H_NARROW, st::KEYBOARD_H_NARROW)
        } else {
            (st::CHORD_H, st::KEYBOARD_H)
        };
        let body_h = (h - st::TOOLBAR_H - st::PROGRESS_H).max(0.0);
        let roll_h = (body_h - 2.0 * st::MAIN_PADDING - 2.0 * st::MAIN_GAP - chord_h - keyboard_h)
            .max(st::MIN_ROLL_H);
        Metrics {
            window_w: w,
            traffic_lights,
            narrow,
            sidebar_open: open,
            body_h,
            stage_w,
            roll_h,
            chord_h,
            keyboard_h,
            keys,
        }
    }
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    s.view_builds.set(s.view_builds.get() + 1);
    // Ampel: Rune misst die rechte Kante des Zoom-Knopfs (0 im Vollbild). Davon geht der
    // Innenabstand der Leiste schon ab, der Rest kommt als Freiraum vor „Öffnen“.
    let insets = cx.chrome_insets();
    let lights = insets.leading;
    let traffic_lights = if lights > 0.0 {
        (lights + st::TRAFFIC_LIGHT_GAP - st::TOOLBAR_PX).max(0.0)
    } else {
        0.0
    };
    // Vollbild: Fährt die Maus nach oben, blendet macOS Menü- und Titelleiste über dem Inhalt
    // ein (`top` > 0, die View läuft dann von selbst neu). Den Inhalt darunter schieben, statt
    // die Bedienleiste zu verdecken.
    let top = insets.top;
    let (w, h) = cx.window_size();
    let m = Metrics::of(s, (w, h - top), traffic_lights);
    let side = if m.sidebar_open {
        voice_panel(s, &m)
    } else {
        voice_rail(s, &m)
    };
    col()
        .w_full()
        .h_full()
        .pt(top)
        .fill(rgb(st::BG))
        .child(toolbar(s, &m))
        .child(progress_row(s, &m))
        .child(row().w_full().h(m.body_h).child(side).child(stage(s, &m)))
        // Drag-and-drop irgendwo aufs Fenster: eine MIDI-Datei öffnet den Song, eine SoundFont
        // kommt in den Ordner und wird genommen; andere Dateien prallen ab.
        .accepts_extensions(&DROP_EXTENSIONS)
        .on_drop_files(|s: &mut State, files, _| {
            if let Some(path) = files.first() {
                if soundfonts::is_soundfont(path) {
                    s.add_soundfont(path);
                } else {
                    s.open_song(path);
                }
            }
        })
}

/// Dialog „SoundFont hinzufügen…“: eine `.sf2` in den Ordner kopieren und nehmen.
pub fn add_soundfont_dialog(_: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "SoundFont hinzufügen".into(),
        ..Default::default()
    }
    .filter("SoundFont", &soundfonts::EXTENSIONS);
    tx.open_files(options, |s: &mut State, result, _| match result {
        Ok(Some(files)) => {
            if let Some(path) = files.first() {
                s.add_soundfont(path);
            }
        }
        Ok(None) => {}
        Err(e) => eprintln!("Dialog: {e:?}"),
    });
}

/// Dialog „Öffnen…“ für eine MIDI-Datei (Button, Startbildschirm, Menü Ablage).
pub fn open_dialog(_: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Song öffnen".into(),
        ..Default::default()
    }
    .filter("MIDI", &MIDI_EXTENSIONS);
    tx.open_files(options, |s: &mut State, result, _| match result {
        Ok(Some(files)) => {
            if let Some(path) = files.first() {
                s.open_song(path);
            }
        }
        Ok(None) => {}
        Err(e) => s.song_notice = Some(format!("Dialog: {e}")),
    });
}

// ─────────── Bausteine ───────────

/// Quadratischer Icon-Button ohne Fläche (Hover hellt auf), mit Tooltip = Label.
fn icon_button(
    key: impl Into<String>,
    label: impl Into<String>,
    ic: &'static Icon,
    size: f32,
    color: u32,
) -> El {
    let label = label.into();
    el().key(key.into())
        .role("button")
        .label(label.clone())
        .help(label)
        .focusable(true)
        .size(size, size)
        .radius(st::RADIUS_CONTROL)
        .center()
        .hover(rgba(st::WHITE, st::HOVER_ALPHA))
        .child(icon(ic, st::ICON).color(rgb(color)))
}

/// Icon-Schalter (Rolle `switch`): an = `on_icon` in `on_color`, aus = `off_icon` gedämpft.
fn icon_toggle(
    key: impl Into<String>,
    label: impl Into<String>,
    on: bool,
    (on_icon, off_icon): (&'static Icon, &'static Icon),
    on_color: u32,
) -> El {
    let (ic, color) = if on {
        (on_icon, on_color)
    } else {
        (off_icon, st::MUTED_ICON)
    };
    icon_button(key, label, ic, st::SMALL_BTN, color)
        .role("switch")
        .checked(on)
}

fn divider() -> El {
    el().size(1.0, 20.0).fill(rgb(st::CONTROL_BORDER))
}

// ─────────── Bedienleiste ───────────

/// Drei Gruppen: links (Datei, Titel) und rechts (Ansicht) wachsen gleich, die Mitte
/// (Wiedergabe) bleibt fest und damit genau in der Mitte. Was nicht passt, fällt weg
/// (Tempo-Label → Infozeile → Gesamtdauer, siehe `style::HIDE_*`), nichts bricht um.
/// Die Leiste ist zugleich die Titelleiste: freie Stellen ziehen das Fenster, Doppelklick
/// zoomt (wie eine native Titelleiste, `.window_drag()`); links bleibt Platz für die Ampel,
/// innerhalb der linken Gruppe, damit die Mitte zum Fenster zentriert bleibt.
fn toolbar(s: &State, m: &Metrics) -> El {
    row()
        .key("toolbar")
        .w_full()
        .h(st::TOOLBAR_H)
        .px(st::TOOLBAR_PX)
        .gap(12.0)
        .items_center()
        .fill(rgb(st::SURFACE))
        .border_sides([0.0, 0.0, 1.0, 0.0], rgb(st::BORDER))
        .window_drag()
        .child(file_group(s, m))
        .child(transport_group(s, m))
        .child(view_group(s, m))
}

/// Button „Öffnen“ (Ordner-Icon, mit Text oder nur Icon).
fn open_button(key: &str, label: Option<&str>) -> El {
    let open = row()
        .key(key)
        .role("button")
        .label("Song öffnen")
        .help("Song öffnen (MIDI)")
        .focusable(true)
        .h(st::SMALL_BTN)
        .gap(6.0)
        .items_center()
        .radius(st::RADIUS_CONTROL)
        .fill(rgb(st::SURFACE_2))
        .border(1.0, rgb(st::CONTROL_BORDER))
        .hover(rgba(st::WHITE, st::HOVER_ALPHA))
        .on_press(|s: &mut State, tx: &mut Tx| open_dialog(s, tx))
        .child(icon(&icons::FOLDER, st::ICON).color(rgb(st::TEXT_2)));
    match label {
        None => open.w(st::SMALL_BTN).justify_center(),
        Some(label) => open
            .px(10.0)
            .child(text(label).font(st::BODY_MEDIUM).color(rgb(st::TEXT))),
    }
}

fn file_group(s: &State, m: &Metrics) -> El {
    let open = open_button("open", (!m.narrow).then_some("Öffnen"));
    let mut title = text(s.song_title.as_str())
        .key("song-title")
        .font(st::BODY_BOLD)
        .color(rgb(st::TEXT))
        .truncate()
        .help_when_truncated(s.song_title.as_str());
    if m.narrow {
        title = title.max_w(st::TITLE_MAX_W_NARROW);
    }
    let mut names = col().shrink().min_w(0.0).gap(1.0).child(title);
    if m.window_w >= st::HIDE_INFO_W && !s.start_screen {
        names = names.child(
            text(song_info(s))
                .key("song-info")
                .font(st::SMALL)
                .color(rgb(st::TEXT_3))
                .truncate(),
        );
    }
    // Der Ampel-Freiraum sitzt in einer inneren Zeile: Als Padding der wachsenden Gruppe
    // zählte er zu ihrer Grundgröße (flex-basis 0 + Padding), und die Mitte rückte um die Hälfte
    // nach rechts.
    row().key("file-group").grow(1.0).min_w(0.0).child(
        row()
            .shrink()
            .min_w(0.0)
            .pl(m.traffic_lights)
            .gap(10.0)
            .items_center()
            .child(open)
            .child(names),
    )
}

/// „15 Stimmen · 4/4 · 120 BPM“ (Taktart und Tempo am Songanfang).
fn song_info(s: &State) -> String {
    let voices = match s.song.voices.len() {
        1 => "1 Stimme".to_string(),
        n => format!("{n} Stimmen"),
    };
    let (num, den) = s.song.info.meter;
    match s.song.info.bpm {
        Some(bpm) => format!("{voices} · {num}/{den} · {bpm:.0} BPM"),
        None => format!("{voices} · {num}/{den}"),
    }
}

fn transport_group(s: &State, m: &Metrics) -> El {
    let playing = s.clock.is_playing();
    let (play_label, play_icon) = if playing {
        ("Pause", &icons::PAUSE)
    } else {
        ("Play", &icons::PLAY)
    };
    let play = el()
        .key("play")
        .role("button")
        .label(play_label)
        .help(format!("{play_label} (Leertaste)"))
        .focusable(true)
        .size(st::PLAY_BTN, st::PLAY_BTN)
        .radius(st::PLAY_BTN / 2.0)
        .center()
        .fill(rgb(st::PRIMARY_BTN))
        .hover(rgba(st::BLACK, st::PRIMARY_HOVER_ALPHA))
        .on_press(|s: &mut State| s.toggle_play())
        .child(icon(play_icon, st::ICON).color(rgb(st::PRIMARY_BTN_TEXT)));
    let looping = s.loop_on;
    let mut loop_btn = icon_button(
        "loop",
        "Loop (L)",
        &icons::LOOP,
        st::ICON_BTN,
        if looping { st::ACCENT } else { st::TEXT_2 },
    )
    .role("switch")
    .checked(looping)
    .on_press(|s: &mut State| s.toggle_loop());
    if looping {
        loop_btn = loop_btn
            .fill(rgb(st::ACCENT_SURFACE))
            .border(1.0, rgb(st::ACCENT_BORDER));
    }
    let wait_btn = wait_button(s);
    let mut time = row().gap(5.0).items_center().child(
        text("0:00")
            .key("time")
            .font(st::NUMBERS)
            .color(rgb(st::TEXT))
            .instant_changes()
            .live_text_reflow(&s.live.time),
    );
    if m.window_w >= st::HIDE_TOTAL_W {
        time = time.child(
            text(format!("/ {}", s.live.total))
                .key("total-time")
                .font(st::NUMBERS)
                .color(rgb(st::TEXT_3)),
        );
    }
    row()
        .key("transport")
        .gap(8.0)
        .items_center()
        .child(
            icon_button(
                "rewind",
                "Zum Anfang",
                &icons::SKIP_BACK,
                st::ICON_BTN,
                st::TEXT_2,
            )
            .on_press(|s: &mut State| s.rewind()),
        )
        .child(play)
        .child(loop_btn)
        .child(wait_btn)
        .child(time.ml(4.0))
}

/// Warte-Modus (W): Akzent wie der Loop, wenn er wirkt. Ohne MIDI-Keyboard ausgegraut, mit
/// Tooltip, warum.
fn wait_button(s: &State) -> El {
    let has_device = s.input.device().is_some();
    let on = s.wait_active();
    let (help, color) = match (has_device, on) {
        (false, _) => ("Warte-Modus (W): braucht ein MIDI-Keyboard", st::MUTED_ICON),
        (true, true) => (
            "Warte-Modus an (W): hält vor jeder Note, bis du sie spielst",
            st::ACCENT,
        ),
        (true, false) => (
            "Warte-Modus (W): hält vor jeder Note, bis du sie spielst",
            st::TEXT_2,
        ),
    };
    let btn = icon_button("wait", "Warte-Modus", &icons::WAIT, st::ICON_BTN, color)
        .help(help)
        .role("switch")
        .checked(on);
    if !has_device {
        return btn.disabled(true).opacity(0.6);
    }
    let btn = btn.on_press(|s: &mut State| s.toggle_wait());
    if on {
        btn.fill(rgb(st::ACCENT_SURFACE))
            .border(1.0, rgb(st::ACCENT_BORDER))
    } else {
        btn
    }
}

/// Gerät in der Bedienleiste: Keyboard-Icon und Name (schmal nur das Icon, Name im Tooltip).
/// Ein Klick öffnet ein Menü: Geräte (verbundenes mit Haken), „Meine Töne über die App
/// spielen“.
fn device_chip(s: &State, m: &Metrics) -> El {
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

fn font_menu(s: &State, mut menu: PopupMenu) -> PopupMenu {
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
fn latency_menu(current: f64) -> PopupMenu {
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

fn view_group(s: &State, m: &Metrics) -> El {
    let mut kit = rune_kit::Kit::neutral(true);
    kit.c.bg_accent = rgb(st::ACCENT);
    let mut group = row()
        .key("view-group")
        .grow(1.0)
        .min_w(0.0)
        .justify_end()
        .gap(8.0)
        .items_center();
    if !m.narrow {
        group = group.child(text("Tempo").font(st::BODY).color(rgb(st::TEXT_2)));
    }
    let names_on = s.show_note_names;
    let names = el()
        .key("names")
        .role("switch")
        .label("Notennamen")
        .help("Notennamen ein/aus")
        .checked(names_on)
        .focusable(true)
        .size(st::SMALL_BTN, st::SMALL_BTN)
        .radius(st::RADIUS_CONTROL)
        .center()
        .hover(rgba(st::WHITE, st::HOVER_ALPHA))
        .on_press(|s: &mut State| s.show_note_names = !s.show_note_names)
        .child(text("Aa").font(st::BODY_BOLD).color(rgb(if names_on {
            st::TEXT
        } else {
            st::MUTED_ICON
        })));
    let names = if names_on {
        names
            .fill(rgb(st::SURFACE_2))
            .border(1.0, rgb(st::CONTROL_BORDER))
    } else {
        names
    };
    let window_w = m.window_w;
    let tight = window_w < st::HIDE_TOTAL_W;
    let group = group
        .child(
            rune_kit::Slider::new("speed", s.speed_pct)
                .range(25.0..=100.0)
                .step(5.0)
                .label("Tempo")
                .hide_label()
                .value_text(format!("{:.0} %", s.speed_pct))
                .width(if tight {
                    st::SPEED_SLIDER_W_TIGHT
                } else if m.narrow {
                    st::SPEED_SLIDER_W_NARROW
                } else {
                    st::SPEED_SLIDER_W
                })
                .on_change(|s: &mut State, v, _| s.set_speed_pct(v))
                .build(&kit),
        )
        .child(
            text(format!("{:.0} %", s.speed_pct))
                .key("speed-value")
                .w(40.0)
                .font(st::NUMBERS)
                .color(rgb(st::TEXT_2)),
        )
        .child(device_chip(s, m));
    let group = if tight { group } else { group.child(divider()) };
    group.child(names).child(
        icon_toggle(
            "voices-toggle",
            "Seitenleiste",
            m.sidebar_open,
            (&icons::SIDEBAR, &icons::SIDEBAR),
            st::TEXT_2,
        )
        .on_press(move |s: &mut State| s.toggle_sidebar(window_w)),
    )
}

// ─────────── Fortschrittsleiste ───────────

/// Zeile unter der Bedienleiste: Leiste über den ganzen Song, rechts „Loop T. 24–30“, wenn
/// der Loop an ist.
fn progress_row(s: &State, m: &Metrics) -> El {
    let label = s.active_loop().map(|span| {
        let (a, b) = s.bars.bar_numbers(span);
        if a == b {
            format!("Loop T. {a}")
        } else {
            format!("Loop T. {a}–{b}")
        }
    });
    let label_w = if label.is_some() {
        st::LOOP_LABEL_W + 12.0
    } else {
        0.0
    };
    let width = (m.window_w - 2.0 * st::TOOLBAR_PX - label_w).max(100.0);
    let mut r = row()
        .key("progress-row")
        .w_full()
        .h(st::PROGRESS_H)
        .px(st::TOOLBAR_PX)
        .gap(12.0)
        .items_center()
        .fill(rgb(st::SURFACE))
        .border_sides([0.0, 0.0, 1.0, 0.0], rgb(st::BORDER))
        .child(progress_bar(s, width));
    if let Some(label) = label {
        r = r.child(
            text(label)
                .key("loop-label")
                .w(st::LOOP_LABEL_W)
                .font(st::NUMBERS_SMALL)
                .color(rgb(st::ACCENT))
                .truncate(),
        );
    }
    r
}

/// Fortschrittsleiste über den ganzen Song: Taktstriche (jeder 4. Takt volle Höhe), gespielter
/// Teil aufgehellt, Loop-Bereich (an: Akzent, aus: neutral), Positionsmarke. Marke und
/// gespielter Teil bewegen sich nur über `live_offset` (Display-Clock), Striche und Bereich
/// ändern sich nur mit Song, Loop oder Fenstergröße. Klick/Ziehen springt (Seek erst beim
/// Loslassen), Shift+Ziehen zieht einen Loop auf (siehe [`State::progress_drag`]).
fn progress_bar(s: &State, width: f32) -> El {
    s.live.set_progress_width(width);
    let h = st::PROGRESS_TRACK_H;
    let duration = s.timeline.duration_s.max(1e-9);
    let x_of = |t: f64| ((t / duration) as f32 * width).clamp(0.0, width);
    let mut bar = el()
        .key("progress")
        .role("slider")
        .label("Position im Song")
        .size(width, h)
        .radius(st::RADIUS_SEGMENT)
        .fill(rgb(st::SURFACE_2))
        .clip_soft(0.0);
    if let Some((span, on)) = s
        .loop_preview
        .map(|l| (l, true))
        .or(s.loop_range.map(|l| (l, s.loop_on)))
    {
        let (x0, x1) = (x_of(span.start), x_of(span.end));
        let (fill, edge) = if on {
            (rgba(st::ACCENT, st::LOOP_FILL_ALPHA), rgb(st::ACCENT))
        } else {
            (rgba(st::WHITE, st::LOOP_OFF_ALPHA), rgb(st::MUTED_ICON))
        };
        bar = bar.child(
            el().key(if on { "loop-on" } else { "loop-off" })
                .size((x1 - x0).max(4.0), h)
                .absolute(x0, 0.0)
                .fill(fill)
                .border_sides([0.0, 2.0, 0.0, 2.0], edge),
        );
    }
    let starts = s.bars.starts();
    let spacing = width / starts.len().max(1) as f32;
    // Nur jeder 2./4./8./… Takt, wenn sie zu eng stehen: Zweierpotenz, damit die Takte 1, 5, 9, …
    // (volle Höhe) dabei bleiben.
    let every =
        ((st::MIN_TICK_GAP / spacing.max(1e-3)).ceil().max(1.0) as usize).next_power_of_two();
    let tick = rgba(st::MUTED_ICON, st::TICK_ALPHA);
    for (i, &t) in starts.iter().enumerate().step_by(every).skip(1) {
        if t >= duration {
            break;
        }
        let tick_h = if i % 4 == 0 { h } else { h * 0.5 };
        bar = bar.child(
            el().size(1.0, tick_h)
                .absolute(x_of(t), h - tick_h)
                .fill(tick),
        );
    }
    bar.child(
        // Gespielter Teil: so breit wie die Leiste, links daneben; die Marken-Verschiebung
        // schiebt seine rechte Kante genau an die Position (Rest abgeschnitten).
        el().key("progress-played")
            .size(width, h)
            .absolute(-width, 0.0)
            .fill(rgba(st::WHITE, st::PLAYED_ALPHA))
            .live_offset(&s.live.progress_offset),
    )
    .child(
        el().key("progress-marker")
            .size(2.0, h)
            .absolute(-1.0, 0.0)
            .fill(rgb(st::TEXT))
            .live_offset(&s.live.progress_offset),
    )
    .on_drag(|s: &mut State, d: &mut Drag, tx: &mut Tx| {
        let w = d.w.max(1.0);
        let live_only = s.progress_drag(ProgressDrag {
            phase: d.phase,
            at: d.x / w,
            start: d.start_x / w,
            shift: d.press_mods().shift,
            cancelled: d.cancelled(),
        });
        if live_only {
            tx.live_only();
        }
    })
}

// ─────────── Seitenleiste ───────────

/// Farbpunkt einer Stimme (gestreift ab Stimme 17, blass, wenn ausgeblendet).
fn voice_dot(voice: usize, visible: bool) -> El {
    let alpha = if visible { 1.0 } else { st::HIDDEN_DOT_ALPHA };
    let mut dot = el()
        .size(st::VOICE_DOT, st::VOICE_DOT)
        .radius(3.0)
        .fill(rgba(st::voice_rgb(voice), alpha));
    if st::is_striped(voice) {
        dot = dot.child(stripes(st::VOICE_DOT, st::VOICE_DOT).absolute(0.0, 0.0));
    }
    dot
}

/// Seitenleiste: Kopf mit Zählern, Presets als Segment-Control, scrollende Stimmenliste mit
/// Farbpunkt, Name („…“ + Tooltip), Notenanzahl und Icon-Schaltern Sehen/Hören.
fn voice_panel(s: &State, m: &Metrics) -> El {
    let shown = s.mix.iter().filter(|x| x.visible).count();
    let heard = s.mix.iter().filter(|x| x.audible).count();
    let header = col()
        .px(16.0)
        .pt(14.0)
        .pb(12.0)
        .gap(2.0)
        .child(text("Stimmen").font(st::BODY_BOLD).color(rgb(st::TEXT)))
        .child(
            text(format!("{shown} sichtbar · {heard} hörbar"))
                .key("voice-counts")
                .font(st::SMALL)
                .color(rgb(st::TEXT_3)),
        );

    let mut presets = row()
        .key("presets")
        .role("radiogroup")
        .label("Vorauswahl")
        .h(st::SEGMENT_H)
        .mx(16.0)
        .padding(2.0)
        .gap(2.0)
        .radius(st::RADIUS_CONTROL)
        .fill(rgb(st::BG))
        .border(1.0, rgb(st::CONTROL_BORDER));
    for preset in Preset::ALL {
        let selected = preset.mix(&s.song.voices) == s.mix;
        let mut seg = el()
            .key(preset.key())
            .role("radio")
            .label(preset.label())
            .checked(selected)
            .focusable(true)
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .radius(st::RADIUS_SEGMENT)
            .center()
            .hover(rgba(st::WHITE, st::HOVER_ALPHA))
            .on_press(move |s: &mut State| s.apply_preset(preset))
            .child(
                text(preset.label())
                    .font(st::BODY_MEDIUM)
                    .color(rgb(if selected { st::TEXT } else { st::TEXT_2 }))
                    .truncate(),
            );
        if selected {
            seg = seg.fill(rgb(st::SURFACE_2));
        }
        presets = presets.child(seg);
    }

    let mut list = col().key("voice-list").w_full().px(8.0).py(8.0).gap(2.0);
    for (i, voice) in s.song.voices.iter().enumerate() {
        let mix = s.mix[i];
        let names = col()
            .grow(1.0)
            .min_w(0.0)
            .gap(1.0)
            .child(
                text(voice.name.as_str())
                    .font(st::BODY)
                    .color(rgb(if mix.visible { st::TEXT } else { st::TEXT_2 }))
                    .truncate()
                    .help_when_truncated(voice.name.as_str()),
            )
            .child(
                text(match voice.note_count {
                    1 => "1 Note".to_string(),
                    n => format!("{n} Noten"),
                })
                .font(st::SMALL)
                .color(rgb(st::TEXT_3)),
            );
        let mut line = row()
            .key(format!("voice-{i}"))
            .w_full()
            .h(st::VOICE_ROW_H)
            .pl(10.0)
            .pr(4.0)
            .gap(10.0)
            .items_center()
            .radius(st::RADIUS_CONTROL)
            .child(voice_dot(i, mix.visible))
            .child(names)
            .child(
                icon_toggle(
                    format!("see-{i}"),
                    format!("{} sehen", voice.name),
                    mix.visible,
                    (&icons::EYE, &icons::EYE_OFF),
                    st::TEXT,
                )
                .on_press(move |s: &mut State| s.toggle_visible(i)),
            )
            .child(
                icon_toggle(
                    format!("hear-{i}"),
                    format!("{} hören", voice.name),
                    mix.audible,
                    (&icons::SPEAKER, &icons::SPEAKER_OFF),
                    st::TEXT_2,
                )
                .on_press(move |s: &mut State| s.toggle_audible(i)),
            );
        if mix.visible {
            line = line.fill(rgb(st::SURFACE_2));
        }
        list = list.child(line);
    }
    if s.song.voices.is_empty() {
        list = list.child(
            text(if s.start_screen {
                "Noch kein Song geöffnet"
            } else {
                "Keine Noten im Song"
            })
            .font(st::BODY)
            .color(rgb(st::TEXT_2))
            .px(10.0),
        );
    }
    let mut panel = col()
        .key("voices")
        .w(st::SIDEBAR_W)
        .h(m.body_h)
        .fill(rgb(st::SURFACE))
        .border_sides([0.0, 1.0, 0.0, 0.0], rgb(st::BORDER))
        .child(header);
    // Ohne Song passte die leere Auswahl auf jedes Preset, alle sähen gewählt aus.
    if !s.start_screen {
        panel = panel.child(presets);
    }
    panel.child(
        col()
            .key("voice-scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .mt(8.0)
            .scroll(ScrollSpec::default())
            .child(list),
    )
}

/// Eingeklappte Seitenleiste: Aufklapp-Button und die Farbpunkte der sichtbaren Stimmen
/// (Tooltip mit Name).
fn voice_rail(s: &State, m: &Metrics) -> El {
    let window_w = m.window_w;
    let mut dots = col().w_full().items_center().gap(4.0);
    for (i, voice) in s.song.voices.iter().enumerate() {
        if !s.mix[i].visible {
            continue;
        }
        dots = dots.child(
            el().key(format!("rail-dot-{i}"))
                .role("image")
                .label(voice.name.as_str())
                .help(voice.name.as_str())
                .size(28.0, 24.0)
                .center()
                .child(voice_dot(i, true)),
        );
    }
    col()
        .key("voices-rail")
        .w(st::SIDEBAR_COLLAPSED_W)
        .h(m.body_h)
        .pt(10.0)
        .gap(10.0)
        .items_center()
        .fill(rgb(st::SURFACE))
        .border_sides([0.0, 1.0, 0.0, 0.0], rgb(st::BORDER))
        .child(
            icon_button(
                "voices-expand",
                "Stimmen einblenden",
                &icons::SIDEBAR,
                st::SMALL_BTN,
                st::TEXT_2,
            )
            .on_press(move |s: &mut State| s.toggle_sidebar(window_w)),
        )
        .child(
            // `col()`: In einer Zeile würde die Liste quer auf die Höhe des Viewports
            // gestreckt und liefe über sie hinaus, statt zu scrollen.
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(dots),
        )
}

// ─────────── Hauptbereich ───────────

fn stage(s: &State, m: &Metrics) -> El {
    col()
        .key("stage")
        .grow(1.0)
        .min_w(0.0)
        .padding(st::MAIN_PADDING)
        .gap(st::MAIN_GAP)
        .items_center()
        .child(if s.start_screen {
            start_screen(s, m)
        } else {
            note_roll(s, m)
        })
        .child(chord_bar(s, m))
        .child(keyboard(s, m))
}

/// Diagonale Streifen `/` als Polygone in einem `width × height`-Rechteck: Bänder
/// `c ≤ x + y ≤ c + STRIPE_WIDTH` mit `c` im Abstand `STRIPE_PERIOD`, auf das Rechteck
/// zugeschnitten (Sutherland–Hodgman gegen zwei Halbebenen).
pub fn stripe_bands(width: f32, height: f32) -> Vec<Vec<[f32; 2]>> {
    let rect = vec![[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]];
    let mut bands = Vec::new();
    let mut c = -st::STRIPE_WIDTH;
    while c < width + height {
        let lower = clip_half_plane(&rect, |p| p[0] + p[1] - c);
        let band = clip_half_plane(&lower, |p| c + st::STRIPE_WIDTH - p[0] - p[1]);
        if band.len() >= 3 {
            bands.push(band);
        }
        c += st::STRIPE_PERIOD;
    }
    bands
}

/// Teil des konvexen Polygons mit `side(p) ≥ 0` (`side` ist affin).
fn clip_half_plane(poly: &[[f32; 2]], side: impl Fn([f32; 2]) -> f32) -> Vec<[f32; 2]> {
    let mut out = Vec::with_capacity(poly.len() + 2);
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        let (sa, sb) = (side(a), side(b));
        if sa >= 0.0 {
            out.push(a);
        }
        if (sa >= 0.0) != (sb >= 0.0) {
            let t = sa / (sa - sb);
            out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
        }
    }
    out
}

/// Streifen-Ebene für einen Balken (oder Farbpunkt) ab Stimme 17.
fn stripes(width: f32, height: f32) -> El {
    let color = rgba(st::BLACK, st::STRIPE_ALPHA);
    let shape = stripe_bands(width, height)
        .into_iter()
        .fold(Shape::new(), |shape, band| shape.fill(band, color));
    canvas(shape).size(width, height)
}

/// Viewport (geclippt) mit einer Ebene, die alle Noten in Song-Koordinaten enthält:
/// Unterkante der Ebene = Song-Anfang, eine Note bei `start` liegt `start × px_pro_s` darüber.
/// `live_offset = [0, pos × px_pro_s]` schiebt die Ebene nach unten, sodass Noten bei `pos`
/// die Unterkante des Viewports (die Klaviatur) erreichen. Darunter feste Führungslinien an
/// jeder weißen Taste (an C kräftiger).
fn note_roll(s: &State, m: &Metrics) -> El {
    let keys = &m.keys;
    let roll_h = m.roll_h;
    let pps = s.timeline.px_per_s;
    let mut roll = el()
        .key("roll")
        .size(keys.width(), roll_h)
        .fill(rgb(st::SURFACE))
        .radius(st::RADIUS_CONTROL)
        .clip_soft(0.0);
    for midi in keys.range.iter().filter(|&m| !is_black(m)).skip(1) {
        let alpha = if midi % 12 == 0 {
            st::GUIDE_C_ALPHA
        } else {
            st::GUIDE_ALPHA
        };
        roll = roll.child(
            el().size(1.0, roll_h)
                .absolute(keys.key_x(midi), 0.0)
                .fill(rgba(st::WHITE, alpha)),
        );
    }
    let layer_h = (s.timeline.duration_s as f32 * pps).max(roll_h);
    let mut layer = el()
        .key("roll-layer")
        .size(keys.width(), layer_h)
        .absolute(0.0, roll_h - layer_h)
        .live_offset(&s.live.roll_offset);
    let inset = (keys.black_w * 0.08).clamp(1.0, 3.0);
    // Der Zoom enthält immer alle sichtbaren Noten; der Filter schützt nur `key_x`.
    for note in s.notes.iter().filter(|n| keys.range.contains(n.midi)) {
        let height = (note.duration * pps).max(4.0);
        let width = keys.key_w(note.midi) - inset * 2.0;
        let top = layer_h - note.start * pps - height;
        let fill = st::bar_rgb(note.voice, is_black(note.midi));
        let mut bar = el()
            .size(width, height)
            .absolute(keys.key_x(note.midi) + inset, top)
            .radius(st::RADIUS_BAR.min(width * 0.5).min(height * 0.5))
            .fill(rgb(fill));
        if st::is_striped(note.voice) {
            bar = bar.child(stripes(width, height).absolute(0.0, 0.0));
        }
        if s.show_note_names && st::note_name_fits(width, height) {
            bar = bar.justify_center().items_end().pb(4.0).child(
                text(note_name(note.midi))
                    .font(st::NOTE_NAME)
                    .color(rgb(st::note_label_rgb(fill))),
            );
        }
        layer = layer.child(bar);
    }
    let roll = roll.child(layer).child(notices(s));
    if s.sync_test {
        roll.child(sync_latency(s, keys.width(), roll_h))
    } else {
        roll
    }
}

/// Sync-Test: Latenz-Ausgleich groß über der Roll, mit Tastenhinweis.
fn sync_latency(s: &State, width: f32, roll_h: f32) -> El {
    let (value, hint) = match s.playing_latency() {
        Some(ms) => (format!("{ms:.0} ms"), "↑ / ↓  ±1 ms   ·   Shift  ±10 ms"),
        None => (
            "–".to_owned(),
            "nur mit MIDI-Ausgang als Klangquelle (Menü am Gerät)",
        ),
    };
    let panel = col()
        .key("sync-latency")
        .items_center()
        .gap(2.0)
        .px(24.0)
        .py(14.0)
        .radius(st::RADIUS_SEGMENT)
        .fill(rgba(st::BLACK, 0.55))
        .child(
            text("Latenz-Ausgleich")
                .font(st::BODY_MEDIUM)
                .color(rgb(st::TEXT_2)),
        )
        .child(
            text(value)
                .key("sync-latency-value")
                .font(st::CHORD)
                .color(rgb(st::TEXT)),
        )
        .child(text(hint).font(st::SMALL).color(rgb(st::TEXT_3)));
    row()
        .size(width, roll_h * 0.4)
        .absolute(0.0, roll_h * 0.15)
        .justify_center()
        .items_center()
        .child(panel)
}

/// Hinweise oben links über Roll bzw. Startbildschirm (gedämpftes Bernstein).
fn notices(s: &State) -> El {
    let notices = [
        ("song-notice", s.song_notice.as_deref()),
        ("library-notice", s.library_notice.as_deref()),
        ("audio-notice", s.audio_notice.as_deref()),
        ("input-notice", s.input.notice.as_deref()),
        ("output-notice", s.output_notice.as_deref()),
        ("font-notice", s.fonts.notice.as_deref()),
    ];
    let mut stack = col().absolute(12.0, 10.0).gap(6.0);
    for (key, notice) in notices {
        if let Some(notice) = notice {
            stack = stack.child(
                el().key(key)
                    .px(10.0)
                    .py(6.0)
                    .radius(st::RADIUS_SEGMENT)
                    .fill(rgb(st::NOTICE_BG))
                    .child(
                        text(notice)
                            .font(st::BODY_MEDIUM)
                            .color(rgb(st::NOTICE_TEXT)),
                    ),
            );
        }
    }
    stack
}

// ─────────── Startbildschirm ───────────

/// Statt der Roll, solange kein Song offen ist: Überschrift mit „Öffnen…“, Hinweis auf
/// Drag-and-drop und die zuletzt geöffneten Songs (scrollt, wenn sie nicht passen). Fehlende
/// Dateien ausgegraut mit „nicht gefunden“ und Entfernen-Button.
fn start_screen(s: &State, m: &Metrics) -> El {
    let panel_w = st::START_PANEL_W.min(m.stage_w - 48.0).max(200.0);
    let panel_h = (m.roll_h - 48.0).max(0.0);
    let header = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text("Zuletzt geöffnet")
                        .font(st::HEADING)
                        .color(rgb(st::TEXT)),
                )
                .child(
                    text("Song wählen, öffnen oder eine MIDI-Datei ins Fenster ziehen")
                        .key("drop-hint")
                        .font(st::SMALL)
                        .color(rgb(st::TEXT_3))
                        .truncate(),
                ),
        )
        .child(open_button("start-open", Some("Öffnen…")));
    let mut list = col().key("recent-list").w_full().gap(4.0);
    for (i, item) in s.recent.iter().enumerate() {
        list = list.child(recent_row(i, item));
    }
    if s.recent.is_empty() {
        list = list.child(
            el().key("recent-empty")
                .w_full()
                .h(st::RECENT_ROW_H)
                .px(12.0)
                .items_center()
                .radius(st::RADIUS_CONTROL)
                .border(1.0, rgb(st::BORDER))
                .child(
                    text("Noch keine Songs geöffnet")
                        .font(st::BODY)
                        .color(rgb(st::TEXT_2)),
                ),
        );
    }
    let panel = col().w(panel_w).h(panel_h).gap(16.0).child(header).child(
        col()
            .key("recent-scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(list),
    );
    el().key("start-screen")
        .size(m.stage_w, m.roll_h)
        .fill(rgb(st::SURFACE))
        .radius(st::RADIUS_CONTROL)
        .clip_soft(0.0)
        .justify_center()
        .pt(24.0)
        .child(panel)
        .child(notices(s))
}

/// Ein Song der Liste: Titel über Dauer und „zuletzt geübt vor …“. Klick öffnet ihn; fehlt die
/// Datei, ist die Zeile ausgegraut und hat stattdessen „nicht gefunden“ und Entfernen.
fn recent_row(i: usize, item: &RecentItem) -> El {
    let title_color = if item.missing { st::TEXT_3 } else { st::TEXT };
    let names = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(
            text(item.title.as_str())
                .font(st::BODY_MEDIUM)
                .color(rgb(title_color))
                .truncate()
                .help_when_truncated(item.title.as_str()),
        )
        .child(
            text(item.detail.as_str())
                .font(st::SMALL)
                .color(rgb(st::TEXT_3))
                .truncate(),
        );
    let line = row()
        .key(format!("recent-{i}"))
        .w_full()
        .h(st::RECENT_ROW_H)
        .pl(12.0)
        .pr(6.0)
        .gap(10.0)
        .items_center()
        .radius(st::RADIUS_CONTROL)
        .child(names);
    if item.missing {
        let key = item.key.clone();
        line.border(1.0, rgb(st::BORDER))
            .child(
                text("nicht gefunden")
                    .key(format!("recent-missing-{i}"))
                    .font(st::SMALL)
                    .color(rgb(st::TEXT_3)),
            )
            .child(
                icon_button(
                    format!("recent-remove-{i}"),
                    format!("{} aus der Liste entfernen", item.title),
                    &icons::CLOSE,
                    st::SMALL_BTN,
                    st::TEXT_2,
                )
                .on_press(move |s: &mut State| s.forget_recent(&key)),
            )
    } else {
        let path = item.path.clone();
        line.role("button")
            .label(format!("{} öffnen", item.title))
            .focusable(true)
            .fill(rgb(st::SURFACE_2))
            .hover(rgba(st::WHITE, st::HOVER_ALPHA))
            .on_press(move |s: &mut State| s.open_song(&path))
    }
}

/// Akkordzeile: aktueller Akkord groß und genau in der Mitte, rechts daneben „→ nächster“
/// klein in text-3. Beide Texte sind `LiveText` und werden von der Display-Clock gesetzt (kein
/// View-Rebuild), der Pfeil blendet über `live_opacity` ein, wenn es einen nächsten gibt.
/// Links und rechts wachsen gleich, damit der aktuelle Akkord nicht wandert, wenn der nächste
/// breiter wird. `live_text_reflow`, weil `live_text` nur in die beim Aufbau gemessene Box malt
/// (Starttext "" = Breite 0); `instant_changes`, damit nichts animiert nachrutscht.
fn chord_bar(s: &State, m: &Metrics) -> El {
    let (current, next) = if m.narrow {
        (st::CHORD_NARROW, st::NEXT_CHORD_NARROW)
    } else {
        (st::CHORD, st::NEXT_CHORD)
    };
    row()
        .key("chord-bar")
        .w(m.stage_w)
        .h(m.chord_h)
        .items_center()
        .child(el().grow(1.0).min_w(0.0))
        .child(
            text("")
                .key("chord")
                .font(current)
                .color(rgb(st::TEXT))
                .instant_changes()
                .live_text_reflow(&s.live.chord),
        )
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .pl(16.0)
                .gap(8.0)
                .items_center()
                .child(
                    text("→")
                        .key("next-arrow")
                        .font(next)
                        .color(rgb(st::TEXT_3))
                        .live_opacity(&s.live.next_chord_shown),
                )
                .child(
                    text("")
                        .key("next-chord")
                        .font(next)
                        .color(rgb(st::TEXT_3))
                        .instant_changes()
                        .live_text_reflow(&s.live.next_chord),
                ),
        )
}

fn keyboard(s: &State, m: &Metrics) -> El {
    let keys = &m.keys;
    let white_h = m.keyboard_h;
    let black_h = white_h * st::BLACK_KEY_H;
    let range = keys.range;
    let mut board = el().key("keyboard").size(keys.width(), white_h);
    // Weiße Tasten zuerst, schwarze darüber.
    let whites = range.iter().filter(|&m| !is_black(m));
    let blacks = range.iter().filter(|&m| is_black(m));
    for midi in whites.chain(blacks) {
        let black = is_black(midi);
        let (w, h) = if black {
            (keys.black_w, black_h)
        } else {
            (keys.white_w, white_h)
        };
        let radius = (w * 0.2).min(4.0);
        let mut key = el()
            .key(format!("key-{midi}"))
            .size(w, h)
            .absolute(keys.key_x(midi), 0.0)
            .radius(radius);
        key = if black {
            key.fill(rgb(st::KEY_BLACK))
        } else {
            key.fill(rgb(st::KEY_WHITE))
                .border(1.0, rgb(st::KEY_WHITE_BORDER))
        };
        // Glow-Arrays laufen über den ganzen Bereich der Timeline; der Zoom ist ein Teil davon.
        if let Some(i) = s.timeline.range.index(midi) {
            key = key.child(
                el().key(format!("glow-{midi}"))
                    .size(w, h)
                    .absolute(0.0, 0.0)
                    .radius(radius)
                    .live_fill(&s.live.key_color[i])
                    .live_opacity(&s.live.key_glow[i]),
            );
        }
        let live = s.timeline.range.index(midi);
        // Beschriftung nur an C, mit Oktave.
        let labeled = midi % 12 == 0 && s.show_note_names;
        let label = |color: El| {
            el().size(w, 14.0)
                .absolute(0.0, h - 18.0)
                .center()
                .child(color)
        };
        if labeled {
            key = key.child(label(
                text(note_label(midi))
                    .font(st::KEY_NAME)
                    .color(rgb(st::KEY_LABEL)),
            ));
        }
        // Feedback eines Anschlags (grün/rot): kurz voll, dann ausblenden (`Live::pulse`). Liegt
        // über der Beschriftung und bringt eine eigene mit, in Weiß oder Dunkel nach Kontrast.
        if let Some(i) = live {
            let mut feedback = el()
                .key(format!("feedback-{midi}"))
                .size(w, h)
                .absolute(0.0, 0.0)
                .radius(radius)
                .live_fill(&s.live.key_feedback_color[i])
                .live_opacity(
                    s.live.key_feedback[i]
                        .smooth(Spring::new(0.06, 0.0))
                        .rest(Spring::new(0.35, 0.0)),
                );
            if labeled {
                feedback = feedback.child(label(
                    text(note_label(midi))
                        .key(format!("feedback-label-{midi}"))
                        .font(st::KEY_NAME)
                        .live_text_color(&s.live.key_feedback_label[i]),
                ));
            }
            key = key.child(feedback);
        }
        // Auf dem Keyboard gedrückt: Ring weiß außen, dunkel innen (unabhängig vom Glow).
        if let Some(i) = live {
            let inner = st::PRESSED_RING_W;
            key = key.child(
                el().key(format!("pressed-{midi}"))
                    .size(w, h)
                    .absolute(0.0, 0.0)
                    .radius(radius)
                    .border(st::PRESSED_RING_W, rgb(st::PRESSED_RING_OUTER))
                    .live_opacity(&s.live.key_pressed[i])
                    .child(
                        el().size((w - 2.0 * inner).max(0.0), (h - 2.0 * inner).max(0.0))
                            .absolute(inner, inner)
                            .radius((radius - inner).max(0.0))
                            .border(st::PRESSED_RING_INNER_W, rgb(st::PRESSED_RING_INNER)),
                    ),
            );
        }
        board = board.child(key);
    }
    board
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(poly: &[[f32; 2]]) -> f32 {
        let n = poly.len();
        (0..n)
            .map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % n]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f32>()
            .abs()
            / 2.0
    }

    /// Streifen bleiben im Balken und decken etwa Breite/Periode der Fläche.
    #[test]
    fn stripes_stay_inside_the_bar() {
        for (w, h) in [(20.0, 100.0), (12.0, 6.0), (40.0, 300.0), (10.0, 10.0)] {
            let bands = stripe_bands(w, h);
            assert!(!bands.is_empty(), "{w}×{h}");
            for p in bands.iter().flatten() {
                assert!(p[0] >= -1e-3 && p[0] <= w + 1e-3, "{p:?}");
                assert!(p[1] >= -1e-3 && p[1] <= h + 1e-3, "{p:?}");
            }
            let covered: f32 = bands.iter().map(|b| area(b)).sum();
            let share = covered / (w * h);
            let expected = st::STRIPE_WIDTH / st::STRIPE_PERIOD;
            assert!((share - expected).abs() < 0.12, "{w}×{h}: {share}");
        }
    }
}
