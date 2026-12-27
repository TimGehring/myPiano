//! Tastenkürzel-Übersicht (Spezifikation Abschnitt 4): Modal über dem abgedunkelten Fenster,
//! zwei Spalten mit Gruppen. Erzeugt aus [`crate::SHORTCUTS`], derselben Tabelle, nach der
//! `on_key`/`on_key_capture` die Tasten auflösen.

use super::welcome::keycap;
use super::*;
use crate::i18n::Texts;
use crate::{Cap, Group, SHORTCUTS, Shortcut};

/// Beschriftung der Tastenkappen einer Zeile („A“, „Leertaste“, „⌘ O“).
pub fn shortcut_caps(t: &Texts, shortcut: &Shortcut) -> String {
    shortcut
        .caps
        .iter()
        .map(|&cap| match cap {
            Cap::Plain(cap) => cap,
            Cap::Space => t.shortcuts.space,
            Cap::Open => t.platform.open_cap,
        })
        .collect::<Vec<_>>()
        .join("  ")
}

/// Zeilen einer Gruppe: (Tastenkappen, Beschreibung).
pub fn shortcut_rows(t: &Texts, group: Group) -> Vec<(String, &'static str)> {
    SHORTCUTS
        .iter()
        .filter(|s| s.group == group)
        .map(|s| (shortcut_caps(t, s), (t.shortcuts.what)(s.action)))
        .collect()
}

fn group_block(t: &Texts, group: Group) -> El {
    let mut block = col()
        .key(format!("shortcut-group-{group:?}"))
        .gap(8.0)
        .child(
            text((t.shortcuts.group)(group).to_uppercase())
                .font(st::GROUP_HEADING)
                .color(rgb(st::TEXT_3)),
        );
    for (i, (caps, what)) in shortcut_rows(t, group).into_iter().enumerate() {
        block = block.child(
            row()
                .key(format!("shortcut-{group:?}-{i}"))
                .h(30.0)
                .gap(12.0)
                .items_center()
                .child(keycap(&caps))
                .child(text(what).font(st::BODY).color(rgb(st::HINT_TEXT))),
        );
    }
    block
}

/// Die Übersicht über dem ganzen Fenster. Klick daneben, Esc oder ? schließt sie.
pub(super) fn shortcuts_overlay(s: &State, (w, h): (f32, f32)) -> El {
    let t = s.texts();
    // Gruppen zeilenweise auf zwei Spalten verteilt (Wiedergabe | Üben, Datei | Hilfe).
    let mut left = col().grow(1.0).min_w(0.0).gap(24.0);
    let mut right = col().grow(1.0).min_w(0.0).gap(24.0);
    for (i, group) in Group::ALL.into_iter().enumerate() {
        if i % 2 == 0 {
            left = left.child(group_block(t, group));
        } else {
            right = right.child(group_block(t, group));
        }
    }
    let card = col()
        .key("shortcuts")
        .role("dialog")
        .label(t.shortcuts.title)
        .w(st::SHORTCUTS_W.min(w - 32.0))
        .px(32.0)
        .py(28.0)
        .gap(20.0)
        .radius(st::SHORTCUTS_RADIUS)
        .fill(rgb(st::SHORTCUTS_BG))
        .border(1.0, rgb(st::CONTROL_BORDER))
        .shadow(20.0, 60.0, rgba(st::BLACK, 0.5))
        .modal(true, |s: &mut State| s.shortcuts_open = false)
        .child(
            row()
                .w_full()
                .items_center()
                .child(
                    text(t.shortcuts.title)
                        .font(st::DIALOG_TITLE)
                        .color(rgb(st::TEXT))
                        .grow(1.0),
                )
                .child(
                    text(t.shortcuts.close_hint)
                        .font(st::SMALL)
                        .color(rgb(st::TEXT_3)),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(40.0)
                .items_start()
                .child(left)
                .child(right),
        );
    el().key("shortcuts-scrim")
        .absolute(0.0, 0.0)
        .size(w, h)
        .center()
        .fill(rgba(st::SCRIM, st::SCRIM_ALPHA))
        .child(card)
}
