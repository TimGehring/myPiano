//! Aufbau der View (Schritt 7, `docs/design/ui-redesign.md`): Bedienleiste in drei Gruppen,
//! Fortschrittsleiste, Stimmen-Seitenleiste (einklappbar), Notenrolle (ohne Song: Startbildschirm
//! mit den zuletzt geöffneten Songs), Akkordzeile, Klaviatur.
//! Nur Aufbau, keine Logik. Farben, Maße und Schriften kommen aus [`crate::style`].
//!
//! Die Notenrolle ist EINE Ebene in Song-Koordinaten in einem geclippten Viewport. Bewegt wird sie
//! ausschließlich über `live_offset`, der Tasten-Glow über `live_opacity` (siehe
//! `display`). Während der Wiedergabe läuft `view()` deshalb nicht.

// Diese Imports sind zugleich das gemeinsame Prelude der Teilmodule (`use super::*`).
use rune::{
    Cx, Drag, El, FileDialogOptions, Icon, PopupItem, PopupMenu, ScrollSpec, Shape, Spring, Tx,
    canvas, col, el, icon, row, text,
};

use crate::hands::HandMode;
use crate::icons;
use crate::keys::{KeyLayout, is_black};
use crate::song::mix::Preset;
use crate::soundfonts;
use crate::style::{self as st, rgb, rgba};
use crate::theory::{note_label, note_name};
use crate::{
    DROP_EXTENSIONS, MIDI_EXTENSIONS, ProgressDrag, RecentItem, RollNote, State, voice_looks,
};

// Bausteine der View nach Bereichen; `view` unten setzt sie zusammen.
mod keyboard;
mod menus;
mod progress;
mod roll;
mod sidebar;
mod start_screen;
mod toolbar;

use keyboard::*;
pub use menus::*;
use progress::*;
use roll::*;
use sidebar::*;
use start_screen::*;
use toolbar::*;

/// Was die View aus Fenstergröße und Zustand ableitet (eine Stelle für alle Maße).
struct Metrics {
    window_w: f32,
    /// Freiraum links in der Bedienleiste für die Ampel (0 im Vollbild und ohne Ampel).
    traffic_lights: f32,
    narrow: bool,
    sidebar_open: bool,
    /// Höhe unter Bedien- und Fortschrittsleiste.
    body_h: f32,
    stage_w: f32,
    roll_h: f32,
    chord_h: f32,
    keyboard_h: f32,
    keys: KeyLayout,
}

impl Metrics {
    fn of(s: &State, (w, h): (f32, f32), traffic_lights: f32) -> Metrics {
        let narrow = st::is_narrow(w);
        let open = s.sidebar_open_at(w);
        let sidebar_w = if open {
            st::SIDEBAR_W
        } else {
            st::SIDEBAR_COLLAPSED_W
        };
        let stage_w = (w - sidebar_w - 2.0 * st::MAIN_PADDING).max(200.0);
        let keys = KeyLayout::fit_zoomed(
            s.timeline.range,
            s.timeline.note_span,
            stage_w,
            st::MIN_WHITE_KEY_W,
            st::MAX_WHITE_KEY_W,
        );
        let (chord_h, keyboard_h) = if narrow {
            (st::CHORD_H_NARROW, st::KEYBOARD_H_NARROW)
        } else {
            (st::CHORD_H, st::KEYBOARD_H)
        };
        let body_h = (h - st::TOOLBAR_H - st::PROGRESS_H).max(0.0);
        let roll_h = (body_h - 2.0 * st::MAIN_PADDING - 2.0 * st::MAIN_GAP - chord_h - keyboard_h)
            .max(st::MIN_ROLL_H);
        Metrics {
            window_w: w,
            traffic_lights,
            narrow,
            sidebar_open: open,
            body_h,
            stage_w,
            roll_h,
            chord_h,
            keyboard_h,
            keys,
        }
    }
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    s.view_builds.set(s.view_builds.get() + 1);
    // Ampel: Rune misst die rechte Kante des Zoom-Knopfs (0 im Vollbild). Davon geht der
    // Innenabstand der Leiste schon ab, der Rest kommt als Freiraum vor „Öffnen“.
    let insets = cx.chrome_insets();
    let lights = insets.leading;
    let traffic_lights = if lights > 0.0 {
        (lights + st::TRAFFIC_LIGHT_GAP - st::TOOLBAR_PX).max(0.0)
    } else {
        0.0
    };
    // Vollbild: Fährt die Maus nach oben, blendet macOS Menü- und Titelleiste über dem Inhalt
    // ein (`top` > 0, die View läuft dann von selbst neu). Den Inhalt darunter schieben, statt
    // die Bedienleiste zu verdecken.
    let top = insets.top;
    let (w, h) = cx.window_size();
    let m = Metrics::of(s, (w, h - top), traffic_lights);
    let side = if m.sidebar_open {
        voice_panel(s, &m)
    } else {
        voice_rail(s, &m)
    };
    col()
        .w_full()
        .h_full()
        .pt(top)
        .fill(rgb(st::BG))
        .child(toolbar(s, &m))
        .child(progress_row(s, &m))
        .child(row().w_full().h(m.body_h).child(side).child(stage(s, &m)))
        // Drag-and-drop irgendwo aufs Fenster: eine MIDI-Datei öffnet den Song, eine SoundFont
        // kommt in den Ordner und wird genommen; andere Dateien prallen ab.
        .accepts_extensions(&DROP_EXTENSIONS)
        .on_drop_files(|s: &mut State, files, _| {
            if let Some(path) = files.first() {
                if soundfonts::is_soundfont(path) {
                    s.add_soundfont(path);
                } else {
                    s.open_song(path);
                }
            }
        })
}

/// Dialog „SoundFont hinzufügen…“: eine `.sf2` in den Ordner kopieren und nehmen.
pub fn add_soundfont_dialog(_: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "SoundFont hinzufügen".into(),
        ..Default::default()
    }
    .filter("SoundFont", &soundfonts::EXTENSIONS);
    tx.open_files(options, |s: &mut State, result, _| match result {
        Ok(Some(files)) => {
            if let Some(path) = files.first() {
                s.add_soundfont(path);
            }
        }
        Ok(None) => {}
        Err(e) => eprintln!("Dialog: {e:?}"),
    });
}

/// Dialog „Öffnen…“ für eine MIDI-Datei (Button, Startbildschirm, Menü Ablage).
pub fn open_dialog(_: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Song öffnen".into(),
        ..Default::default()
    }
    .filter("MIDI", &MIDI_EXTENSIONS);
    tx.open_files(options, |s: &mut State, result, _| match result {
        Ok(Some(files)) => {
            if let Some(path) = files.first() {
                s.open_song(path);
            }
        }
        Ok(None) => {}
        Err(e) => s.song_notice = Some(format!("Dialog: {e}")),
    });
}

// ─────────── Bausteine ───────────

/// Quadratischer Icon-Button ohne Fläche (Hover hellt auf), mit Tooltip = Label.
fn icon_button(
    key: impl Into<String>,
    label: impl Into<String>,
    ic: &'static Icon,
    size: f32,
    color: u32,
) -> El {
    let label = label.into();
    el().key(key.into())
        .role("button")
        .label(label.clone())
        .help(label)
        .focusable(true)
        .size(size, size)
        .radius(st::RADIUS_CONTROL)
        .center()
        .hover(rgba(st::WHITE, st::HOVER_ALPHA))
        .child(icon(ic, st::ICON).color(rgb(color)))
}

/// Icon-Schalter (Rolle `switch`): an = `on_icon` in `on_color`, aus = `off_icon` gedämpft.
fn icon_toggle(
    key: impl Into<String>,
    label: impl Into<String>,
    on: bool,
    (on_icon, off_icon): (&'static Icon, &'static Icon),
    on_color: u32,
) -> El {
    let (ic, color) = if on {
        (on_icon, on_color)
    } else {
        (off_icon, st::MUTED_ICON)
    };
    icon_button(key, label, ic, st::SMALL_BTN, color)
        .role("switch")
        .checked(on)
}

fn divider() -> El {
    el().size(1.0, 20.0).fill(rgb(st::CONTROL_BORDER))
}
