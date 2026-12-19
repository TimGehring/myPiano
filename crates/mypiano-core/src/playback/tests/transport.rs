use super::*;

#[test]
fn paused_transport_renders_but_does_not_move() {
    let mut t = Transport::new(demo());
    let mut synth = FakeSynth::default();
    render_seconds(&mut t, &mut synth, 1.0);
    assert_eq!(t.position(), 0.0);
    assert_eq!(synth.rendered, 48_000);
    assert!(synth.log.is_empty());
}

#[test]
fn position_is_rendered_samples_times_speed() {
    let mut t = Transport::new(demo());
    let mut synth = FakeSynth::default();
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 2.0);
    assert!((t.position() - 2.0).abs() < 1e-9);

    t.apply(Command::SetSpeed(0.25), &mut synth);
    render_seconds(&mut t, &mut synth, 2.0);
    assert!((t.position() - 2.5).abs() < 1e-9, "{}", t.position());
}

#[test]
fn at_25_percent_notes_come_four_times_later_at_the_same_pitch() {
    let mut t = Transport::new(Sequencer::new(&song(
        &[
            (60, 0.0, 0.5, 0, 0),
            (67, 0.5, 0.5, 0, 0),
            (72, 1.0, 0.5, 0, 0),
        ],
        &[],
    )));
    let mut synth = FakeSynth::default();
    t.apply(Command::SetSpeed(0.25), &mut synth);
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 5.0);
    let block = EVENT_BLOCK as f64 / SR;
    let times = note_on_times(&synth);
    let keys: Vec<u8> = times.iter().map(|&(_, k)| k).collect();
    assert_eq!(keys, [60, 67, 72], "gleiche Tonhöhen, nur später");
    // Ein Event kommt am Anfang seines 64er-Blocks: höchstens einen Block früh, nie spät.
    let in_block = |at: f64, expected: f64| at <= expected + 1e-9 && at > expected - block - 1e-9;
    for (&(at, _), expected) in times.iter().zip([0.0, 2.0, 4.0]) {
        assert!(in_block(at, expected), "{at} statt {expected}");
    }
    // NoteOff der ersten Note nach 0,5 Song-s = 2 s Audio.
    let first_off = synth
        .log
        .iter()
        .find(|(_, e)| *e == off(0, 60))
        .map(|&(at, _)| at as f64 / SR)
        .unwrap();
    assert!(in_block(first_off, 2.0), "{first_off}");
}

#[test]
fn events_are_placed_on_64_sample_blocks() {
    let mut t = Transport::new(Sequencer::new(&song(&[(60, 0.01, 0.5, 0, 0)], &[])));
    let mut synth = FakeSynth::default();
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.1);
    // 0,01 s = 480 Samples: das Event fällt in den Block ab 448 und wird davor gesendet.
    assert_eq!(note_on_times(&synth), [(448.0 / SR, 60)]);
}

#[test]
fn pause_releases_and_play_restrikes_held_notes() {
    let mut t = Transport::new(demo());
    let mut synth = FakeSynth::default();
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.5);
    synth.log.clear();
    t.apply(Command::Pause(0.5), &mut synth);
    t.apply(Command::Pause(0.2), &mut synth); // doppelt: keine Wirkung
    assert_eq!(t.position(), 0.5);
    assert_eq!(
        synth.log.iter().map(|l| l.1).collect::<Vec<_>>(),
        [off(0, 60)]
    );
    synth.log.clear();
    t.apply(Command::Play, &mut synth);
    let events: Vec<_> = synth.log.iter().map(|l| l.1).collect();
    assert_eq!(
        events,
        [
            MidiEvent::Reset,
            program(0, 0),
            program(1, 48),
            on(0, 60, 100)
        ]
    );
}

/// Pause übernimmt die Position der UI (hinter dem Sequencer). Play schlägt dort wieder an,
/// und was zwischen Anzeige und Sequencer schon gespielt war, kommt erneut.
#[test]
fn pause_takes_the_position_the_ui_shows() {
    let mut t = Transport::new(Sequencer::new(&song(
        &[(60, 0.0, 1.0, 0, 0), (64, 1.0, 1.0, 0, 0)],
        &[],
    )));
    let mut synth = FakeSynth::default();
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 1.02); // Sequencer bei 1,02, E4 schon angeschlagen
    synth.log.clear();
    t.apply(Command::Pause(0.99), &mut synth); // UI zeigt wegen der Latenz noch 0,99
    assert_eq!(t.position(), 0.99);
    assert_eq!(
        synth.log.iter().map(|l| l.1).collect::<Vec<_>>(),
        [off(0, 64)]
    );
    render_seconds(&mut t, &mut synth, 0.5);
    assert_eq!(t.position(), 0.99, "pausiert bleibt sie stehen");
    synth.log.clear();
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.05);
    let events: Vec<_> = synth.log.iter().map(|l| l.1).collect();
    // C4 klingt bei 0,99 noch: neu anschlagen; E4 (ab 1,0) kommt regulär nochmal.
    assert_eq!(
        events,
        [MidiEvent::Reset, on(0, 60, 100), off(0, 60), on(0, 64, 100)]
    );
}

#[test]
fn seek_while_paused_is_silent() {
    let mut t = Transport::new(demo());
    let mut synth = FakeSynth::default();
    t.apply(Command::Seek(1.3), &mut synth);
    assert!(!t.is_playing());
    assert_eq!(t.position(), 1.3);
    let events: Vec<_> = synth.log.iter().map(|l| l.1).collect();
    // Zustand hergestellt, nichts angeschlagen (auch nicht kurz).
    assert_eq!(events.first(), Some(&MidiEvent::Reset));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, MidiEvent::NoteOn { .. } | MidiEvent::NoteOff { .. })),
        "{events:?}"
    );
    assert!(!t.sequencer().sounding.iter().any(|&s| s));
}

#[test]
fn voice_gain_command_reaches_the_sequencer() {
    let mut t = Transport::new(demo());
    let mut synth = FakeSynth::default();
    t.apply(
        Command::SetVoiceGain {
            voice: 0,
            gain: 0.0,
        },
        &mut synth,
    );
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.5);
    assert!(note_on_times(&synth).is_empty(), "Stimme 0 ist stumm");
    assert_eq!(t.sequencer().voice_gain(0), Some(0.0));
}
