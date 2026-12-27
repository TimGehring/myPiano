//! Bedienleiste: Datei-, Transport- und Ansichtsgruppe.

use super::*;
use crate::WaitBlock;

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
pub(super) fn open_button(s: &State, key: &str, label: Option<&str>) -> El {
    let open = row()
        .key(key)
        .role("button")
        .label("Song öffnen")
        .focusable(true)
        // Touch: 44 pt hoch (Trefferfläche, [[ipad-touch]]).
        .h(if s.touch {
            st::TOUCH_TARGET
        } else {
            st::SMALL_BTN
        })
        .gap(6.0)
        .items_center()
        .radius(st::RADIUS_CONTROL)
        .fill(rgb(st::SURFACE_2))
        .border(1.0, rgb(st::CONTROL_BORDER))
        .hover(rgba(st::WHITE, st::HOVER_ALPHA))
        .on_press(|s: &mut State, tx: &mut Tx| open_dialog(s, tx))
        .child(icon(&icons::FOLDER, st::ICON).color(rgb(st::TEXT_2)));
    let open = match label {
        None => open.w(st::SMALL_BTN).justify_center(),
        Some(label) => open
            .px(10.0)
            .child(text(label).font(st::BODY_MEDIUM).color(rgb(st::TEXT))),
    };
    hinted(
        open,
        s,
        key,
        Hint::short(if s.keys_known() {
            format!("Song öffnen ({})", platform::OPEN_KEYS)
        } else {
            "Song öffnen".to_string()
        }),
    )
}

/// Tooltip ausgegrauter Wiedergabe-Knöpfe, solange kein Song offen ist.
fn no_song_hint() -> Hint {
    Hint::new(
        "Kein Song geöffnet",
        format!(
            "Öffne zuerst einen Song ({}) oder zieh eine MIDI-Datei ins Fenster.",
            platform::OPEN_KEYS
        ),
    )
}

/// Ausgegraut (Bedienungshilfen und Optik), ohne Klick.
fn grayed(el: El) -> El {
    el.disabled(true).opacity(0.6)
}

/// Menü-Knopf ganz links, nur ohne natives Menü ([`State::native_menu`], Windows): Öffnen,
/// Zuletzt geöffnet, Erste Schritte, Tastenkürzel ([`super::menus::app_menu`]).
fn app_menu_button(s: &State) -> El {
    let button = el()
        .key("app-menu")
        .role("button")
        .label("Menü")
        .focusable(true)
        .size(st::SMALL_BTN, st::SMALL_BTN)
        .radius(st::RADIUS_CONTROL)
        .center()
        .hover(rgba(st::WHITE, st::HOVER_ALPHA))
        .on_press(|s: &mut State, tx: &mut Tx| {
            tx.popup_menu(
                super::menus::app_menu(s),
                "app-menu",
                |s: &mut State, picked, tx| {
                    if let Some(id) = picked {
                        super::menus::pick_app_menu(s, id, tx);
                    }
                },
            );
        })
        .child(icon(&icons::MENU, st::ICON).color(rgb(st::TEXT_2)));
    hinted(
        button,
        s,
        "app-menu",
        Hint::new(
            "Menü",
            "Zuletzt geöffnete Songs, Erste Schritte und Tastenkürzel.",
        ),
    )
}

pub(super) fn file_group(s: &State, m: &Metrics) -> El {
    let open = open_button(s, "open", (!m.toolbar_narrow).then_some("Öffnen"));
    let mut title = text(s.song_title.as_str())
        .key("song-title")
        .font(st::BODY_BOLD)
        .color(rgb(st::TEXT))
        .truncate()
        .help_when_truncated(s.song_title.as_str());
    if m.toolbar_narrow {
        title = title.max_w(st::TITLE_MAX_W_NARROW);
    }
    let mut names = col().shrink().min_w(0.0).gap(1.0).child(title);
    if m.toolbar_w >= st::HIDE_INFO_W && !s.start_screen {
        let mut info = row().min_w(0.0).child(
            text(song_info(s))
                .key("song-info")
                .font(st::SMALL)
                .color(rgb(st::TEXT_3))
                .truncate(),
        );
        if let Some(key) = key_info(s) {
            let mut label = text(key)
                .key("song-key")
                .font(st::SMALL)
                .color(rgb(st::TEXT_3));
            if s.song.keys.is_estimated() {
                label = hinted(label, s, "song-key", key_hint());
            }
            info = info.child(label);
        }
        names = names.child(info);
    }
    // Der Ampel-Freiraum sitzt in einer inneren Zeile: Als Padding der wachsenden Gruppe
    // zählte er zu ihrer Grundgröße (flex-basis 0 + Padding), und die Mitte rückte um die Hälfte
    // nach rechts.
    let mut inner = row()
        .shrink()
        .min_w(0.0)
        .pl(m.traffic_lights)
        .gap(10.0)
        .items_center();
    if !s.native_menu {
        inner = inner.child(app_menu_button(s));
    }
    row()
        .key("file-group")
        .grow(1.0)
        .min_w(0.0)
        .child(inner.child(open).child(names))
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

/// „ · Es-Dur“ (Tonart am Songanfang), geschätzt mit Fragezeichen: „ · Es-Dur?“.
pub(super) fn key_info(s: &State) -> Option<String> {
    let key = s.song.keys.first()?;
    let mark = if s.song.keys.is_estimated() { "?" } else { "" };
    Some(format!(" · {}{mark}", key.name(s.note_naming())))
}

/// Tooltip an einer geschätzten Tonart.
pub(super) fn key_hint() -> Hint {
    Hint::short("Aus den Noten geschätzt")
}

pub(super) fn transport_group(s: &State, m: &Metrics) -> El {
    let no_song = s.start_screen;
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
        .focusable(true)
        .size(st::PLAY_BTN, st::PLAY_BTN)
        .radius(st::PLAY_BTN / 2.0)
        .center()
        .fill(rgb(st::PRIMARY_BTN))
        .hover(rgba(st::BLACK, st::PRIMARY_HOVER_ALPHA))
        .child(icon(play_icon, st::ICON).color(rgb(st::PRIMARY_BTN_TEXT)));
    let play = if no_song {
        hinted(grayed(play), s, "play", no_song_hint())
    } else {
        hinted(
            play.on_press(|s: &mut State| s.toggle_play()),
            s,
            "play",
            Hint::short(format!("{play_label} (Leertaste)")),
        )
    };
    let looping = s.loop_on;
    let loop_btn = bare_icon_button(
        "loop",
        "Loop (L)",
        &icons::LOOP,
        st::ICON_BTN,
        if looping { st::ACCENT } else { st::TEXT_2 },
    )
    .role("switch")
    .checked(looping);
    let loop_btn = if no_song {
        hinted(grayed(loop_btn), s, "loop", no_song_hint())
    } else {
        let mut btn = loop_btn.on_press(|s: &mut State| s.toggle_loop());
        if looping {
            btn = btn
                .fill(rgb(st::ACCENT_SURFACE))
                .border(1.0, rgb(st::ACCENT_BORDER));
        }
        hinted(
            btn,
            s,
            "loop",
            Hint::new(
                "Loop (L)",
                "Wiederholt die Takte zwischen A und B. Setzen mit A/B oder Shift+Ziehen auf der Leiste.",
            ),
        )
    };
    let rewind = bare_icon_button(
        "rewind",
        "Zum Anfang",
        &icons::SKIP_BACK,
        st::ICON_BTN,
        st::TEXT_2,
    );
    let rewind = if no_song {
        hinted(grayed(rewind), s, "rewind", no_song_hint())
    } else {
        hinted(
            rewind.on_press(|s: &mut State| s.rewind()),
            s,
            "rewind",
            Hint::short("Zum Anfang"),
        )
    };
    let wait_btn = wait_button(s);
    let mut time = row().gap(5.0).items_center().child(
        text("0:00")
            .key("time")
            .font(st::NUMBERS)
            .color(rgb(st::TEXT))
            .instant_changes()
            .live_text_reflow(&s.live.time),
    );
    if m.toolbar_w >= st::HIDE_TOTAL_W {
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
        .child(rewind)
        .child(play)
        .child(loop_btn)
        .child(wait_btn)
        .child(time.ml(4.0))
}

/// Tooltip des Warte-Schalters (Tabelle in Abschnitt 1 der Spezifikation).
pub fn wait_hint(s: &State) -> Hint {
    let key = if s.keys_known() { " (W)" } else { "" };
    match s.wait_block() {
        Some(WaitBlock::NoInput) => Hint::new(
            "Warte-Modus braucht ein MIDI-Keyboard",
            "Schließ ein Keyboard per USB an und drück eine Taste. Dann wartet myPiano bei \
             jeder Note auf dich.",
        ),
        Some(WaitBlock::PressKey(name)) => Hint::new(
            "Warte-Modus braucht ein MIDI-Keyboard",
            format!("Drück eine Taste am „{name}“. Dann wartet myPiano bei jeder Note auf dich."),
        ),
        None if s.wait_active() => Hint::new(
            format!("Warte-Modus an{key}"),
            "Die Wiedergabe hält vor jeder Note, bis du sie spielst.",
        ),
        None => Hint::new(
            format!("Warte-Modus{key}"),
            "Die Wiedergabe hält vor jeder Note, bis du sie spielst.",
        ),
    }
}

/// Warte-Modus (W): Akzent wie der Loop, wenn er wirkt. Ohne (bestätigtes) MIDI-Keyboard
/// gedimmt und ausgegraut, ohne Rahmenfarbe; der Tooltip sagt, warum und was zu tun ist.
pub(super) fn wait_button(s: &State) -> El {
    let blocked = s.wait_block().is_some();
    let on = s.wait_active();
    let color = match (blocked, on) {
        (true, _) => st::WAIT_DIMMED,
        (false, true) => st::ACCENT,
        (false, false) => st::TEXT_2,
    };
    let btn = bare_icon_button("wait", "Warte-Modus", &icons::WAIT, st::ICON_BTN, color)
        .role("switch")
        .checked(on);
    let btn = if blocked {
        btn.disabled(true)
    } else if on {
        btn.on_press(|s: &mut State| s.toggle_wait())
            .fill(rgb(st::ACCENT_SURFACE))
            .border(1.0, rgb(st::ACCENT_BORDER))
    } else {
        btn.on_press(|s: &mut State| s.toggle_wait())
    };
    hinted(btn, s, "wait", wait_hint(s))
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
    if !m.toolbar_narrow {
        group = group.child(text("Tempo").font(st::BODY).color(rgb(st::TEXT_2)));
    }
    // „Aa“: kleines Menü für Beschriftungen (Notennamen, Akkorde in der Roll). Hervorgehoben,
    // solange eine davon an ist.
    let labels_on = s.show_note_names || s.show_chord_marks;
    let names = el()
        .key("view-menu")
        .role("button")
        .label("Beschriftung")
        .focusable(true)
        .size(st::SMALL_BTN, st::SMALL_BTN)
        .radius(st::RADIUS_CONTROL)
        .center()
        .hover(rgba(st::WHITE, st::HOVER_ALPHA))
        .on_press(|s: &mut State, tx: &mut Tx| {
            tx.popup_menu(
                super::menus::view_menu(s),
                "view-menu",
                |s: &mut State, picked, _| {
                    if let Some(id) = picked {
                        super::menus::pick_view_menu(s, id);
                    }
                },
            );
        })
        .child(text("Aa").font(st::BODY_BOLD).color(rgb(if labels_on {
            st::TEXT
        } else {
            st::MUTED_ICON
        })));
    let names = if labels_on {
        names
            .fill(rgb(st::SURFACE_2))
            .border(1.0, rgb(st::CONTROL_BORDER))
    } else {
        names
    };
    let names = hinted(
        names,
        s,
        "view-menu",
        Hint::new(
            "Beschriftung",
            "Notennamen und Akkorde in der Roll ein- oder ausblenden.",
        ),
    );
    let window_w = m.window_w;
    let tight = m.toolbar_w < st::HIDE_TOTAL_W;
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
                } else if m.toolbar_narrow {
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
    let group = group.child(names).child(
        icon_toggle(
            s,
            "voices-toggle",
            "Seitenleiste",
            m.sidebar_open,
            (&icons::SIDEBAR, &icons::SIDEBAR),
            st::TEXT_2,
        )
        .on_press(move |s: &mut State| s.toggle_sidebar(window_w)),
    );
    // Platz für die Fensterknöpfe (Windows) als eigenes Kind, nicht als Padding: Padding zählte
    // zur Grundgröße der wachsenden Gruppe, und die Mitte rückte (wie bei der Ampel links).
    if m.caption_buttons > 0.0 {
        group.child(
            el().key("caption-room")
                .w(m.caption_buttons)
                .min_w(m.caption_buttons)
                .h(1.0),
        )
    } else {
        group
    }
}
