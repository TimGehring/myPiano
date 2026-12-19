use super::*;

#[test]
fn paused_clock_stands_still() {
    let c = VirtualClock::new();
    c.set_time(5.0);
    assert_eq!(c.position(), 0.0);
    assert!(!c.is_playing());
}

#[test]
fn play_pause_seek_and_speed() {
    let c = VirtualClock::new();
    c.set_time(1.0);
    c.play();
    c.set_time(3.0);
    assert_eq!(c.position(), 2.0);

    c.set_speed(0.5); // ab hier halb so schnell, ohne Sprung
    assert_eq!(c.position(), 2.0);
    c.set_time(5.0);
    assert_eq!(c.position(), 3.0);

    c.pause();
    c.set_time(9.0);
    assert_eq!(c.position(), 3.0);

    c.seek(10.0);
    assert_eq!(c.position(), 10.0);
    c.play();
    c.set_time(10.0);
    assert_eq!(c.position(), 10.5);
    assert_eq!(c.speed(), 0.5);
}

#[test]
fn toggle_flips_playing() {
    let c = VirtualClock::new();
    c.toggle();
    assert!(c.is_playing());
    c.toggle();
    assert!(!c.is_playing());
}

#[test]
fn switch_clock_hands_over_position_speed_and_play_state() {
    let first = std::sync::Arc::new(VirtualClock::new());
    let second = std::sync::Arc::new(VirtualClock::new());
    let clock = SwitchClock::new(first.clone());
    clock.set_speed(0.5);
    clock.play();
    first.set_time(4.0);
    assert_eq!(clock.position(), 2.0);

    second.set_time(100.0);
    clock.switch_to(second.clone());
    assert!(!first.is_playing(), "alte Uhr angehalten");
    assert_eq!(clock.position(), 2.0, "kein Sprung");
    assert!(clock.is_playing());
    assert_eq!(clock.speed(), 0.5);
    second.set_time(102.0);
    assert_eq!(clock.position(), 3.0);

    clock.pause();
    clock.switch_to(first.clone());
    assert!(!clock.is_playing());
    assert_eq!(clock.position(), 3.0);
}

#[test]
fn wall_clock_advances_while_playing() {
    let c = WallClock::new();
    c.play();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let p = c.position();
    assert!((0.015..1.0).contains(&p), "{p}");
    c.pause();
    let p = c.position();
    std::thread::sleep(std::time::Duration::from_millis(10));
    assert_eq!(c.position(), p);
}

#[test]
fn virtual_clock_holds_at_the_gate_and_resumes_when_pressed() {
    let c = VirtualClock::new();
    c.set_wait(plan(&[(1.0, 60), (2.0, 64), (2.01, 67)]));
    c.play();
    c.set_time(5.0);
    assert_eq!(c.position(), 1.0);
    assert!(c.is_playing(), "wartet, ist aber nicht angehalten");
    key_down(&c, 61);
    assert_eq!(c.position(), 1.0, "falscher Ton");
    c.set_time(6.0);
    key_down(&c, 60);
    assert_eq!(c.position(), 1.0, "läuft ab jetzt weiter");
    c.set_time(6.5);
    assert_eq!(c.position(), 1.5);
    c.set_time(9.0);
    assert_eq!(c.position(), 2.0);
    key_down(&c, 67);
    key_down(&c, 64);
    c.set_time(9.25);
    assert_eq!(c.position(), 2.25);
    // Rückwärts: wieder warten.
    c.seek(0.5);
    c.set_time(12.0);
    assert_eq!(c.position(), 1.0);
    // Aus: läuft weiter.
    c.set_wait(None);
    c.set_time(12.5);
    assert_eq!(c.position(), 1.5);
}

#[test]
fn virtual_clock_waits_on_every_loop_pass_and_respects_the_tempo() {
    let c = VirtualClock::new();
    c.set_wait(plan(&[(1.0, 60), (2.0, 64)]));
    c.set_loop(LoopSpan::new(1.0, 3.0));
    c.set_speed(0.5);
    c.play();
    c.set_time(10.0);
    assert_eq!(c.position(), 1.0);
    key_down(&c, 60);
    c.set_time(12.0);
    assert_eq!(c.position(), 2.0);
    key_down(&c, 64);
    c.set_time(13.0);
    assert_eq!(c.position(), 2.5);
    c.set_time(20.0);
    assert_eq!(c.position(), 1.0, "nach dem Umbruch wartet A wieder");
    // Anschlag zu früh (0,3 s Echtzeit bei halbem Tempo = 0,15 Song-s vor 2,0) zählt nicht.
    key_down(&c, 60);
    c.set_time(21.7);
    assert!((c.position() - 1.85).abs() < 1e-9);
    key_down(&c, 64);
    c.set_time(25.0);
    assert_eq!(c.position(), 2.0);
}

#[test]
fn switching_clocks_keeps_the_wait_plan() {
    let first = Arc::new(VirtualClock::new());
    let clock = SwitchClock::new(first.clone());
    clock.set_wait(plan(&[(1.0, 60)]));
    let second = Arc::new(VirtualClock::new());
    clock.switch_to(second.clone());
    assert!(second.wait_plan().is_some());
    clock.play();
    second.set_time(3.0);
    assert_eq!(clock.position(), 1.0);
}
