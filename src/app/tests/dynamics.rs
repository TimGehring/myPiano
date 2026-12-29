//! Dynamik und Pedal in der Roll (Menü „Aa“, `docs/design/dynamics.md`).

use super::*;

const DYNAMICS_SONG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test-dynamics.mid");

fn keys_with(rt: &Runtime<State>, prefix: &str) -> usize {
    rt.elements()
        .into_iter()
        .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with(prefix)))
        .count()
}

/// Mit Dynamik und Pedal: Balken mit Stufen, Pedal-Spur am rechten Rand, „Ped.“ über der
/// Klaviatur. Beide Schalter im Menü „Aa“ nehmen es weg, werden global gespeichert und gelten
/// nach dem Neustart.
#[test]
fn dynamics_and_pedal_switch_in_the_aa_menu_and_are_saved() {
    let dir = TempDir::new("dynamics");
    let song = copy_song(&dir, DYNAMICS_SONG, "dyn.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    change(&mut rt, |s| s.seek(4.0));
    assert!(rt.state.notes.iter().any(|n| n.level == Some(0)));
    assert!(rt.state.notes.iter().any(|n| n.level == Some(4)));
    assert!(keys_with(&rt, "pedal-") >= 2, "Spur mit Nachtreten");
    let lane = rect(&rt, "pedal-0");
    let roll = rect(&rt, "roll");
    assert!(
        roll[0] + roll[2] - (lane[0] + lane[2]) <= style::PEDAL_LANE_INSET + 0.5,
        "am rechten Rand"
    );
    assert!(rt.find("pedal-mark").is_some());

    click(&mut rt, "view-menu");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    let t = &crate::i18n::DE.menus;
    for (id, title) in [("dynamics", t.dynamics), ("pedal", t.pedal)] {
        let item = menu.find(id).unwrap();
        assert!(item.is_checked() && item.is_enabled(), "{id}");
        assert_eq!(item.title(), title);
    }
    rt.resolve_popup(Some("dynamics")).unwrap();
    rt.frame(0.0);
    assert!(rt.state.notes.iter().all(|n| n.level.is_none()));
    click(&mut rt, "view-menu");
    rt.resolve_popup(Some("pedal")).unwrap();
    rt.frame(0.0);
    assert_eq!(keys_with(&rt, "pedal"), 0, "weder Spur noch Zeichen");

    let rt = restart(rt, &dir);
    let saved = saved_text(&dir);
    assert!(saved.contains(r#""dynamics": false"#) && saved.contains(r#""pedal": false"#));
    assert!(!rt.state.show_dynamics && !rt.state.show_pedal);
}

/// Datei ohne Dynamik und Pedal (`test.mid`): nichts davon in der Roll, das Menü sagt warum.
#[test]
fn a_flat_file_shows_neither_and_the_menu_says_why() {
    let mut rt = runtime();
    assert!(rt.state.dynamics_flat && !rt.state.has_pedal);
    assert!(rt.state.notes.iter().all(|n| n.level.is_none()));
    assert_eq!(keys_with(&rt, "pedal"), 0);
    click(&mut rt, "view-menu");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    let t = &crate::i18n::DE.menus;
    assert_eq!(menu.find("dynamics").unwrap().title(), t.dynamics_flat);
    assert_eq!(menu.find("pedal").unwrap().title(), t.pedal_none);
    assert!(menu.find("dynamics").unwrap().is_checked(), "Wahl bleibt");
}

/// Das Zeichen „Ped.“ folgt der Position (Live-Wert, ohne View): getreten 1, Halbpedal 0,5,
/// beim Nachtreten am Taktstrich kurz 0,
/// ohne Pedal 0. Beim Abspielen über Pedal-Wechsel baut die View nie neu.
#[test]
fn the_pedal_mark_follows_the_position_without_rebuilding_the_view() {
    let dir = TempDir::new("dynamics-play");
    let song = copy_song(&dir, DYNAMICS_SONG, "dyn.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    for (pos, opacity) in [(4.5, 1.0), (4.01, 0.0), (17.0, 0.0), (31.5, 0.5)] {
        change(&mut rt, move |s| s.seek(pos));
        assert_eq!(rt.state.live.pedal.get(), opacity, "bei {pos} s");
    }
    change(&mut rt, |s| s.seek(5.5));
    rt.state.toggle_play();
    rt.frame(1.0 / 60.0);
    frames_without_rebuild(&mut rt, 60, 1.0 / 60.0);
    assert_eq!(rt.state.live.pedal.get(), 1.0, "bei 6,5 s wieder getreten");
}
