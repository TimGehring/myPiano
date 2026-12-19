//! Bedienleiste: Datei-, Transport- und Ansichtsgruppe.

use super::*;

// ─────────── Bedienleiste ───────────

/// Drei Gruppen: links (Datei, Titel) und rechts (Ansicht) wachsen gleich, die Mitte
/// (Wiedergabe) bleibt fest und damit genau in der Mitte. Was nicht passt, fällt weg
/// (Tempo-Label → Infozeile → Gesamtdauer, siehe `style::HIDE_*`), nichts bricht um.
/// Die Leiste ist zugleich die Titelleiste: freie Stellen ziehen das Fenster, Doppelklick
/// zoomt (wie eine native Titelleiste, `.window_drag()`); links bleibt Platz für die Ampel,
/// innerhalb der linken Gruppe, damit die Mitte zum Fenster zentriert bleibt.
pub(super) fn toolbar(s: &State, m: &Metrics) -> El {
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
pub(super) fn open_button(key: &str, label: Option<&str>) -> El {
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

pub(super) fn file_group(s: &State, m: &Metrics) -> El {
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
pub(super) fn song_info(s: &State) -> String {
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

pub(super) fn transport_group(s: &State, m: &Metrics) -> El {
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
pub(super) fn wait_button(s: &State) -> El {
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
pub(super) fn view_group(s: &State, m: &Metrics) -> El {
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
