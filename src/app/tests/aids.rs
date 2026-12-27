//! Übe-Hilfen (Schritt 15): Vorzähler und Tempo steigern im `State`, mit virtueller Uhr.
//! test.mid: 4/4, bis 4 s 120 BPM (ein Takt = 2 s), danach 60 BPM (ein Takt = 4 s).

use super::*;

use crate::aids::{RampSettings, RampStatus};

fn ramp_on() -> RampSettings {
    RampSettings {
        on: true,
        ..RampSettings::default()
    }
}

/// Spielt `seconds` Echtzeit in Frames zu 1/60 s.
fn play_for(rt: &mut Runtime<State>, seconds: f64) {
    for _ in 0..(seconds * 60.0).round() as usize {
        rt.frame(1.0 / 60.0);
    }
}

fn context(rt: &Runtime<State>) -> String {
    element(rt, "aids-context").label.unwrap_or_default()
}

/// Der Satz zu „Tempo steigern“, wie ihn die Bedienungshilfe liest (ohne Sternchen).
fn ramp_text(status: RampStatus) -> String {
    ui::hint::plain_text(&(crate::i18n::DE.aids.ramp_status)(status))
}

/// Play mit Vorzähler: ein Takt vor der Startstelle, am Songanfang negativ (Zeit „−0:02“),
/// danach läuft es normal weiter. Pause im Vorlauf: zurück an die Startstelle.
#[test]
fn play_counts_in_before_the_start_point() {
    let mut rt = runtime();
    change(&mut rt, |s| s.set_count_in_bars(1));
    change(&mut rt, |s| s.toggle_play());
    assert_eq!(rt.state.clock.position(), -2.0);
    assert_eq!(&*rt.state.live.time.get(), "−0:02");
    play_for(&mut rt, 1.0);
    assert!((rt.state.clock.position() + 1.0).abs() < 0.02);
    assert_eq!(
        rt.state.live.progress_offset.get()[0],
        0.0,
        "Fortschritt bleibt bei 0"
    );
    change(&mut rt, |s| s.toggle_play());
    assert_eq!(
        rt.state.clock.position(),
        0.0,
        "Pause im Vorlauf: Startstelle"
    );
    // Bei 2 s (120 BPM), 2 Takte: 4 s davor.
    change(&mut rt, |s| {
        s.seek(2.0);
        s.set_count_in_bars(2);
        s.toggle_play();
    });
    assert_eq!(rt.state.clock.position(), -2.0);
    play_for(&mut rt, 5.0);
    assert!((rt.state.clock.position() - 3.0).abs() < 0.02);
    // Nach dem Tempowechsel (60 BPM ab 4 s): ein Takt dauert 4 s; bei 50 % in Echtzeit 8 s.
    change(&mut rt, |s| {
        s.toggle_play();
        s.seek(10.0);
        s.set_count_in_bars(1);
        s.set_speed_pct(50.0);
        s.toggle_play();
    });
    assert_eq!(rt.state.clock.position(), 6.0);
    play_for(&mut rt, 8.0);
    assert!((rt.state.clock.position() - 10.0).abs() < 0.02);
}

/// Taste V schaltet den Vorzähler aus und wieder an (mit der zuletzt gewählten Taktzahl) und
/// steht in der Übersicht.
#[test]
fn key_v_toggles_the_count_in() {
    let mut rt = runtime();
    letter(&mut rt, "v");
    assert_eq!(rt.state.aids.count_in.bars, 1);
    letter(&mut rt, "v");
    assert_eq!(rt.state.aids.count_in.bars, 0);
    click(&mut rt, "count-in-2");
    assert_eq!(rt.state.aids.count_in.bars, 2);
    letter(&mut rt, "v");
    letter(&mut rt, "v");
    assert_eq!(rt.state.aids.count_in.bars, 2, "merkt sich 2 Takte");
    assert!(
        ui::shortcut_rows(&crate::i18n::DE, Group::Practice)
            .iter()
            .any(|(caps, what)| caps == "V" && what.contains(crate::i18n::DE.aids.count_in))
    );
}

/// Loop 2–4 s mit „vor jedem Loop-Durchlauf“: Die Uhr bricht auf 0 s um (ein Takt vor A),
/// jeder Durchlauf dauert 4 s und zählt. Bei A = 4 s gilt das langsamere Tempo dahinter.
#[test]
fn a_count_in_before_every_loop_pass() {
    let mut rt = runtime();
    change(&mut rt, |s| {
        s.seek(2.0);
        s.set_loop(LoopSpan::new(2.0, 4.0), true);
        s.set_count_in_bars(1);
    });
    assert!(rt.find("count-in-each").is_some());
    click(&mut rt, "count-in-each");
    assert!(rt.state.aids.count_in.each_pass);
    let l = rt.state.clock.loop_span().unwrap();
    assert_eq!((l.start, l.wrap_start(), l.end), (2.0, 0.0, 4.0));
    assert_eq!(rt.state.loop_range, LoopSpan::new(2.0, 4.0), "A–B bleibt");
    change(&mut rt, |s| s.toggle_play());
    assert_eq!(rt.state.clock.position(), 0.0);
    play_for(&mut rt, 4.5);
    assert!((rt.state.clock.position() - 0.5).abs() < 0.02);
    assert_eq!(rt.state.clock.loop_passes(), 1);
    play_for(&mut rt, 4.0);
    assert_eq!(rt.state.clock.loop_passes(), 2);
    // Ausgeschaltet: Umbruch wieder auf A.
    click(&mut rt, "count-in-each");
    assert_eq!(rt.state.clock.loop_span().unwrap().wrap_start(), 2.0);
    // Loop 4–8 s (60 BPM): ein Takt Vorlauf = 4 s, Umbruch auf 0.
    click(&mut rt, "count-in-each");
    change(&mut rt, |s| s.set_loop(LoopSpan::new(4.0, 8.0), true));
    assert_eq!(rt.state.clock.loop_span().unwrap().wrap_start(), 0.0);
}

/// Tempo steigern: Start 60 %, nach jedem Durchlauf + 5 %, Anzeige „Durchlauf N“, am Ziel
/// „Zieltempo erreicht“.
#[test]
fn tempo_rises_after_each_loop_pass_until_the_target() {
    let mut rt = runtime();
    change(&mut rt, |s| {
        s.seek(4.0);
        s.set_loop(LoopSpan::new(4.0, 6.0), true);
    });
    assert!(!element(&rt, "ramp").disabled);
    click(&mut rt, "ramp");
    assert_eq!(rt.state.speed_pct, 60.0);
    assert!(
        context(&rt).contains(&ramp_text(RampStatus::Running {
            pass: 1,
            pct: 60.0,
            target: 100
        })),
        "{}",
        context(&rt)
    );
    change(&mut rt, |s| {
        s.set_ramp(RampSettings {
            target_pct: 70,
            ..s.aids.ramp.settings
        })
    });
    change(&mut rt, |s| s.toggle_play());
    // 2 s Loop bei 60 % = 3,33 s.
    play_for(&mut rt, 3.4);
    assert_eq!(rt.state.speed_pct, 65.0);
    assert!(
        context(&rt).contains(&ramp_text(RampStatus::Running {
            pass: 2,
            pct: 65.0,
            target: 70
        })),
        "{}",
        context(&rt)
    );
    play_for(&mut rt, 3.1);
    assert_eq!(rt.state.speed_pct, 70.0);
    assert!(
        context(&rt).contains("Zieltempo erreicht"),
        "{}",
        context(&rt)
    );
    play_for(&mut rt, 3.0);
    assert_eq!(rt.state.speed_pct, 70.0, "bleibt am Ziel");
}

/// „nur wenn fehlerfrei“: Ein Durchlauf mit falscher Note hält das Tempo, ein sauberer
/// steigert. Ohne Keyboard ist der Schalter aus.
#[test]
fn clean_only_needs_a_pass_without_wrong_notes() {
    let mut rt = runtime();
    assert!(
        rt.find("ramp-clean").is_none(),
        "nur bei eingeschaltetem Steigern"
    );
    change(&mut rt, |s| {
        s.seek(4.0);
        s.set_loop(LoopSpan::new(4.0, 6.0), true);
        s.set_ramp(RampSettings {
            clean_only: true,
            ..ramp_on()
        });
    });
    assert!(element(&rt, "ramp-clean").disabled, "ohne Keyboard");
    let mut keyboard = plug(&mut rt, &["Digital Piano"]);
    assert!(!element(&rt, "ramp-clean").disabled);
    change(&mut rt, |s| s.toggle_play());
    play_for(&mut rt, 1.0);
    // Eine Taste, die in test.mid zwischen 4 und 6 s nirgends beginnt.
    keyboard.down(30);
    keyboard.up(30);
    play_for(&mut rt, 2.4);
    assert_eq!(rt.state.aids.ramp.pass(), 2);
    assert_eq!(rt.state.speed_pct, 60.0, "falsche Note: Tempo bleibt");
    play_for(&mut rt, 3.4);
    assert_eq!(rt.state.aids.ramp.pass(), 3);
    assert_eq!(rt.state.speed_pct, 65.0, "sauberer Durchlauf: schneller");
}

/// Den Tempo-Regler von Hand bewegt: Steigern macht von dort weiter.
#[test]
fn moving_the_tempo_slider_becomes_the_current_value() {
    let mut rt = runtime();
    change(&mut rt, |s| {
        s.seek(4.0);
        s.set_loop(LoopSpan::new(4.0, 6.0), true);
        s.set_ramp(ramp_on());
        s.set_speed_pct(80.0);
        s.toggle_play();
    });
    assert_eq!(rt.state.aids.ramp.current_pct(), 80.0);
    play_for(&mut rt, 2.6);
    assert_eq!(rt.state.speed_pct, 85.0);
}

/// Ohne Loop ist „Tempo steigern“ ausgegraut, mit Tooltip; ist es an und der Loop geht aus,
/// sagt der Kontext-Satz, was fehlt.
#[test]
fn tempo_ramp_needs_a_loop() {
    let mut rt = runtime();
    assert!(element(&rt, "ramp").disabled);
    click(&mut rt, "ramp");
    assert!(!rt.state.aids.ramp.settings.on);
    change(&mut rt, |s| {
        s.set_loop(LoopSpan::new(4.0, 6.0), true);
        s.toggle_ramp();
        s.toggle_loop();
    });
    assert!(rt.state.aids.ramp.settings.on);
    assert!(!element(&rt, "ramp").disabled, "an bleibt abschaltbar");
    assert!(
        context(&rt).contains(&ui::hint::plain_text(
            crate::i18n::DE.aids.ramp_needs_loop_keys
        )),
        "{}",
        context(&rt)
    );
}

/// Beides pro Song in der Bibliothek, nach einem Neustart wieder da.
#[test]
fn practice_aids_are_saved_per_song() {
    let dir = TempDir::new("aids-persist");
    let song = copy_song(&dir, DEFAULT_SONG, "etude.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    change(&mut rt, |s| {
        s.set_count_in_bars(2);
        s.set_count_in_each_pass(true);
        s.set_ramp(RampSettings {
            start_pct: 50,
            step_pct: 10,
            clean_only: true,
            ..ramp_on()
        });
    });
    rt.frame(2.0);
    let text = saved_text(&dir);
    assert!(text.contains("\"count_in\""), "{text}");
    assert!(text.contains("\"tempo_ramp\""), "{text}");
    let mut rt = restart(rt, &dir);
    open(&mut rt, &song);
    assert_eq!(rt.state.aids.count_in.bars, 2);
    assert!(rt.state.aids.count_in.each_pass);
    let r = rt.state.aids.ramp.settings;
    assert_eq!(
        (r.on, r.start_pct, r.step_pct, r.clean_only),
        (true, 50, 10, true)
    );
    assert_eq!(rt.state.speed_pct, 50.0, "gespeichertes Tempo");
    // Anderer Song ohne Einträge: alles aus.
    let other = copy_song(&dir, FORMAT0_SONG, "other.mid");
    open(&mut rt, &other);
    assert!(!rt.state.aids.count_in.on());
    assert!(!rt.state.aids.ramp.settings.on);
}

/// Auch mit Vorzähler und Loop: während der Wiedergabe kein View-Rebuild, und der Vorzähler
/// bleibt im Ausschnitt des Loop-Anfangs (Loop 0–2 s liegt im ersten Abschnitt).
#[test]
fn count_in_playback_does_not_rebuild_the_view() {
    let mut rt = runtime();
    change(&mut rt, |s| {
        s.set_loop(LoopSpan::new(0.0, 2.0), true);
        s.set_count_in_bars(1);
        s.set_count_in_each_pass(true);
        s.toggle_play();
    });
    rt.frame(1.0 / 120.0);
    let changes = frames_without_rebuild(&mut rt, 120 * 6, 1.0 / 120.0);
    assert!(rt.state.clock.loop_passes() >= 1);
    assert_eq!(changes, 0, "Vorzähler und Loop bleiben im Abschnitt");
}
