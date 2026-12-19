//! Vorzähler in Sequencer, Transport und Uhren (Schritt 15).

use super::*;
use crate::playback::count_in::{CLICK_ACCENT_KEY, CLICK_CHANNEL, CLICK_KEY};
use crate::song::Beat;

/// 4/4 bei 120 BPM: ein Schlag 0,5 s, ein Takt 2 s.
fn grid() -> Vec<Beat> {
    Beat::regular(0.5, 4, 20.0)
}

/// Audiozeiten (s, auf 10 ms: Events kommen am Anfang ihres 64er-Blocks) der Klicks und ob
/// betont.
fn clicks(synth: &FakeSynth) -> Vec<(f64, bool)> {
    synth
        .log
        .iter()
        .filter_map(|&(at, e)| match e {
            MidiEvent::NoteOn {
                channel: CLICK_CHANNEL,
                key,
                ..
            } if key == CLICK_ACCENT_KEY || key == CLICK_KEY => Some((
                (at as f64 / SR * 100.0).round() / 100.0,
                key == CLICK_ACCENT_KEY,
            )),
            _ => None,
        })
        .collect()
}

/// NoteOns des Songs (ohne Klicks), Audiozeit und Taste.
fn song_ons(synth: &FakeSynth) -> Vec<(f64, u8)> {
    synth
        .log
        .iter()
        .filter_map(|&(at, e)| match e {
            MidiEvent::NoteOn { channel, key, .. } if channel != CLICK_CHANNEL => {
                Some(((at as f64 / SR * 100.0).round() / 100.0, key))
            }
            _ => None,
        })
        .collect()
}

/// Am Songanfang: Position ab −2 s, vier Klicks (Eins betont), dann die erste Note bei 0.
#[test]
fn count_in_at_the_song_start_runs_through_negative_positions() {
    let mut t = Transport::new(Sequencer::new(&song(&[(60, 0.0, 1.0, 0, 0)], &[])));
    let mut synth = FakeSynth::default();
    let c = CountIn::before(&grid(), 0.0, 1).unwrap();
    t.apply(Command::PlayCounted(c), &mut synth);
    assert_eq!(t.position(), -2.0);
    assert_eq!(t.linear(), -2.0);
    render_seconds(&mut t, &mut synth, 0.25);
    assert!((t.position() + 1.75).abs() < 1e-9, "{}", t.position());
    render_seconds(&mut t, &mut synth, 2.75);
    assert_eq!(
        clicks(&synth),
        [(0.0, true), (0.5, false), (1.0, false), (1.5, false)]
    );
    assert_eq!(song_ons(&synth), [(2.0, 60)]);
    assert!((t.position() - 1.0).abs() < 1e-9);
    // Jeder Klick wird vor dem nächsten losgelassen, der letzte am Ende des Vorlaufs.
    let offs = synth
        .log
        .iter()
        .filter(|(_, e)| matches!(e, MidiEvent::NoteOff { channel: 9, .. }))
        .count();
    assert_eq!(offs, 4);
}

/// Bei 50 % dauert der Vorlauf doppelt so lange (Song-Sekunden × Tempo).
#[test]
fn count_in_at_half_speed() {
    let mut t = Transport::new(Sequencer::new(&song(&[(60, 0.0, 1.0, 0, 0)], &[])));
    let mut synth = FakeSynth::default();
    t.apply(Command::SetSpeed(0.5), &mut synth);
    t.apply(
        Command::PlayCounted(CountIn::before(&grid(), 0.0, 1).unwrap()),
        &mut synth,
    );
    render_seconds(&mut t, &mut synth, 4.5);
    assert_eq!(
        clicks(&synth),
        [(0.0, true), (1.0, false), (2.0, false), (3.0, false)]
    );
    assert_eq!(song_ons(&synth), [(4.0, 60)]);
}

/// 3/4 und 6/8 klicken nach ihrem Raster; mit Tempowechsel im Tempo der Startstelle.
#[test]
fn count_in_follows_meter_and_tempo_of_the_start_point() {
    let render = |beats: &[Beat], at: f64| {
        let mut t = Transport::new(Sequencer::new(&song(&[(60, at, 1.0, 0, 0)], &[])));
        let mut synth = FakeSynth::default();
        t.apply(Command::Seek(at), &mut synth);
        t.apply(
            Command::PlayCounted(CountIn::before(beats, at, 1).unwrap()),
            &mut synth,
        );
        render_seconds(&mut t, &mut synth, 4.0);
        (clicks(&synth), song_ons(&synth))
    };
    let (c, n) = render(&Beat::regular(0.5, 3, 20.0), 3.0);
    assert_eq!(c, [(0.0, true), (0.5, false), (1.0, false)]);
    assert_eq!(n, [(1.5, 60)]);
    // 6/8: punktierte Viertel zu 0,6 s, zwei pro Takt.
    let (c, n) = render(&Beat::regular(0.6, 2, 20.0), 2.4);
    assert_eq!(c, [(0.0, true), (0.6, false)]);
    assert_eq!(n, [(1.2, 60)]);
    // Tempowechsel bei 4 s: davor 0,5 s, danach 1 s pro Schlag.
    let mut beats = Beat::regular(0.5, 4, 4.0);
    beats.pop();
    beats.extend((0..8).map(|i| Beat {
        time_s: 4.0 + f64::from(i),
        bar: 3 + i / 4,
        beat: i % 4 + 1,
        per_bar: 4,
    }));
    let (c, n) = render(&beats, 4.0);
    assert_eq!(c, [(0.0, true), (1.0, false), (2.0, false), (3.0, false)]);
    assert!(
        n.is_empty(),
        "die Note bei 4 s kommt erst nach dem Vorlauf: {n:?}"
    );
}

/// Im Vorlauf sind Song-Noten stumm (die Roll läuft trotzdem), Regler laufen weiter, und
/// was über sein Ende klingt, wird dort angeschlagen.
#[test]
fn song_notes_are_silent_in_the_count_in_and_held_ones_start_at_its_end() {
    let mut t = Transport::new(Sequencer::new(&song(
        &[
            (55, 1.0, 4.0, 0, 0), // klingt über die Startstelle 4 s
            (64, 3.0, 0.5, 0, 0), // nur im Vorlauf
            (67, 4.0, 0.5, 0, 0), // genau an der Startstelle
        ],
        &[(3.2, 0, ControlKind::Program(5))],
    )));
    let mut synth = FakeSynth::default();
    t.apply(Command::Seek(4.0), &mut synth);
    let mark = synth.log.len();
    t.apply(
        Command::PlayCounted(CountIn::before(&grid(), 4.0, 1).unwrap()),
        &mut synth,
    );
    render_seconds(&mut t, &mut synth, 2.5);
    let ons: Vec<u8> = events_since(&synth, mark)
        .into_iter()
        .filter_map(|e| match e {
            MidiEvent::NoteOn {
                channel: 0, key, ..
            } => Some(key),
            _ => None,
        })
        .collect();
    assert_eq!(
        ons,
        [55, 67],
        "E4 im Vorlauf stumm, G3 bei 4 s neu angeschlagen"
    );
    assert!(
        events_since(&synth, mark).contains(&program(0, 5)),
        "das Instrument wechselt auch im Vorlauf"
    );
    let first = synth.log[mark..]
        .iter()
        .find(|(_, e)| matches!(e, MidiEvent::NoteOn { channel: 0, .. }))
        .unwrap();
    assert!((first.0 as f64 / SR - 2.0).abs() < 0.01, "nach 2 s Vorlauf");
}

/// Loop 4–8 s mit Vorzähler vor jedem Durchlauf: Umbruch auf 2 s, jedes Mal vier Klicks,
/// und jeder Umbruch zählt.
#[test]
fn a_loop_with_count_in_counts_in_before_every_pass() {
    let l = LoopSpan::new(4.0, 8.0)
        .unwrap()
        .with_count_in(CountIn::before(&grid(), 4.0, 1));
    let mut t = Transport::new(Sequencer::new(&song(
        &[(60, 3.0, 0.5, 0, 0), (62, 4.0, 1.0, 0, 0)],
        &[],
    )));
    let mut synth = FakeSynth::default();
    t.apply(Command::Seek(4.0), &mut synth);
    t.apply(
        Command::SetLoop {
            span: Some(l),
            shown: 4.0,
        },
        &mut synth,
    );
    t.apply(
        Command::PlayCounted(CountIn::before(&grid(), 4.0, 1).unwrap()),
        &mut synth,
    );
    // Vorlauf 2 s + 3 Durchläufe zu je 6 s (2 s Vorlauf + 4 s Loop).
    render_seconds(&mut t, &mut synth, 2.0 + 3.0 * 6.0 - 0.1);
    let c = clicks(&synth);
    assert_eq!(c.len(), 16, "{c:?}");
    let accents: Vec<f64> = c.iter().filter(|k| k.1).map(|k| k.0).collect();
    assert_eq!(accents, [0.0, 6.0, 12.0, 18.0]);
    // Die Note im Vorlauf (3 s) bleibt immer stumm, die bei A kommt jedes Mal.
    let ons = song_ons(&synth);
    assert!(ons.iter().all(|&(_, k)| k == 62), "{ons:?}");
    assert_eq!(ons.len(), 3);
    assert_eq!(t.wraps(), 3);
    // Ohne „vor jedem Durchlauf“: nur der erste Vorlauf, Umbruch auf A.
    let mut t = Transport::new(Sequencer::new(&song(&[(62, 4.0, 1.0, 0, 0)], &[])));
    let mut synth = FakeSynth::default();
    t.apply(Command::Seek(4.0), &mut synth);
    t.apply(
        Command::SetLoop {
            span: LoopSpan::new(4.0, 8.0),
            shown: 4.0,
        },
        &mut synth,
    );
    t.apply(
        Command::PlayCounted(CountIn::before(&grid(), 4.0, 1).unwrap()),
        &mut synth,
    );
    render_seconds(&mut t, &mut synth, 2.0 + 3.0 * 4.0 - 0.1);
    assert_eq!(clicks(&synth).len(), 4);
    assert_eq!(song_ons(&synth).len(), 3);
    assert_eq!(t.wraps(), 2);
}

/// Ohne Umbruch in den Vorzähler-Bereich hineingelaufen: Er ist nicht scharf, es klingt.
#[test]
fn running_into_the_loop_count_in_without_a_wrap_plays_normally() {
    let l = LoopSpan::new(4.0, 8.0)
        .unwrap()
        .with_count_in(CountIn::before(&grid(), 4.0, 1));
    let mut t = Transport::new(Sequencer::new(&song(&[(60, 3.0, 0.5, 0, 0)], &[])));
    let mut synth = FakeSynth::default();
    t.apply(
        Command::SetLoop {
            span: Some(l),
            shown: 0.0,
        },
        &mut synth,
    );
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 4.0);
    assert_eq!(song_ons(&synth), [(3.0, 60)]);
    assert!(clicks(&synth).is_empty());
}

/// Der Warte-Modus beginnt erst nach dem Vorlauf: Ein Haltepunkt darin hält nicht.
#[test]
fn wait_mode_starts_after_the_count_in() {
    let mut t = Transport::new(Sequencer::new(&song(
        &[(60, 3.0, 0.5, 0, 0), (64, 4.5, 0.5, 0, 0)],
        &[],
    )));
    let mut synth = FakeSynth::default();
    t.set_wait_plan(plan(&[(3.0, 60), (4.5, 64)]));
    t.apply(Command::Seek(4.0), &mut synth);
    t.apply(
        Command::PlayCounted(CountIn::before(&grid(), 4.0, 1).unwrap()),
        &mut synth,
    );
    assert!(
        (t.until_linear() - 4.5).abs() < 1e-9,
        "{}",
        t.until_linear()
    );
    render_seconds(&mut t, &mut synth, 4.0);
    assert_eq!(
        t.position(),
        4.5,
        "hält erst am Haltepunkt nach dem Vorlauf"
    );
    assert!(t.is_holding());
    assert_eq!(clicks(&synth).len(), 4);
}

/// Loop mit Vorzähler im Warte-Modus: nach jedem Umbruch zählt nur der Haltepunkt ab A.
#[test]
fn wait_mode_in_a_loop_with_count_in_skips_the_lead_in() {
    let l = LoopSpan::new(4.0, 6.0)
        .unwrap()
        .with_count_in(CountIn::before(&grid(), 4.0, 1));
    let mut t = Transport::new(Sequencer::new(&song(
        &[(60, 3.0, 0.5, 0, 0), (64, 4.5, 0.5, 0, 0)],
        &[],
    )));
    let mut synth = FakeSynth::default();
    t.set_wait_plan(plan(&[(3.0, 60), (4.5, 64)]));
    t.apply(Command::Seek(5.0), &mut synth);
    t.apply(
        Command::SetLoop {
            span: Some(l),
            shown: 5.0,
        },
        &mut synth,
    );
    t.apply(Command::Play, &mut synth);
    // 1 s bis B, dann 2 s Vorlauf (ohne Halt bei 3 s), dann 0,5 s bis zum Haltepunkt.
    render_seconds(&mut t, &mut synth, 5.0);
    assert_eq!(t.position(), 4.5);
    assert!(t.is_holding());
    assert_eq!(clicks(&synth).len(), 4);
}

/// Uhr ohne Ton: negative Position, Pause im Vorlauf springt an sein Ende.
#[test]
fn virtual_clock_counts_in_and_pause_goes_to_the_start_point() {
    let c = VirtualClock::new();
    c.play_counted(CountIn::before(&grid(), 0.0, 1).unwrap());
    assert!(c.is_playing());
    assert_eq!(c.position(), -2.0);
    c.set_time(1.25);
    assert_eq!(c.position(), -0.75);
    c.pause();
    assert_eq!(c.position(), 0.0, "Pause im Vorlauf: an die Startstelle");
    c.play();
    c.set_time(2.25);
    assert_eq!(c.position(), 1.0);
    c.pause();
    assert_eq!(c.position(), 1.0, "danach wie immer");
}

/// Uhr ohne Ton mit Loop und Vorzähler: faltet auf A − Vorlauf, zählt Durchläufe, wartet
/// nicht im Vorlauf.
#[test]
fn virtual_clock_loops_through_the_count_in_and_counts_passes() {
    let c = VirtualClock::new();
    let l = LoopSpan::new(4.0, 8.0)
        .unwrap()
        .with_count_in(CountIn::before(&grid(), 4.0, 1));
    c.seek(4.0);
    c.set_loop(Some(l));
    c.play_counted(CountIn::before(&grid(), 4.0, 1).unwrap());
    assert_eq!(c.position(), 2.0);
    c.set_time(6.0);
    assert_eq!(c.position(), 2.0, "Umbruch bei 8 auf 2");
    assert_eq!(c.loop_passes(), 1);
    c.set_time(13.0);
    assert_eq!(c.position(), 3.0);
    assert_eq!(c.loop_passes(), 2);
    c.pause();
    assert_eq!(c.position(), 4.0, "Pause im Vorzähler vor A: auf A");
    assert_eq!(c.loop_passes(), 2);
    // Warte-Modus: Haltepunkt im Vorlauf (3 s) zählt nicht, der bei 5 s schon.
    c.set_wait(plan(&[(3.0, 60), (5.0, 64)]));
    c.seek(7.0);
    c.play();
    c.set_time(20.0);
    assert_eq!(c.position(), 5.0);
}

/// Sequencer: Seek entschärft, `wait_from` zeigt im Vorlauf auf sein Ende.
#[test]
fn seek_disarms_the_count_in() {
    let mut seq = Sequencer::new(&song(&[(60, 1.0, 0.5, 0, 0)], &[]));
    let c = CountIn::before(&grid(), 2.0, 1).unwrap();
    seq.seek_counted(c, &mut |_| {});
    assert_eq!(seq.count_in(), Some(c));
    assert_eq!(seq.wait_from(), 2.0);
    let ev = advance(&mut seq, 0.75);
    assert!(
        ev.iter()
            .all(|e| !matches!(e, MidiEvent::NoteOn { channel: 0, .. })),
        "{ev:?}"
    );
    seek(&mut seq, 0.5);
    assert_eq!(seq.count_in(), None);
    let ev = advance(&mut seq, 1.0);
    assert!(ev.contains(&on(0, 60, 100)));
}

/// CC7-Modus (jede Klangquelle): Schlagzeug stumm setzt Kanal 10 nicht auf 0, der Klick des
/// Vorzählers bleibt hörbar.
#[test]
fn muted_drums_do_not_silence_the_click() {
    let s = song(&[(36, 0.5, 0.2, 0, 9), (60, 0.5, 0.2, 1, 0)], &[]);
    let mut seq = Sequencer::with_channel_volume(&s);
    let mut v = Vec::new();
    seq.set_voice_gain(0, 0.0, &mut |e| v.push(e));
    let silenced = v.iter().any(|e| {
        matches!(
            e,
            MidiEvent::Control {
                channel: 9,
                kind: ControlKind::Controller {
                    controller: 7,
                    value: 0
                }
            }
        )
    });
    assert!(!silenced, "{v:?}");
    let mut v = Vec::new();
    seq.seek_counted(CountIn::before(&grid(), 0.0, 1).unwrap(), &mut |e| {
        v.push(e)
    });
    seq.advance(0.6, &mut |e| v.push(e));
    let clicks = v
        .iter()
        .filter(|e| {
            matches!(e, MidiEvent::NoteOn { channel, key, .. }
                if *channel == CLICK_CHANNEL && (*key == CLICK_ACCENT_KEY || *key == CLICK_KEY))
        })
        .count();
    assert!(clicks >= 1, "{v:?}");
    assert!(
        v.iter().all(|e| !matches!(
            e,
            MidiEvent::Control {
                channel: 9,
                kind: ControlKind::Controller {
                    controller: 7,
                    value: 0
                }
            }
        )),
        "{v:?}"
    );
}
