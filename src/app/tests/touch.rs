//! Schritt 20 Teil 2: iPad-Oberfläche (`ui::touch`) über Runes Touch-API (`Runtime::touch`):
//! Trefferflächen, Panel, Loop-Griffe, langer Druck, Lautstärke per Tipp, Tempo-Popover,
//! Kürzel erst mit Tastatur, Unterbrechung, Speicherwarnung, Dateien.

use rune::TouchPhase;

use super::*;
use crate::app::scenes::IPAD_SAFE_AREA;
use crate::test_support::{TempDir, write_test_sf2};

const LANDSCAPE: (f32, f32) = (1194.0, 834.0);
const PORTRAIT: (f32, f32) = (834.0, 1194.0);
/// Split View: zwei Drittel, Hälfte, ein Drittel des iPad quer.
const SPLIT: [(f32, f32); 3] = [(790.0, 834.0), (590.0, 834.0), (375.0, 834.0)];

fn touch_runtime(size: (f32, f32)) -> Runtime<State> {
    let mut s = test_state();
    s.touch = true;
    s.tap.preview_safe_area = Some(IPAD_SAFE_AREA);
    let mut rt = Runtime::new(s, ui::view, size, Env::new(true, 1.0));
    rt.poll = Some(poll);
    rt.hooks.on_key_capture = Some(on_key_capture);
    rt.on_key = Some(on_key);
    rt.frame(0.0);
    rt
}

fn center(r: [f32; 4]) -> (f32, f32) {
    (r[0] + r[2] * 0.5, r[1] + r[3] * 0.5)
}

fn now(rt: &Runtime<State>) -> f64 {
    rt.core().clock
}

/// Ein Finger: tippen (kurz).
fn tap_at(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    let t = now(rt);
    rt.touch(1, TouchPhase::Started, x, y, t);
    rt.frame(0.05);
    let t = now(rt);
    rt.touch(1, TouchPhase::Ended, x, y, t);
    rt.frame(0.0);
}

fn tap(rt: &mut Runtime<State>, key: &str) {
    let at = center(rect(rt, key));
    tap_at(rt, at);
}

/// Halten bis über die Schwelle des langen Drucks (0,5 s), dann loslassen.
fn long_press_at(rt: &mut Runtime<State>, (x, y): (f32, f32)) {
    let t = now(rt);
    rt.touch(1, TouchPhase::Started, x, y, t);
    for _ in 0..8 {
        rt.frame(0.1);
    }
    let t = now(rt);
    rt.touch(1, TouchPhase::Ended, x, y, t);
    rt.frame(0.0);
}

/// Ziehen von `from` nach `to` in Schritten, mit Frames dazwischen (die View baut dabei neu).
fn drag(rt: &mut Runtime<State>, from: (f32, f32), to: (f32, f32)) {
    let t = now(rt);
    rt.touch(1, TouchPhase::Started, from.0, from.1, t);
    rt.frame(0.016);
    for i in 1..=10 {
        let f = i as f32 / 10.0;
        let (x, y) = (from.0 + (to.0 - from.0) * f, from.1 + (to.1 - from.1) * f);
        let t = now(rt);
        rt.touch(1, TouchPhase::Moved, x, y, t);
        rt.frame(0.016);
    }
    let t = now(rt);
    rt.touch(1, TouchPhase::Ended, to.0, to.1, t);
    rt.frame(0.0);
}

/// Bedienbare Elemente (Rollen, die man antippt oder zieht), ohne verdeckte oder leere.
fn controls(rt: &Runtime<State>) -> Vec<rune::ElementInfo> {
    const ROLES: [&str; 7] = [
        "button", "switch", "slider", "radio", "checkbox", "menuitem", "link",
    ];
    rt.elements()
        .into_iter()
        .filter(|e| ROLES.contains(&e.role) && !e.exiting && e.rect[2] > 0.0 && e.rect[3] > 0.0)
        .collect()
}

fn assert_hit_targets(rt: &Runtime<State>, what: &str) {
    let small: Vec<String> = controls(rt)
        .iter()
        .filter(|e| e.rect[2] < 43.99 || e.rect[3] < 43.99)
        .map(|e| {
            format!(
                "{} ({}) {:.0}×{:.0}",
                e.key.as_deref().or(e.label.as_deref()).unwrap_or("?"),
                e.role,
                e.rect[2],
                e.rect[3]
            )
        })
        .collect();
    assert!(small.is_empty(), "{what}: unter 44 pt: {small:#?}");
}

/// Kein Bedienelement überdeckt ein anderes, und alle liegen ganz im Fenster.
fn assert_no_overlaps(rt: &Runtime<State>, (w, h): (f32, f32), what: &str) {
    // In Scroll-Bereichen darf es unten hinausgehen (man scrollt hin), nicht seitlich.
    const SCROLLERS: [&str; 3] = ["/welcome/", "/panel-scroll/", "/recent-scroll/"];
    let all = controls(rt);
    for e in &all {
        let [x, y, ew, eh] = e.rect;
        let scrolls = SCROLLERS.iter().any(|k| e.path.contains(k));
        assert!(
            x >= -0.5 && x + ew <= w + 0.5 && (scrolls || (y >= -0.5 && y + eh <= h + 0.5)),
            "{what}: {:?} außerhalb {:?}",
            e.key,
            e.rect
        );
    }
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            // Ineinander gebaute (Hülle und Inhalt, Griffe auf der Leiste) zählen nicht: Das
            // innere bekommt den Finger.
            let within = |inner: &str, outer: &str| inner.starts_with(&format!("{outer}/"));
            if within(&a.path, &b.path) || within(&b.path, &a.path) {
                continue;
            }
            let ox =
                a.rect[0].max(b.rect[0]) < (a.rect[0] + a.rect[2]).min(b.rect[0] + b.rect[2]) - 0.5;
            let oy =
                a.rect[1].max(b.rect[1]) < (a.rect[1] + a.rect[3]).min(b.rect[1] + b.rect[3]) - 0.5;
            assert!(
                !(ox && oy),
                "{what}: {:?} {:?} überlappt {:?} {:?}",
                a.key,
                a.rect,
                b.key,
                b.rect
            );
        }
    }
}

// ─────────── Layout ───────────

#[test]
fn the_landscape_layout_follows_the_spec() {
    let rt = touch_runtime(LANDSCAPE);
    let bar = rect(&rt, "toolbar");
    assert_eq!(
        bar[1], IPAD_SAFE_AREA[0],
        "Leiste unter dem sicheren Bereich"
    );
    assert_eq!(bar[3], 64.0);
    assert_eq!(rect(&rt, "progress-row")[3], 56.0);
    let play = rect(&rt, "play");
    assert_eq!((play[2], play[3]), (56.0, 56.0));
    assert_eq!(rect(&rt, "keyboard")[3], 170.0);
    // Keine feste Seitenleiste: die Roll geht über die volle Breite (16 pt Rand).
    let roll = rect(&rt, "roll");
    assert_eq!(roll[0], 16.0);
    assert_eq!(roll[2], LANDSCAPE.0 - 32.0);
    assert!(rt.find("sidebar").is_none() && rt.find("voice-rail").is_none());
    // Tempo als Knopf mit Wert; Panel zu.
    assert!(rt.find("tempo").is_some() && rt.find("speed-value").is_some());
    assert!(rt.find("voices").is_none());
}

#[test]
fn every_control_is_at_least_44_points() {
    let mut rt = touch_runtime(LANDSCAPE);
    assert_hit_targets(&rt, "quer");
    // Mit Loop: die Griffe A und B, auch am Song-Anfang.
    rt.update(|s, _| {
        let span = s.bars.span_around(0.0, 1.9);
        s.set_loop(span, true);
    });
    rt.frame(0.0);
    assert!(rt.find("loop-handle-a").is_some());
    assert_hit_targets(&rt, "quer mit Loop");
    assert_no_overlaps(&rt, LANDSCAPE, "quer mit Loop");
    rt.update(|s, _| {
        s.tap.panel_open = true;
        s.tap.volume_open = Some(0);
        s.set_count_in_bars(1);
    });
    rt.frame(0.0);
    assert!(rt.find("voices").is_some());
    assert_hit_targets(&rt, "Panel offen");
    rt.update(|s, _| {
        s.close_panel();
        s.toggle_tempo();
    });
    rt.frame(0.0);
    assert!(rt.find("tempo-popover").is_some());
    assert_hit_targets(&rt, "Tempo-Popover");
    let mut rt = touch_runtime(PORTRAIT);
    assert_hit_targets(&rt, "hoch");
    rt.update(|s, _| s.toggle_panel());
    rt.frame(0.0);
    assert_hit_targets(&rt, "hoch, Panel offen");
}

#[test]
fn start_and_welcome_screens_are_touch_sized() {
    for (what, show) in [
        ("Start", State::show_sample_start_screen as fn(&mut State)),
        ("Willkommen", State::show_sample_welcome),
    ] {
        for size in [LANDSCAPE, PORTRAIT, SPLIT[2]] {
            let mut rt = touch_runtime(size);
            rt.update(|s, _| {
                // Mit einem Song in der Bibliothek kommt der Startbildschirm statt Willkommen.
                s.open_song(Path::new(DEFAULT_SONG));
                show(s);
            });
            rt.frame(0.0);
            let screen = if what == "Start" {
                "start-open"
            } else {
                "welcome-open"
            };
            assert!(rt.find(screen).is_some(), "{what}");
            let what = format!("{what} {}×{}", size.0, size.1);
            assert_hit_targets(&rt, &what);
            assert_no_overlaps(&rt, size, &what);
            assert!(rt.find("welcome-tip").is_none(), "{what}: kein Tipp zu ?");
            assert!(rt.find("drop-hint").is_none_or(|_| {
                !rt.elements()
                    .iter()
                    .any(|e| e.text.as_deref().is_some_and(|t| t.contains("ziehen")))
            }));
        }
    }
}

#[test]
fn portrait_and_split_view_do_not_overlap() {
    for size in [LANDSCAPE, PORTRAIT].into_iter().chain(SPLIT) {
        let mut rt = touch_runtime(size);
        let what = format!("{}×{}", size.0, size.1);
        assert_no_overlaps(&rt, size, &what);
        assert_hit_targets(&rt, &what);
        rt.update(|s, _| s.toggle_panel());
        rt.frame(0.0);
        let panel = rect(&rt, "voices");
        assert!(
            panel[0] >= 0.0 && panel[0] + panel[2] <= size.0 + 0.5,
            "{what}: Panel {panel:?}"
        );
    }
    // Ganz schmal: nur ☰, Play und Zeit in der Leiste, der Rest im Panel.
    let mut rt = touch_runtime(SPLIT[2]);
    assert!(rt.find("tempo").is_none() && rt.find("loop").is_none());
    assert!(rt.find("play").is_some() && rt.find("time").is_some());
    rt.update(|s, _| s.toggle_panel());
    rt.frame(0.0);
    assert!(rt.find("panel-playback").is_some());
    assert!(rt.find("loop").is_some() && rt.find("speed").is_some());
}

// ─────────── Panel ───────────

#[test]
fn the_panel_opens_with_the_menu_button_and_closes_with_x_or_a_tap_beside() {
    let mut rt = touch_runtime(LANDSCAPE);
    tap(&mut rt, "panel-toggle");
    assert!(rt.state.tap.panel_open);
    let panel = rect(&rt, "voices");
    assert_eq!(panel[2], 380.0);
    assert_eq!(panel[0], 12.0);
    assert_eq!(
        panel[1],
        IPAD_SAFE_AREA[0] + 64.0 + 56.0 + 12.0,
        "unter der Fortschrittsleiste"
    );
    assert!(rt.find("panel-scrim").is_some(), "Abdunklung");
    tap(&mut rt, "panel-close");
    assert!(!rt.state.tap.panel_open);
    assert!(rt.find("voices").is_none());

    tap(&mut rt, "panel-toggle");
    assert!(rt.state.tap.panel_open);
    // Tipp rechts neben das Panel (auf die Abdunklung über der Roll).
    tap_at(&mut rt, (1000.0, 500.0));
    assert!(!rt.state.tap.panel_open, "Tipp daneben schließt");
    assert!(!rt.state.clock.is_playing(), "und tippt nicht durch");
}

#[test]
fn tapping_the_volume_value_opens_the_slider_and_a_double_tap_mutes() {
    let mut rt = touch_runtime(LANDSCAPE);
    tap(&mut rt, "panel-toggle");
    let row_h = rect(&rt, "voice-1")[3];
    assert_eq!(row_h, 56.0);
    let value = rect(&rt, "volume-value-1");
    assert_eq!((value[2], value[3]), (56.0, 44.0));

    tap(&mut rt, "volume-value-1");
    assert_eq!(rt.state.tap.volume_open, Some(1));
    assert!(rt.find("volume-1").is_some(), "Regler aufgeklappt");
    assert!(rect(&rt, "voice-1")[3] > row_h);
    // Ziehen auf dem Regler: ganz links 0 %, Mitte 50 % (5er-Raster).
    let slider = rect(&rt, "volume-1");
    let y = slider[1] + slider[3] * 0.5;
    drag(
        &mut rt,
        (slider[0] + slider[2] * 0.5, y),
        (slider[0] + 14.0, y),
    );
    assert_eq!(rt.state.mix[1].volume_pct, 0);
    let slider = rect(&rt, "volume-1");
    drag(
        &mut rt,
        (slider[0] + 14.0, y),
        (slider[0] + slider[2] * 0.5, y),
    );
    assert_eq!(rt.state.mix[1].volume_pct, 50);

    // Tipp auf den Wert erneut: zu.
    tap(&mut rt, "volume-value-1");
    assert_eq!(rt.state.tap.volume_open, None);

    // Doppeltipp: stumm, nochmal: wieder hörbar.
    let audible = rt.state.mix[1].audible;
    let at = center(rect(&rt, "volume-value-1"));
    tap_at(&mut rt, at);
    tap_at(&mut rt, at);
    assert_eq!(
        rt.state.mix[1].audible, !audible,
        "Doppeltipp schaltet stumm"
    );
    assert_eq!(
        rt.state.tap.volume_open, None,
        "zwei Tipps klappen auf und wieder zu"
    );
}

#[test]
fn the_tempo_popover_has_the_big_slider_and_ramp() {
    let mut rt = touch_runtime(LANDSCAPE);
    tap(&mut rt, "tempo");
    assert!(rt.state.tap.tempo_open);
    assert!(rt.find("ramp").is_some(), "Tempo steigern im Popover");
    let slider = rect(&rt, "speed");
    let y = slider[1] + slider[3] * 0.5;
    // Ganz links: 25 %.
    drag(
        &mut rt,
        (slider[0] + slider[2] - 14.0, y),
        (slider[0] + 14.0, y),
    );
    assert_eq!(rt.state.speed_pct, 25.0);
    let value = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("speed-value"))
        .and_then(|e| e.text);
    assert_eq!(value.as_deref(), Some("25 %"));
    // Tipp daneben schließt.
    tap_at(&mut rt, (300.0, 600.0));
    assert!(!rt.state.tap.tempo_open);
}

// ─────────── Fortschrittsleiste ───────────

#[test]
fn a_long_press_on_the_bar_sets_a_two_bar_loop_with_handles() {
    let mut rt = touch_runtime(LANDSCAPE);
    assert!(rt.find("loop-handle-a").is_none(), "ohne Loop keine Griffe");
    // test.mid: Takte 0, 2, 4, 8, 12, … s (ab 4 s länger). Druck bei 5 s: Takt 4–8 und der
    // nächste, 8–12.
    let at = bar_point(&rt, 5.0);
    long_press_at(&mut rt, at);
    let span = rt.state.loop_range.expect("Loop gesetzt");
    assert_eq!((span.start, span.end), (4.0, 12.0));
    assert!(rt.state.loop_on);
    let a = rect(&rt, "loop-handle-a");
    assert_eq!((a[2], a[3]), (44.0, 44.0));
    assert!(rt.find("loop-handle-b").is_some());
}

#[test]
fn dragging_a_handle_moves_the_edge_and_snaps_to_bars() {
    let mut rt = touch_runtime(LANDSCAPE);
    rt.update(|s, _| {
        let span = s.bars.span_around(4.0, 7.9);
        s.set_loop(span, true);
    });
    rt.frame(0.0);
    // B von 8 s auf etwa 11,3 s ziehen: rastet auf 12 s (nächste Taktgrenze).
    let b = center(rect(&rt, "loop-handle-b"));
    let to = bar_point(&rt, 11.3);
    drag(&mut rt, b, (to.0, b.1));
    let span = rt.state.loop_range.unwrap();
    assert_eq!((span.start, span.end), (4.0, 12.0));
    assert!(rt.state.loop_preview.is_none());
    // A über B hinaus: bleibt einen Takt vor B.
    let a = center(rect(&rt, "loop-handle-a"));
    let to = bar_point(&rt, 20.0);
    drag(&mut rt, a, (to.0, a.1));
    let span = rt.state.loop_range.unwrap();
    assert_eq!((span.start, span.end), (8.0, 12.0));
    // Ziehen am Griff spult nicht.
    assert!(
        (rt.state.clock.position() - 0.0).abs() < 1e-9,
        "{}",
        rt.state.clock.position()
    );
}

#[test]
fn a_tap_on_the_bar_seeks() {
    let mut rt = touch_runtime(LANDSCAPE);
    let at = bar_point(&rt, 12.0);
    tap_at(&mut rt, at);
    assert!((rt.state.clock.position() - 12.0).abs() < 0.2);
}

// ─────────── Tooltips, Tastatur ───────────

#[test]
fn a_long_press_shows_the_tooltip_until_the_finger_lifts() {
    let mut rt = touch_runtime(LANDSCAPE);
    let (x, y) = center(rect(&rt, "loop"));
    let t = now(&rt);
    rt.touch(1, TouchPhase::Started, x, y, t);
    for _ in 0..8 {
        rt.frame(0.1);
    }
    assert!(
        rt.find("hint-loop").is_some(),
        "Tooltip während des Haltens"
    );
    let t = now(&rt);
    rt.touch(1, TouchPhase::Ended, x, y, t);
    rt.frame(0.0);
    assert!(rt.find("hint-loop").is_none(), "weg beim Loslassen");
    assert!(!rt.state.loop_on, "langer Druck schaltet nicht");
    // Auch ausgegraut (Warte-Modus ohne Keyboard): der Grund per langem Druck.
    let (x, y) = center(rect(&rt, "wait"));
    let t = now(&rt);
    rt.touch(1, TouchPhase::Started, x, y, t);
    for _ in 0..8 {
        rt.frame(0.1);
    }
    assert!(rt.find("hint-wait").is_some());
    let t = now(&rt);
    rt.touch(1, TouchPhase::Ended, x, y, t);
    rt.frame(0.0);
}

#[test]
fn shortcuts_appear_only_after_a_hardware_key() {
    let mut rt = touch_runtime(LANDSCAPE);
    assert!(!rt.state.keys_known());
    assert!(ui::app_menu(&rt.state).find("help-shortcuts").is_none());
    letter(&mut rt, "l");
    assert!(rt.state.keys_known(), "Taste: Tastatur da");
    assert!(rt.state.loop_on || rt.state.loop_range.is_none());
    assert!(ui::app_menu(&rt.state).find("help-shortcuts").is_some());
}

// ─────────── iOS-Verhalten ───────────

#[test]
fn a_stalled_stream_pauses_with_a_notice() {
    let mut rt = touch_runtime(LANDSCAPE);
    let clock = Arc::new(StallClock(VirtualClock::new()));
    rt.state.clock = clock.clone();
    rt.state.toggle_play();
    rt.frame(0.016);
    assert!(!rt.state.clock.is_playing(), "angehalten");
    assert_eq!(
        rt.state.tap.notice.as_deref(),
        Some(crate::i18n::DE.sound.interrupted)
    );
    assert!(rt.find("touch-notice").is_some());
    rt.state.toggle_play();
    assert!(rt.state.tap.notice.is_none(), "Play nimmt den Hinweis weg");

    // Am Mac reagiert die App darauf nicht (der Kern friert nur die Position ein).
    let mut rt = runtime();
    rt.state.clock = Arc::new(StallClock(VirtualClock::new()));
    rt.state.toggle_play();
    rt.frame(0.016);
    assert!(rt.state.clock.is_playing());
}

#[test]
fn going_to_the_background_pauses() {
    let mut s = test_state();
    s.touch = true;
    s.toggle_play();
    s.visibility_changed(false);
    assert!(!s.clock.is_playing());
    assert!(s.tap.notice.is_some());
}

/// Eine Uhr, deren Stream steht (keine Callbacks mehr).
struct StallClock(VirtualClock);

impl Clock for StallClock {
    fn position(&self) -> f64 {
        self.0.position()
    }
    fn is_playing(&self) -> bool {
        self.0.is_playing()
    }
    fn speed(&self) -> f64 {
        self.0.speed()
    }
    fn play(&self) {
        self.0.play()
    }
    fn pause(&self) {
        self.0.pause()
    }
    fn seek(&self, pos_s: f64) {
        self.0.seek(pos_s)
    }
    fn set_speed(&self, speed: f64) {
        self.0.set_speed(speed)
    }
    fn set_loop(&self, span: Option<LoopSpan>) {
        self.0.set_loop(span)
    }
    fn loop_span(&self) -> Option<LoopSpan> {
        self.0.loop_span()
    }
    fn is_looping(&self) -> bool {
        self.0.is_looping()
    }
    fn set_wait(&self, plan: Option<Arc<practice::WaitPlan>>) {
        self.0.set_wait(plan)
    }
    fn wait_plan(&self) -> Option<Arc<practice::WaitPlan>> {
        self.0.wait_plan()
    }
    fn note_input(&self, key: u8, velocity: u8, sound: bool) {
        self.0.note_input(key, velocity, sound)
    }
    fn play_counted(&self, count_in: crate::playback::CountIn) {
        self.0.play_counted(count_in)
    }
    fn loop_passes(&self) -> u64 {
        self.0.loop_passes()
    }
    fn stalled(&self) -> bool {
        true
    }
}

fn entry<'a>(s: &'a State, key: &SongKey) -> &'a library::SongEntry {
    s.library.songs.iter().find(|e| &e.key == key).unwrap()
}

#[test]
fn songs_are_copied_into_the_app_folder() {
    let docs = TempDir::new("touch-docs");
    let elsewhere = TempDir::new("touch-picker");
    let picked = copy_song(&elsewhere, DEFAULT_SONG, "Lied.mid");
    let mut s = test_state();
    s.touch = true;
    s.use_documents(&docs.0);
    s.open_song(&picked);
    let copy = docs.0.join("Songs/Lied.mid");
    assert!(copy.is_file(), "Kopie im App-Ordner");
    let key = s.song_key.clone().unwrap();
    assert_eq!(entry(&s, &key).path, copy, "gemerkt wird die Kopie");
    // Nochmal öffnen: keine zweite Kopie.
    s.open_song(&picked);
    assert_eq!(std::fs::read_dir(docs.0.join("Songs")).unwrap().count(), 1);
    // Am Mac bleibt der Pfad.
    let mut mac = test_state();
    mac.open_song(&picked);
    let key = mac.song_key.clone().unwrap();
    assert_eq!(entry(&mac, &key).path, picked);
}

// Nur Unix: „Öffnen in…“ gibt es nur auf iOS, und der Test baut die URL als `file://` + Pfad.
// Unter Windows ergäbe das `file://C:\…`; Windows-file-URLs kommen in der App nie vor.
#[cfg(unix)]
#[test]
fn open_in_delivers_a_file_url() {
    let docs = TempDir::new("touch-open-in");
    let inbox = docs.0.join("Inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    let file = inbox.join("Mein Lied.mid");
    std::fs::copy(DEFAULT_SONG, &file).unwrap();
    let mut s = test_state();
    s.touch = true;
    s.use_documents(&docs.0);
    let url = format!("file://{}", file.display()).replace(' ', "%20");
    s.open_url(&url);
    assert_eq!(s.song_title, "Mein Lied");
    assert!(docs.0.join("Songs/Mein Lied.mid").is_file());
    assert!(!file.exists(), "Inbox aufgeräumt");
    // Fremde Links und Nicht-MIDI: nichts geöffnet.
    s.open_url("https://example.com/a.mid");
    assert_eq!(s.song_title, "Mein Lied");
}

#[test]
fn file_urls_are_decoded() {
    use crate::app::file_url_path;
    assert_eq!(
        file_url_path("file:///private/var/Inbox/F%C3%BCr%20Elise.mid"),
        Some("/private/var/Inbox/Für Elise.mid".into())
    );
    assert_eq!(
        file_url_path("file://localhost/a.mid"),
        Some("/a.mid".into())
    );
    assert_eq!(file_url_path("myapp://x"), None);
    assert_eq!(file_url_path("file://host/a.mid"), None);
    assert_eq!(file_url_path("file:///a%2"), None);
}

#[test]
fn a_memory_warning_releases_a_large_soundfont_only_when_stopped() {
    let dir = TempDir::new("touch-memory");
    let small = dir.0.join("Klein.sf2");
    write_test_sf2(&small, &[(0, 0)]);
    // Groß ohne echten Inhalt (die Datei ist dünn besetzt, nur die Größe zählt).
    let large = dir.0.join("Salamander.sf2");
    std::fs::File::create(&large)
        .unwrap()
        .set_len(crate::app::LARGE_FONT_BYTES)
        .unwrap();
    let mut s = test_state();
    s.touch = true;
    s.fonts.dir = Some(dir.0.clone());
    s.fonts.refresh();
    let mut font = soundfont_synth::load_soundfont(&small).unwrap();
    font.path = large.clone();
    s.font = Some(font);

    // Während der Wiedergabe: nichts entladen, nur merken.
    s.toggle_play();
    assert!(!s.memory_warning());
    assert!(s.font.is_some());
    assert!(s.tap.memory_low);
    // Angehalten: jetzt frei, statt der großen die kleine (nur für diese Sitzung).
    s.toggle_play();
    assert!(s.poll_memory());
    assert!(s.font.is_none());
    assert_eq!(s.fonts.cli.as_deref(), Some(small.as_path()));
    assert_eq!(
        s.tap.notice.as_deref(),
        Some(crate::i18n::DE.sound.small_font)
    );
    // Eine kleine geladene bleibt.
    s.font = Some(soundfont_synth::load_soundfont(&small).unwrap());
    assert!(!s.memory_warning());
    assert!(s.font.is_some());

    // Am Mac nie.
    let mut mac = test_state();
    let mut font = soundfont_synth::load_soundfont(&small).unwrap();
    font.path = large;
    mac.font = Some(font);
    assert!(!mac.memory_warning());
    assert!(mac.font.is_some());
}
