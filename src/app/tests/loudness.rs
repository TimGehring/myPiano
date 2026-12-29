//! Lautstärke-Ausgleich pro SoundFont ([[loudness]]): messen beim ersten Laden, Start mit dem
//! Ausgleich, Nachjustieren im Menü am Gerät, gespeichert per SHA-256. Mit Fake-Start und
//! Fake-Messung (Lautheit aus dem Dateinamen, „…-m12.sf2“ = −12 LUFS).

use super::*;

use crate::adapters::font_level::REFERENCE_LUFS;

fn db_to_gain(db: f64) -> f32 {
    10f64.powf(db / 20.0) as f32
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

/// Erstes Laden misst und speichert; der Stream startet gleich mit dem Ausgleich. Ein neuer
/// Song und ein Neustart messen nicht noch einmal.
#[test]
fn a_new_soundfont_is_measured_once_and_starts_with_its_compensation() {
    let dir = TempDir::new("level-first");
    font_dir(&dir, &[("level-loud-m12.sf2", PIANO_GM)]);
    let one = copy_song(&dir, DEFAULT_SONG, "eins.mid");
    let two = copy_song(&dir, FORMAT0_SONG, "zwei.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &one);
    wait_loaded(&mut rt);
    let name = "level-loud-m12.sf2";
    assert_eq!(fake_measured(name), 1);
    let expected = db_to_gain(REFERENCE_LUFS + 12.0);
    assert!(expected < 0.5, "laute SoundFont wird leiser: {expected}");
    assert!(close(fake_output_gains(name)[0], expected));
    let level = rt.state.font_level().expect("gemessen").clone();
    assert_eq!(level.lufs, -12.0);
    assert_eq!(level.trim_db, 0.0);
    assert_eq!(level.stamp.file, name);
    let bytes = std::fs::read(dir.0.join("soundfonts").join(name)).unwrap();
    assert_eq!(
        level.sha256,
        rune_sha::hex_lower(&rune_sha::sha256(&bytes)),
        "Schlüssel ist der SHA-256 der Datei"
    );

    // Neuer Song: dieselbe SoundFont, nicht neu gemessen, gleicher Ausgleich.
    open(&mut rt, &two);
    wait_loaded(&mut rt);
    assert_eq!(fake_measured(name), 1);
    assert!(close(fake_output_gains(name)[0], expected));

    rt.frame(1.1);
    let saved = library_file::from_json(&saved_text(&dir)).unwrap();
    assert_eq!(saved.fonts, vec![level.clone()]);

    // Neustart: per Name, Größe und Zeit erkannt, ohne zu messen.
    rt.state.save_now();
    drop(rt);
    let mut rt = font_runtime(&dir);
    open(&mut rt, &one);
    wait_loaded(&mut rt);
    assert_eq!(fake_measured(name), 1);
    assert!(close(fake_output_gains(name)[0], expected));
}

/// Umbenannt: derselbe Inhalt (Hash) behält Messung und Nachjustierung, Name wird nachgeführt.
#[test]
fn a_renamed_soundfont_keeps_its_level() {
    let dir = TempDir::new("level-rename");
    let fonts = font_dir(&dir, &[("level-old-m20.sf2", PIANO_GM)]);
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    pick(&mut rt, "level:3");
    rt.state.save_now();
    drop(rt);
    std::fs::rename(fonts.join("level-old-m20.sf2"), fonts.join("level-new.sf2")).unwrap();
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    assert_eq!(fake_measured("level-new.sf2"), 0, "per Hash erkannt");
    let level = rt.state.font_level().unwrap();
    assert_eq!(level.stamp.file, "level-new.sf2");
    assert_eq!((level.lufs, level.trim_db), (-20.0, 3.0));
    assert!(close(
        fake_output_gains("level-new.sf2")[0],
        db_to_gain(REFERENCE_LUFS + 20.0 + 3.0)
    ));
    assert_eq!(rt.state.library.fonts.len(), 1);
}

/// Wechsel: Jede SoundFont setzt mit ihrem eigenen Ausgleich ein (kein Lautstärkesprung),
/// die alte behält ihren beim Ausklingen.
#[test]
fn switching_soundfonts_starts_the_new_one_with_its_own_compensation() {
    let dir = TempDir::new("level-switch");
    font_dir(
        &dir,
        &[
            ("level-sw-a-m15.sf2", PIANO_GM),
            ("level-sw-b-m30.sf2", PIANO_GM),
        ],
    );
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    rt.state.toggle_play();
    pick(&mut rt, "font:1");
    wait_loaded(&mut rt);
    assert_eq!(loaded_font(&rt).as_deref(), Some("level-sw-b-m30.sf2"));
    let a = fake_output_gains("level-sw-a-m15.sf2");
    let b = fake_output_gains("level-sw-b-m30.sf2");
    assert_eq!(a.len(), 1, "alte Uhr bekommt keinen neuen Gain: {a:?}");
    assert!(close(a[0], db_to_gain(REFERENCE_LUFS + 15.0)));
    assert_eq!(b.len(), 1, "neue startet gleich richtig: {b:?}");
    assert!(close(b[0], db_to_gain(REFERENCE_LUFS + 30.0)));
}

/// Menü „Lautstärke“: Messwert, ±1 dB, Stufen; wirkt sofort auf die Uhr und wird gespeichert.
/// Mit MIDI-Ausgang gibt es das Untermenü nicht.
#[test]
fn the_volume_submenu_adjusts_and_saves_the_trim() {
    let dir = TempDir::new("level-menu");
    font_dir(&dir, &[("level-menu-m11.sf2", PIANO_GM)]);
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    let name = "level-menu-m11.sf2";
    let measured = REFERENCE_LUFS + 11.0;
    let level = rt.state.font_level().unwrap().clone();
    let sub = ui::level_menu(rt.state.texts(), &level);
    let info = sub.find("level-info").unwrap();
    assert!(!info.is_enabled());
    // −22,96 + 11 = −11,96, auf eine Stelle gerundet.
    assert!(
        info.title()
            .starts_with("Gemessen: −12 dB gegenüber GeneralUser GS."),
        "{}",
        info.title()
    );
    assert!(sub.find("level:0").unwrap().is_checked());
    assert_eq!(sub.find("level:0").unwrap().title(), "Messwert");
    assert_eq!(sub.find("level:2").unwrap().title(), "+2 dB");
    assert_eq!(sub.find("level:-3").unwrap().title(), "−3 dB");

    pick(&mut rt, "level-plus");
    pick(&mut rt, "level-plus");
    assert_eq!(rt.state.font_level().unwrap().trim_db, 2.0);
    let gains = fake_output_gains(name);
    assert_eq!(gains.len(), 3, "{gains:?}");
    assert!(close(gains[2], db_to_gain(measured + 2.0)));
    let sub = ui::level_menu(rt.state.texts(), rt.state.font_level().unwrap());
    assert!(sub.find("level:2").unwrap().is_checked());
    pick(&mut rt, "level:-6");
    pick(&mut rt, "level-minus");
    assert_eq!(rt.state.font_level().unwrap().trim_db, -7.0);
    let sub = ui::level_menu(rt.state.texts(), rt.state.font_level().unwrap());
    let current = sub.find("level-current").unwrap();
    assert!(current.is_checked() && current.title() == "−7 dB");
    for _ in 0..10 {
        pick(&mut rt, "level-minus");
    }
    assert_eq!(rt.state.font_level().unwrap().trim_db, -12.0, "Grenze");
    let sub = ui::level_menu(rt.state.texts(), rt.state.font_level().unwrap());
    assert!(!sub.find("level-minus").unwrap().is_enabled());

    rt.frame(1.1);
    let saved = library_file::from_json(&saved_text(&dir)).unwrap();
    assert_eq!(saved.fonts[0].trim_db, -12.0);

    // MIDI-Ausgang: kein Ausgleich, kein Untermenü.
    fake_port("Level Modul");
    publish_devices(&mut rt, &[], false, &["Level Modul"]);
    pick(&mut rt, "out:0");
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output.as_deref(), Some("Level Modul"));
    assert!(rt.state.font_level().is_none());
    let menu = ui::device_menu(&rt.state);
    let submenus: Vec<&str> = menu
        .entries()
        .iter()
        .filter_map(|e| match e {
            rune::PopupEntry::Submenu { title, .. } => Some(title.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(submenus, ["Latenz-Ausgleich: 0 ms"]);

    // Zurück zur SoundFont: Untermenü mit Titel samt Nachjustierung.
    pick(&mut rt, "font:0");
    wait_loaded(&mut rt);
    let menu = ui::device_menu(&rt.state);
    assert!(menu.entries().iter().any(|e| matches!(
        e,
        rune::PopupEntry::Submenu { title, .. } if title == "Lautstärke: Messwert −12 dB"
    )));
}
