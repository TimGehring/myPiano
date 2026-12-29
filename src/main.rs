//! myPiano – Schritt 11b: externes MIDI-Gerät als Klangquelle (`midi_out`), davor SoundFont-Auswahl
//! (`soundfonts`), MIDI-Keyboard und Warte-Modus.
//! Lädt einen Song, teilt ihn in Stimmen (Spur × Kanal), zeigt die sichtbaren Stimmen als
//! fallende Balken über einer Klaviatur passend zu ihrem Tonumfang und spielt die hörbaren über
//! eine SoundFont ab, mit Play/Pause (auch Leertaste), Zurück und Tempo-Regler. Der Ton ist die
//! Master-Clock (siehe `audio`). Songs öffnen per Button „Öffnen…“ oder Drag-and-drop. Über der
//! Klaviatur stehen der aktuelle und der nächste Akkord (vorab pro Schlag erkannt, `theory`).
//! Unter der Bedienleiste zeigt eine Fortschrittsleiste den ganzen Song mit Taktstrichen: Klick
//! oder Ziehen springt, Shift+Ziehen zieht einen Loop auf Takten auf. Tasten: A/B setzen Loop-
//! Beginn und -Ende, L schaltet den Loop, ← / → springen einen Takt. Stimmen, Tempo, Loop und
//! Position merkt sich die App pro Song (`library.json` in Application Support), ohne Datei
//! startet sie mit der Liste der zuletzt geöffneten Songs. Ein MIDI-Keyboard wird automatisch
//! verbunden (auch im Betrieb angesteckt): gespielte Tasten mit Kontur, richtiger Ton kurz grün,
//! falscher rot. W schaltet den Warte-Modus: Die Wiedergabe hält vor jeder Note der sichtbaren
//! Stimmen, bis du sie spielst.
//!
//! - `cargo run` öffnet das Fenster mit dem Startbildschirm, `--song PFAD` direkt einen Song
//! - `rune bundle` baut `target/bundle/myPiano.app` (Konfiguration in Cargo.toml), installieren
//!   mit `scripts/install.sh`. Im Bundle öffnen `.mid`/`.midi` per Finder in myPiano
//! - Klang: die im Menü am Gerät („Klangquelle“) gewählte `*.sf2` aus
//!   `~/Library/Application Support/myPiano/soundfonts/` (global oder pro Song), ohne Wahl die
//!   erste; `--soundfont PFAD.sf2` gilt, bis im Menü gewählt wird. Eine `.sf2` aufs Fenster
//!   ziehen fügt sie hinzu. Geladen wird im Hintergrund („Lädt Klänge…“), bis dahin und ohne
//!   SoundFont läuft die App stumm mit der Wanduhr; ein Wechsel spielt bis zum Umschalten mit
//!   der alten weiter
//! - Klangquelle MIDI-Ausgang: im selben Menü neben den SoundFonts (global oder pro Song), mit
//!   Latenz-Ausgleich pro Gerät; der Audio-Stream läuft still weiter und bleibt die Uhr
//! - `--sync-test`: Klick-Spur (ein Klick pro Sekunde) statt Song, druckt Puffer, Latenz und
//!   Latenz-Ausgleich (Klangquelle aus der Bibliothek, auch ein MIDI-Ausgang)
//! - `--chords`: druckt die erkannten Akkorde beim Laden (Takt:Schlag, Sekunde, Name)
//! - `--hands`: druckt die Trennung der Hände beim Laden (Quelle, Noten pro Hand, Umfang)
//! - `--help`, `--version`; ein unbekannter Schalter bricht mit Exit-Code 2 ab, ohne Fenster
//!   (`cli`)
//! - `cargo run -- --snap target/roll.png --scene later` rendert headless (ohne Audio), Größe per
//!   `--size 1440x900`; Scene `review` = 1:41 mit Loop (für Bohemian Rhapsody), `start` =
//!   Startbildschirm mit Beispielen, `keyboard` = MIDI-Keyboard (Fake) mit Warte-Modus und
//!   gedrückten Tasten. Headless ohne `--song`: `assets/midi/test.mid`, nie die
//!   echte Bibliothek

#![forbid(unsafe_code)]
// Windows, Release (Paket): GUI-Programm ohne Konsolenfenster beim Doppelklick. Dann gibt es
// auch keine Ausgabe für `--version`/`--help` (an die Konsole des Aufrufers hängen bräuchte
// `unsafe`); Debug (`cargo run`) behält die Konsole für Logs. Siehe docs/windows-port.md.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// Der Kern (Domäne, Wiedergabe, Ports) liegt in `crates/mypiano-core`; die Re-Exporte
// halten die Pfade `crate::song` usw. in der App gleich.
pub use mypiano_core::{
    aids, bars, engine, hands, input, keys, lang, library, loudness, midi_out, playback, ports,
    practice, song, soundfonts, theory, timeline,
};

mod adapters;
mod app;
mod cli;
mod display;
mod i18n;
mod icons;
mod menu;
mod perf;
mod platform;
mod style;
#[cfg(test)]
mod test_support;
mod ui;

use rune::AppSpec;

use adapters::library_file::Store;
use lang::Lang;

pub use app::{
    Action, Cap, ChipState, DROP_EXTENSIONS, Group, InfoTopic, LATENCY_STEPS_MS, MIDI_EXTENSIONS,
    ProgressDrag, RecentItem, RollNote, SHORTCUTS, Shortcut, State, WaitBlock, menu_shortcut,
    voice_looks,
};
use app::{initial_state, on_key, on_key_capture, on_open_files, on_quit, poll, setup};

/// Sprache des Systems, nur hier bestimmt (wie der Speicherort der Bibliothek). Headless
/// (Snapshots) deutsch, damit die Bilder auf jedem Rechner gleich sind. `MYPIANO_LANG=de|en`
/// geht headless und in Debug-Builds vor (Snapshots auf Englisch, Tests, Prüfläufe); im
/// Release-Fenster gilt immer das System.
fn system_lang() -> Lang {
    if rune::is_headless() {
        return env_lang().unwrap_or(Lang::German);
    }
    debug_lang().unwrap_or_else(|| Lang::from_system(&rune::system_languages()))
}

fn env_lang() -> Option<Lang> {
    match std::env::var("MYPIANO_LANG").ok()?.as_str() {
        "de" => Some(Lang::German),
        "en" => Some(Lang::English),
        _ => None,
    }
}

fn debug_lang() -> Option<Lang> {
    env_lang().filter(|_| cfg!(debug_assertions))
}

/// Obergrenze der Bildrate für Bewegung ohne Eingabe (`App::ambient_fps`), also die
/// abspielende Roll.
const PLAYBACK_FPS: f32 = 60.0;

fn main() {
    // Messpunkte nur mit `MYPIANO_PERF=DATEI` (`scripts/perf.sh`), sonst ohne Wirkung.
    perf::init();
    // `--help` und Fehlermeldungen schon in der Systemsprache (eine Wahl im Menü kennt erst die
    // Bibliothek). Ohne `rune::is_headless`: Das liest in Tooling-Builds schon die Argumente,
    // und `--help` zeigte dann Runes Hilfe statt unserer.
    i18n::set_current(debug_lang().unwrap_or_else(|| Lang::from_system(&rune::system_languages())));
    // Erst die Kommandozeile: Ein unbekannter Schalter öffnet kein Fenster (siehe `cli`).
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let cli = cli::early(&raw).unwrap_or_else(|| cli::check(rune::extra_args()));
    match cli {
        cli::Cli::Run => {}
        cli::Cli::Help => {
            println!("myPiano {}\n\n{}", env!("CARGO_PKG_VERSION"), cli::usage());
            return;
        }
        cli::Cli::Version => {
            println!("myPiano {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        cli::Cli::Invalid(msg) => {
            eprintln!("mypiano: {msg}");
            std::process::exit(2);
        }
    }
    let spec = AppSpec::<State> {
        scenes: app::scenes::SCENES,
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        min_size: Some(style::MIN_WINDOW),
        ..AppSpec::new(
            "myPiano",
            (1280.0, 800.0),
            || initial_state(None, None, Lang::German),
            ui::view,
        )
    };
    // Windows: Systemschrift Segoe UI statt Runes eingebautem Inter (fehlt sie, bleibt Inter).
    // macOS behält Inter (Runes Standard, wie vor Schritt 19).
    #[cfg(target_os = "windows")]
    let spec = AppSpec {
        families: (style::WINDOWS_SANS, "ui-monospace"),
        ..spec
    };
    // Startwerte des Menüs in der Systemsprache; mit der Wahl aus der Bibliothek setzt `setup`
    // es neu (`set_menu`).
    let start_texts = i18n::texts(system_lang());
    menu::set_system_labels(start_texts);
    let app = menu::items(start_texts, &[])
        .into_iter()
        .fold(rune::App::new(spec), rune::App::menu_item)
        // Bedienleiste als Titelleiste: Inhalt bis ganz oben, Ampel in der Leiste zentriert,
        // Fenster ziehen über `.window_drag()` (siehe `ui::toolbar::toolbar`).
        .titlebar(rune::Titlebar::new(style::TOOLBAR_H))
        .on_key_capture(on_key_capture)
        .on_open_files(on_open_files)
        .on_quit(on_quit)
        // Die abspielende Roll ist Bewegung ohne Eingabe: 60 Hz statt der vollen Rate des
        // Displays (ProMotion bis 120 Hz). Spart ~11 Punkte CPU beim Abspielen; was Maus und
        // Tastatur steuern (Ziehen auf der Leiste), läuft weiter mit voller Rate
        // (siehe docs/performance.md, Schritt 17 Teil 2).
        .ambient_fps(PLAYBACK_FPS);
    // Windows, Linux: Dateien kommen als Startargumente. Ein zweiter Start gibt sie an den
    // laufenden Prozess (`on_open_args`) und endet ohne Fenster. Headless nie.
    #[cfg(not(target_os = "macos"))]
    let app = {
        if !rune::is_headless() && !rune::single_instance(platform::INSTANCE_ID) {
            return;
        }
        app.on_open_args(app::on_open_args)
    };
    // iOS: Ton als „Wiedergabe“ vor dem ersten Stream; Hintergrund hält an und speichert,
    // „Öffnen in…“ kommt als `file://`-Link, Speicherwarnung gibt große SoundFonts frei
    // (docs/ipad-port.md Nr. 9, 11, 12). Am Mac nichts davon.
    #[cfg(target_os = "ios")]
    let app = {
        adapters::audio_session::configure();
        app.on_visibility(app::on_visibility)
            .on_open_url(app::on_open_url)
            .on_memory_warning(app::on_memory_warning)
    };
    let app = if perf::on() {
        app.on_frame_encoded(perf::frame)
    } else {
        app
    };
    // MIDI-Keyboard erst nach dem ersten Bild (`app::on_ready`). `on_ready` läuft im
    // Main-Thread, `update` ebenso: CoreMIDI meldet Geräte dann wie zuvor aus `setup`.
    let ready = app.handle();
    let app = app.on_ready(move |_| ready.update(|s, _| app::on_ready(s)));
    // Das Menü „Zuletzt geöffnet“ ändert sich zur Laufzeit: Der State bekommt die Handle.
    let handle = app.handle();
    // Der echte Speicherort der Bibliothek wird nur hier bestimmt und hineingereicht (Tests bauen
    // immer einen Temp-Store, siehe Test `library_location_is_only_decided_in_main`). Headless
    // (Snapshots) nie.
    let store = if rune::is_headless() {
        None
    } else {
        Store::default_location().map(|st| Box::new(st) as Box<dyn ports::LibraryStore>)
    };
    // iOS: Songs und SoundFonts im Dokumentordner (in der Dateien-App sichtbar); auch er wird
    // nur hier bestimmt. Am Mac und headless keiner.
    let documents = (cfg!(target_os = "ios") && !rune::is_headless())
        .then(|| std::env::var_os("HOME"))
        .flatten()
        .map(|home| std::path::PathBuf::from(home).join("Documents"));
    let system_lang = system_lang();
    app.init(move || {
        let mut s = initial_state(Some(handle), store, system_lang);
        if let Some(documents) = &documents {
            s.use_documents(documents);
        }
        s
    })
    .run();
}
