//! Stimmen-Seitenleiste (offen) und Stimmen-Schiene (eingeklappt).

use super::*;
use crate::app::SplitScope;

// ─────────── Seitenleiste ───────────

/// Farbpunkt einer Stimme (gestreift ab Farbplatz 17, Hände abgestuft, blass, wenn
/// ausgeblendet).
pub(super) fn voice_dot(look: st::VoiceLook, visible: bool) -> El {
    let alpha = if visible { 1.0 } else { st::HIDDEN_DOT_ALPHA };
    let mut dot = el()
        .size(st::VOICE_DOT, st::VOICE_DOT)
        .radius(3.0)
        .fill(rgba(st::look_rgb(look), alpha));
    if st::is_striped(look.slot) {
        dot = dot.child(stripes(st::VOICE_DOT, st::VOICE_DOT).absolute(0.0, 0.0));
    }
    dot
}

/// Ein Segment: Schlüssel, Beschriftung, gewählt, Aktion (mit dem Index `arg`).
pub(super) struct Segment {
    pub key: &'static str,
    pub label: &'static str,
    pub selected: bool,
    pub action: fn(&mut State, usize),
    pub arg: usize,
}

/// Segment-Control (Rolle `radiogroup`).
pub(super) fn segments(key: &str, label: &str, items: Vec<Segment>) -> El {
    let mut group = row()
        .key(key)
        .role("radiogroup")
        .label(label)
        .h(st::SEGMENT_H)
        .padding(2.0)
        .gap(2.0)
        .radius(st::RADIUS_CONTROL)
        .fill(rgb(st::BG))
        .border(1.0, rgb(st::CONTROL_BORDER));
    for Segment {
        key,
        label,
        selected,
        action,
        arg,
    } in items
    {
        let mut seg = el()
            .key(key)
            .role("radio")
            .label(label)
            .checked(selected)
            .focusable(true)
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .radius(st::RADIUS_SEGMENT)
            .center()
            .hover(rgba(st::WHITE, st::HOVER_ALPHA))
            .on_press(move |s: &mut State| action(s, arg))
            .child(
                text(label)
                    .font(st::BODY_MEDIUM)
                    .color(rgb(if selected { st::TEXT } else { st::TEXT_2 }))
                    .truncate(),
            );
        if selected {
            seg = seg.fill(rgb(st::SURFACE_2));
        }
        group = group.child(seg);
    }
    group
}

/// Kleiner Text-Button (Trennpunkt −/+, „Auto“), mit Tooltip im Hinweis-Stil.
pub(super) fn text_button(s: &State, key: &str, label: &str, hint: Hint, caption: &str) -> El {
    let btn = el()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .min_w(st::HAND_BTN)
        .h(st::HAND_BTN)
        .px(6.0)
        .radius(st::RADIUS_SEGMENT)
        .center()
        .fill(rgb(st::SURFACE_2))
        .hover(rgba(st::WHITE, st::HOVER_ALPHA))
        .child(text(caption).font(st::BODY_MEDIUM).color(rgb(st::TEXT_2)));
    hinted(btn, s, key, hint)
}

/// Kontext-Satz unter dem Übemodus (Spezifikation Abschnitt 2), mit `**fett**`.
pub fn practice_context(mode: HandMode, waiting: bool) -> String {
    let (first, wait) = match mode {
        HandMode::Right => (
            "Du spielst die **rechte Hand**. Die linke spielt myPiano leise mit.",
            "Im Warte-Modus wartet es nur auf rechts.",
        ),
        HandMode::Left => (
            "Du spielst die **linke Hand**. Die rechte spielt myPiano leise mit.",
            "Im Warte-Modus wartet es nur auf links.",
        ),
        HandMode::Both => (
            "Du spielst **beide Hände**. myPiano spielt nur die Begleitung.",
            "Im Warte-Modus wartet es auf beide Hände.",
        ),
    };
    if waiting {
        format!("{first} {wait}")
    } else {
        first.to_owned()
    }
}

/// Inhalt der „i“-Boxen (Spezifikation Abschnitt 2).
pub fn info_hint(topic: InfoTopic) -> Hint {
    match topic {
        InfoTopic::Practice => Hint::new(
            "Übemodus",
            "Wähle, welche Hand du spielst. Die andere Hand spielt myPiano mit und zeigt sie \
             blass an.",
        ),
        InfoTopic::Split => Hint::new(
            "Trennpunkt",
            "Bei „Auto“ teilt myPiano die Noten nach Lage und Handspanne auf. Landen Noten in \
             der falschen Hand, verschieb die Grenze mit − / + (mit Loop nur dort) oder klick \
             bei Pause auf die Note. Gilt nur für diesen Song.",
        ),
        InfoTopic::Aids => Hint::new(
            "Übe-Hilfen",
            "Der Vorzähler klickt einen oder zwei Takte vor dem Start (Taste V), auf Wunsch vor \
             jedem Loop-Durchlauf. Tempo steigern macht jeden Loop-Durchlauf etwas schneller, \
             bis das Ziel erreicht ist. Beides gilt nur für diesen Song.",
        ),
    }
}

/// „i“-Knopf (22 pt, rund): öffnet die Info-Box darunter, erneuter Klick oder Esc schließt.
pub(super) fn info_button(s: &State, topic: InfoTopic) -> El {
    let open = s.info == Some(topic);
    let (key, label) = match topic {
        InfoTopic::Practice => ("info-practice", "Was bedeutet Üben?"),
        InfoTopic::Split => ("info-split", "Was ist der Trennpunkt?"),
        InfoTopic::Aids => ("info-aids", "Was sind Übe-Hilfen?"),
    };
    let (fill, border, color) = if open {
        (st::ACCENT_SURFACE, st::ACCENT, st::ACCENT_TEXT)
    } else {
        (st::SURFACE, st::HINT_BORDER, st::HINT_TEXT)
    };
    el().key(key)
        .role("button")
        .label(label)
        .checked(open)
        .focusable(true)
        .size(st::INFO_BTN, st::INFO_BTN)
        .radius(st::INFO_BTN / 2.0)
        .center()
        .fill(rgb(fill))
        .border(1.0, rgb(border))
        .hover(rgba(st::WHITE, st::HOVER_ALPHA))
        .on_press(move |s: &mut State| s.toggle_info(topic))
        .child(text("i").font(st::ROLE_TAG).color(rgb(color)))
}

/// Die geöffnete Info-Box (gleicher Stil wie ein Tooltip, aber in der Spalte und volle Breite).
pub(super) fn info_box(topic: InfoTopic) -> El {
    let key = match topic {
        InfoTopic::Practice => "info-practice-box",
        InfoTopic::Split => "info-split-box",
        InfoTopic::Aids => "info-aids-box",
    };
    hint_box(key, &info_hint(topic)).w_full()
}

/// Üben (nur mit Händen): Übemodus als Segment-Control mit „i“ und Kontext-Satz, bei einer
/// geteilten Klavierstimme darunter der Trennpunkt (−/+, „Auto“, „i“).
pub(super) fn hand_panel(s: &State) -> Option<El> {
    let hands = s.song.hands?;
    let modes = HandMode::ALL
        .iter()
        .enumerate()
        .map(|(i, &mode)| {
            let pick: fn(&mut State, usize) = |s, i| s.set_hand_mode(HandMode::ALL[i]);
            Segment {
                key: mode.key(),
                label: mode.label(),
                selected: mode == s.hand_mode,
                action: pick,
                arg: i,
            }
        })
        .collect();
    let heading = row()
        .w_full()
        .items_center()
        .child(
            text("Üben")
                .font(st::SMALL)
                .color(rgb(st::TEXT_3))
                .grow(1.0),
        )
        .child(info_button(s, InfoTopic::Practice));
    let mut panel = col().key("hands").mx(16.0).mt(14.0).gap(6.0).child(heading);
    if s.info == Some(InfoTopic::Practice) {
        panel = panel.child(info_box(InfoTopic::Practice));
    }
    panel = panel
        .child(segments("hand-modes", "Übemodus", modes))
        .child(
            col()
                .key("practice-context")
                .role("text")
                .label(plain_text(&practice_context(s.hand_mode, s.wait_active())))
                .w_full()
                .px(12.0)
                .py(10.0)
                .radius(st::RADIUS_CONTROL)
                .fill(rgb(st::CONTEXT_BG))
                .child(emphasized(
                    &practice_context(s.hand_mode, s.wait_active()),
                    st::HINT_BODY,
                    st::TEXT_2,
                    st::TEXT,
                )),
        );
    if hands.adjustable() {
        // Im Loop der Wert für seine Takte (Schritt 18).
        let split = s.hand_split();
        let value = split.map_or_else(|| "Auto".to_string(), note_label);
        let value_hint = match split {
            Some(k) => Hint::new(
                format!("Ab {} spielt die rechte Hand", note_label(k)),
                "Darunter spielt die linke. „Auto“ trennt wieder automatisch.",
            ),
            None => Hint::new(
                "Automatisch getrennt",
                "Mit − / + legst du die Grenze selbst fest.",
            ),
        };
        let at_min = split == Some(crate::app::HAND_SPLIT_MIN);
        let at_max = split == Some(crate::app::HAND_SPLIT_MAX);
        let down = if at_min {
            text_button(
                s,
                "hand-split-down",
                "Trennpunkt tiefer",
                Hint::new(
                    "Tiefster Trennpunkt erreicht",
                    "Tiefer als A0 geht nicht. Mit + oder „Auto“ zurück.",
                ),
                "−",
            )
            .disabled(true)
            .opacity(0.6)
        } else {
            text_button(
                s,
                "hand-split-down",
                "Trennpunkt tiefer",
                Hint::short("Trennpunkt einen Halbton tiefer"),
                "−",
            )
            .on_press(|s: &mut State| s.nudge_hand_split(-1))
        };
        let up = if at_max {
            text_button(
                s,
                "hand-split-up",
                "Trennpunkt höher",
                Hint::new(
                    "Höchster Trennpunkt erreicht",
                    "Höher als C8 geht nicht. Mit − oder „Auto“ zurück.",
                ),
                "+",
            )
            .disabled(true)
            .opacity(0.6)
        } else {
            text_button(
                s,
                "hand-split-up",
                "Trennpunkt höher",
                Hint::short("Trennpunkt einen Halbton höher"),
                "+",
            )
            .on_press(|s: &mut State| s.nudge_hand_split(1))
        };
        let value_el = el()
            .key("hand-split-value")
            .role("text")
            .label(value.as_str())
            .min_w(40.0)
            .center()
            .child(
                text(value.as_str())
                    .font(st::BODY_MEDIUM)
                    .color(rgb(st::TEXT)),
            );
        let mut line = row()
            .key("hand-split")
            .w_full()
            .h(st::HAND_BTN)
            .gap(4.0)
            .items_center()
            .child(
                text("Trennpunkt")
                    .font(st::SMALL)
                    .color(rgb(st::TEXT_3))
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(down)
            .child(hinted(value_el, s, "hand-split-value", value_hint))
            .child(up);
        if split.is_some() {
            line = line.child(
                text_button(
                    s,
                    "hand-split-auto",
                    "Trennpunkt automatisch",
                    Hint::short("Wieder automatisch trennen"),
                    "Auto",
                )
                .on_press(|s: &mut State| s.set_hand_split(None)),
            );
        }
        panel = panel.child(line.child(info_button(s, InfoTopic::Split).ml(4.0)));
        if let Some(scope) = split_scope_line(s) {
            panel = panel.child(scope);
        }
        if s.info == Some(InfoTopic::Split) {
            panel = panel.child(info_box(InfoTopic::Split));
        }
    }
    Some(panel)
}

/// Wofür der Trennpunkt gilt (Schritt 18): im Loop „gilt für T. X–Y“ und, wenn es dort eine
/// Korrektur gibt, „Zurücksetzen“; ohne Loop nur, wenn es Abschnitte mit eigenem Punkt gibt.
fn split_scope_line(s: &State) -> Option<El> {
    let sections = s.song.hand_edits.sections.len();
    let (caption, hint) = match s.split_scope() {
        SplitScope::Section { bars: (a, b), .. } => (
            if a == b {
                format!("gilt für T. {a}")
            } else {
                format!("gilt für T. {a}–{b}")
            },
            Hint::new(
                "Trennpunkt nur für den Loop",
                "− / + ändern nur diese Takte. Ohne Loop gilt der Trennpunkt für den ganzen Song.",
            ),
        ),
        SplitScope::Global if sections > 0 => (
            format!(
                "gilt für den ganzen Song außer {sections} {}",
                if sections == 1 {
                    "Abschnitt"
                } else {
                    "Abschnitten"
                }
            ),
            Hint::new(
                "Abschnitte mit eigenem Trennpunkt",
                "Sie sind auf der Fortschrittsleiste markiert. Setz dort einen Loop, um sie zu ändern.",
            ),
        ),
        SplitScope::Global => return None,
    };
    let label = el()
        .key("hand-split-scope")
        .role("text")
        .label(caption.as_str())
        .grow(1.0)
        .min_w(0.0)
        .child(
            text(caption.as_str())
                .font(st::SMALL)
                .color(rgb(st::TEXT_3))
                .truncate(),
        );
    let mut line = row()
        .w_full()
        .h(st::HAND_BTN)
        .gap(4.0)
        .items_center()
        .child(hinted(label, s, "hand-split-scope", hint));
    if s.section_edited() {
        line = line.child(
            text_button(
                s,
                "hand-split-reset",
                "Trennpunkt für den Loop zurücksetzen",
                Hint::new(
                    "Abschnitt zurücksetzen",
                    "Die Noten im Loop folgen wieder dem Trennpunkt des Songs, auch einzeln \
                     geänderte.",
                ),
                "Zurücksetzen",
            )
            .on_press(|s: &mut State| s.reset_section_split()),
        );
    }
    Some(line)
}

/// Rolle einer Stimme im Übemodus: „DU“ an der geübten Hand, „APP“ an der mitgespielten;
/// bei „Beide“ beide Hände „DU“. Stimmen ohne Hand: keine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    You,
    App,
}

pub fn role_of(mode: HandMode, voice: &crate::song::Voice) -> Option<Role> {
    let hand = voice.hand?;
    Some(match mode.hand() {
        Some(h) if h != hand => Role::App,
        _ => Role::You,
    })
}

fn role_tag(i: usize, role: Role, look: st::VoiceLook) -> El {
    let tag = el()
        .key(format!("role-{i}"))
        .role("text")
        .px(5.0)
        .py(2.0)
        .radius(st::ROLE_TAG_RADIUS);
    match role {
        Role::You => tag
            .label("DU")
            .fill(rgb(st::role_tag_rgb(look)))
            .child(text("DU").font(st::ROLE_TAG).color(rgb(st::ROLE_TAG_DARK))),
        Role::App => tag
            .label("APP")
            .border(1.0, rgb(st::HINT_BORDER))
            .child(text("APP").font(st::ROLE_TAG).color(rgb(st::HINT_TEXT))),
    }
}

/// Seitenleiste: Kopf mit Zählern, Presets als Segment-Control, scrollende Stimmenliste mit
/// Farbpunkt, Name („…“ + Tooltip), Notenanzahl und Icon-Schaltern Sehen/Hören.
pub(super) fn voice_panel(s: &State, m: &Metrics) -> El {
    let shown = s.mix.iter().filter(|x| x.visible).count();
    let heard = s.mix.iter().filter(|x| x.sounds()).count();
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

    let presets = segments(
        "presets",
        "Vorauswahl",
        Preset::ALL
            .iter()
            .enumerate()
            .map(|(i, &preset)| {
                let pick: fn(&mut State, usize) = |s, i| s.apply_preset(Preset::ALL[i]);
                // Lautstärken zählen nicht: ein verschobener Regler wählt das Preset nicht ab.
                let selected = preset
                    .mix(&s.song.voices)
                    .iter()
                    .map(|m| m.choice())
                    .eq(s.mix.iter().map(|m| m.choice()));
                Segment {
                    key: preset.key(),
                    label: preset.label(),
                    selected,
                    action: pick,
                    arg: i,
                }
            })
            .collect(),
    )
    .mx(16.0);
    let looks = voice_looks(&s.song, HandMode::Both);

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
            .child(voice_dot(looks[i], mix.visible))
            .child(names);
        if let Some(role) = role_of(s.hand_mode, voice) {
            line = line.child(role_tag(i, role, looks[i]));
        }
        let line = line.child(
            icon_toggle(
                s,
                format!("see-{i}"),
                format!("{} sehen", voice.name),
                mix.visible,
                (&icons::EYE, &icons::EYE_OFF),
                st::TEXT,
            )
            .on_press(move |s: &mut State| s.toggle_visible(i)),
        );
        // Lautsprecher und Regler eng beieinander (eine Gruppe). Der Regler erscheint nur in
        // der Zeile unter der Maus (die Namen bleiben sonst voll lesbar); sonst steht neben dem
        // Lautsprecher klein der Wert, wenn er nicht 100 % ist.
        let mut sound = row().items_center().gap(2.0).child(
            icon_toggle(
                s,
                format!("hear-{i}"),
                format!("{} hören", voice.name),
                mix.sounds(),
                (&icons::SPEAKER, &icons::SPEAKER_OFF),
                st::TEXT_2,
            )
            .on_press(move |s: &mut State| s.toggle_audible(i)),
        );
        if s.voice_hover == Some(i) {
            sound = sound.child(volume_slider(s, i, voice.name.as_str(), mix));
        } else if let Some(value) = volume_text(mix) {
            sound = sound.child(
                text(value)
                    .key(format!("volume-value-{i}"))
                    .font(st::NUMBERS_SMALL)
                    .color(rgb(st::TEXT_3)),
            );
        }
        let line = line.child(sound);
        let line = line.on_hover_change(move |s: &mut State, inside, _| s.hover_voice(i, inside));
        let line = if mix.visible {
            line.fill(rgb(st::SURFACE_2))
        } else {
            line
        };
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
        if let Some(hands) = hand_panel(s) {
            panel = panel.child(hands);
        }
        panel = panel.child(super::aids::aids_panel(s));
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

/// Wert neben dem Lautsprecher, wenn der Regler nicht zu sehen ist: nur bei hörbaren Stimmen,
/// die nicht mit 100 % spielen (stumm zeigt schon das Symbol).
pub fn volume_text(mix: crate::song::mix::VoiceMix) -> Option<String> {
    (mix.audible && mix.volume_pct != crate::song::mix::VoiceMix::FULL_PCT)
        .then(|| format!("{} %", mix.volume_pct))
}

/// Lautstärke-Regler einer Stimme (0–100 %, Schritte von 5 %). Stumm: blass, der gemerkte
/// Wert bleibt stehen.
fn volume_slider(s: &State, i: usize, name: &str, mix: crate::song::mix::VoiceMix) -> El {
    let mut kit = rune_kit::Kit::neutral(true);
    kit.c.bg_accent = rgb(st::ACCENT);
    let pct = f32::from(mix.volume_pct);
    let key = format!("volume-{i}");
    let slider = rune_kit::Slider::new(key.clone(), pct)
        .range(0.0..=100.0)
        .step(5.0)
        .label(format!("{name} Lautstärke"))
        .hide_label()
        .value_text(format!("{} %", mix.volume_pct))
        .width(st::VOICE_VOLUME_W)
        .on_change(move |s: &mut State, v, _| s.set_voice_volume(i, v))
        .build(&kit);
    let slider = if mix.audible {
        slider
    } else {
        slider.opacity(0.45)
    };
    let hint = if mix.audible {
        Hint::short(format!("Lautstärke {} %", mix.volume_pct))
    } else {
        Hint::new(
            format!("Stumm (Regler auf {} %)", mix.volume_pct),
            "Klick auf den Lautsprecher oder zieh den Regler, um die Stimme wieder zu hören.",
        )
    };
    hinted(slider, s, &key, hint)
}

/// Eingeklappte Seitenleiste: Aufklapp-Button und die Farbpunkte der sichtbaren Stimmen
/// (Tooltip mit Name).
pub(super) fn voice_rail(s: &State, m: &Metrics) -> El {
    let window_w = m.window_w;
    let looks = voice_looks(&s.song, HandMode::Both);
    let mut dots = col().w_full().items_center().gap(4.0);
    for (i, voice) in s.song.voices.iter().enumerate() {
        if !s.mix[i].visible {
            continue;
        }
        let key = format!("rail-dot-{i}");
        let dot = el()
            .key(key.as_str())
            .role("image")
            .label(voice.name.as_str())
            .size(28.0, 24.0)
            .center()
            .child(voice_dot(looks[i], true));
        dots = dots.child(hinted(dot, s, &key, Hint::short(voice.name.as_str())));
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
                s,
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
