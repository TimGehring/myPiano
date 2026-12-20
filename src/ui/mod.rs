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
use crate::platform;
use crate::song::mix::Preset;
use crate::soundfonts;
use crate::style::{self as st, rgb, rgba};
use crate::theory::note_label;
use crate::{
    DROP_EXTENSIONS, InfoTopic, MIDI_EXTENSIONS, ProgressDrag, RecentItem, RollNote, State,
    voice_looks,
};

// Bausteine der View nach Bereichen; `view` unten setzt sie zusammen.
mod aids;
pub mod hint;
mod keyboard;
mod menus;
mod progress;
mod roll;
mod shortcuts;
mod sidebar;
mod start_screen;
mod toolbar;
mod touch;
mod welcome;

pub use hint::{Hint, emphasized, hint_box, hinted, plain_text};
use keyboard::*;
pub use menus::*;
use progress::*;
use roll::*;
#[cfg(test)]
pub use shortcuts::shortcut_rows;
use shortcuts::*;
#[cfg(test)]
pub use sidebar::practice_context;
use sidebar::*;
use start_screen::*;
#[cfg(test)]
pub use toolbar::wait_hint;
use toolbar::*;
use welcome::*;

/// Was die View aus Fenstergröße und Zustand ableitet (eine Stelle für alle Maße).
struct Metrics {
    window_w: f32,
    /// Freiraum links in der Bedienleiste für die Ampel (0 im Vollbild und ohne Ampel).
    traffic_lights: f32,
    /// Freiraum rechts für die Fensterknöpfe, die Rune auf Windows über die Leiste zeichnet
    /// (`chrome_insets().trailing`, abzüglich des Innenabstands der Leiste; auf macOS 0).
    caption_buttons: f32,
    /// Breite, nach der die Bedienleiste entscheidet, was wegfällt (`style::HIDE_*`, schmal):
    /// das Fenster abzüglich der Fensterknöpfe, doppelt, weil die Wiedergabe-Gruppe in der
    /// Mitte bleibt und die rechte Hälfte allein sie trägt. Auf macOS = `window_w`.
    toolbar_w: f32,
    /// Schmale Bedienleiste (`style::is_narrow(toolbar_w)`), auf macOS = `narrow`.
    toolbar_narrow: bool,
    narrow: bool,
    sidebar_open: bool,
    /// Höhe unter Bedien- und Fortschrittsleiste.
    body_h: f32,
    stage_w: f32,
    roll_h: f32,
    chord_h: f32,
    keyboard_h: f32,
    /// Höhe der schwarzen Tasten (Mac: `keyboard_h × BLACK_KEY_H`).
    black_key_h: f32,
    keys: KeyLayout,
    /// Touch-Oberfläche (iPad, [`State::touch`]); `false`: alles wie am Mac.
    touch: bool,
    /// Stufe der Touch-Bedienleiste nach Breite.
    bar: TouchBar,
    /// Sicherer Bereich `[oben, rechts, unten, links]` (nur Touch, sonst 0).
    safe: [f32; 4],
    /// Hauptbereich (Touch): Innenabstand oben, seitlich, unten.
    main_pad: [f32; 3],
}

/// Stufen der Touch-Bedienleiste nach Breite (`docs/design/ipad-touch.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchBar {
    /// Quer (≥ 1000 pt): alles, Tempo-Knopf mit Icon, Keyboard-Chip mit Namen.
    Full,
    /// Hochformat: Tempo-Knopf nur „75 %“, Keyboard-Chip nur Punkt und Icon.
    Compact,
    /// Split View ab 590 pt: dazu ohne Songtitel, Zeit nur aktuell.
    Reduced,
    /// Darunter: nur ☰, Play/Pause, Zeit; der Rest steht im Panel.
    Minimal,
}

impl TouchBar {
    pub fn of(width: f32) -> TouchBar {
        if width >= st::TOUCH_FULL_W {
            TouchBar::Full
        } else if width >= st::TOUCH_COMPACT_W {
            TouchBar::Compact
        } else if width >= st::TOUCH_REDUCED_W {
            TouchBar::Reduced
        } else {
            TouchBar::Minimal
        }
    }
}

impl Metrics {
    fn of(s: &State, (w, h): (f32, f32), traffic_lights: f32, caption_buttons: f32) -> Metrics {
        let narrow = st::is_narrow(w);
        let toolbar_w = if caption_buttons > 0.0 {
            w - 2.0 * (caption_buttons + st::CAPTION_BUTTONS_GAP)
        } else {
            w
        };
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
            caption_buttons,
            toolbar_w,
            toolbar_narrow: st::is_narrow(toolbar_w),
            narrow,
            sidebar_open: open,
            body_h,
            stage_w,
            roll_h,
            chord_h,
            keyboard_h,
            black_key_h: keyboard_h * st::BLACK_KEY_H,
            keys,
            touch: false,
            bar: TouchBar::Full,
            safe: [0.0; 4],
            main_pad: [st::MAIN_PADDING; 3],
        }
    }

    /// iPad (`docs/design/ipad-touch.md`, quer 1194 × 834): sicherer Bereich oben, Bedienleiste
    /// 64 pt, Fortschrittsleiste 56 pt, Hauptbereich mit Innenabstand 12/16/16 und Abständen
    /// 6 pt, Akkordzeile 52 pt, Klaviatur 170 pt (schwarze Tasten 104 pt). Keine Seitenleiste:
    /// Roll und Klaviatur nutzen die volle Breite. Unten mindestens der Home-Indikator frei.
    fn touch(s: &State, (w, h): (f32, f32), safe: [f32; 4]) -> Metrics {
        let inner_w = (w - safe[1] - safe[3]).max(0.0);
        let stage_w = (inner_w - 2.0 * st::TOUCH_MAIN_PX).max(200.0);
        let keys = KeyLayout::fit_zoomed(
            s.timeline.range,
            s.timeline.note_span,
            stage_w,
            st::MIN_WHITE_KEY_W,
            st::MAX_WHITE_KEY_W,
        );
        let main_pad = [
            st::TOUCH_MAIN_PT,
            st::TOUCH_MAIN_PX,
            st::TOUCH_MAIN_PB.max(safe[2]),
        ];
        let body_h = (h - safe[0] - st::TOUCH_TOOLBAR_H - st::TOUCH_PROGRESS_H).max(0.0);
        let roll_h = (body_h
            - main_pad[0]
            - main_pad[2]
            - 2.0 * st::TOUCH_MAIN_GAP
            - st::TOUCH_CHORD_H
            - st::TOUCH_KEYBOARD_H)
            .max(st::MIN_ROLL_H);
        Metrics {
            window_w: inner_w,
            traffic_lights: 0.0,
            caption_buttons: 0.0,
            toolbar_w: inner_w,
            toolbar_narrow: inner_w < st::TOUCH_FULL_W,
            narrow: st::is_narrow(inner_w),
            sidebar_open: false,
            body_h,
            stage_w,
            roll_h,
            chord_h: st::TOUCH_CHORD_H,
            keyboard_h: st::TOUCH_KEYBOARD_H,
            black_key_h: st::TOUCH_BLACK_KEY_H,
            keys,
            touch: true,
            bar: TouchBar::of(inner_w),
            safe,
            main_pad,
        }
    }
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    s.view_builds.set(s.view_builds.get() + 1);
    crate::perf::view_built();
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
    // Windows: Rune zeichnet Minimieren/Maximieren/Schließen rechts über die Leiste und meldet
    // ihre Breite in `trailing` (macOS: 0).
    let caption_buttons = (insets.trailing - st::TOOLBAR_PX).max(0.0);
    let (w, h) = cx.window_size();
    if s.touch {
        let safe = s.tap.preview_safe_area.unwrap_or_else(|| cx.safe_area());
        return touch::touch_view(s, &Metrics::touch(s, (w, h), safe), (w, h));
    }
    let m = Metrics::of(s, (w, h - top), traffic_lights, caption_buttons);
    // Erster Start: Willkommen statt Seitenleiste und Startbildschirm (Fortschrittsleiste und
    // Klaviatur hätten ohne Song nichts zu zeigen).
    let body = if s.welcome_shown() {
        welcome_screen(s, &m)
    } else {
        let side = if m.sidebar_open {
            voice_panel(s, &m)
        } else {
            voice_rail(s, &m)
        };
        col()
            .w_full()
            .child(progress_row(s, &m))
            .child(row().w_full().h(m.body_h).child(side).child(stage(s, &m)))
    };
    let mut root = col()
        .w_full()
        .h_full()
        .pt(top)
        .fill(rgb(st::BG))
        .child(toolbar(s, &m))
        .child(body);
    if s.shortcuts_open {
        root = root.child(shortcuts_overlay(s, (w, h)));
    }
    // Tooltips (siehe `hint`) liegen über allem, auch über der Übersicht.
    drop_target(
        root.child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .overlay_target(hint::HINT_LAYER),
        ),
    )
}

/// Drag-and-drop irgendwo aufs Fenster: eine MIDI-Datei öffnet den Song, eine SoundFont kommt
/// in den Ordner und wird genommen; andere Dateien prallen ab.
fn drop_target(root: El) -> El {
    root.accepts_extensions(&DROP_EXTENSIONS)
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

/// Größen der Bedienelemente in Seitenleiste (Mac) und Panel (Touch): Segmente, kleine Knöpfe,
/// „i“, Zeilen der Übe-Hilfen. Am Mac genau die Werte von vorher.
#[derive(Clone, Copy)]
pub(super) struct Ctl {
    pub touch: bool,
    /// Abstand der Abschnitte links/rechts und oben (Mac: in der Seitenleiste; Touch: das
    /// Panel hat eigenen Innenabstand).
    pub mx: f32,
    pub mt: f32,
}

impl Ctl {
    pub const DESK: Ctl = Ctl {
        touch: false,
        mx: 16.0,
        mt: 14.0,
    };
    pub const TOUCH: Ctl = Ctl {
        touch: true,
        mx: 0.0,
        mt: 0.0,
    };
}

/// Tooltip an einem ausgegrauten Element. Am Mac wie [`hinted`] (Hover erreicht auch
/// ausgegraute Elemente). Touch: Langer Druck erreicht ausgegraute Elemente nicht, deshalb
/// hört eine Hülle ohne eigenen Schlüssel darauf.
fn hinted_disabled(el: El, s: &State, key: &str, hint: Hint) -> El {
    if s.touch {
        hinted(rune::el().child(el), s, key, hint)
    } else {
        hinted(el, s, key, hint)
    }
}

/// Quadratischer Icon-Button ohne Fläche (Hover hellt auf), mit Tooltip = Label (im
/// Hinweis-Stil, [`hinted`]).
fn icon_button(
    s: &State,
    key: impl Into<String>,
    label: impl Into<String>,
    ic: &'static Icon,
    size: f32,
    color: u32,
) -> El {
    let label = label.into();
    let key = key.into();
    let btn = bare_icon_button(&key, &label, ic, size, color);
    hinted(btn, s, &key, Hint::short(label))
}

/// [`icon_button`] ohne Tooltip (der Aufrufer gibt einen eigenen).
fn bare_icon_button(key: &str, label: &str, ic: &'static Icon, size: f32, color: u32) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .size(size, size)
        .radius(st::RADIUS_CONTROL)
        .center()
        .hover(rgba(st::WHITE, st::HOVER_ALPHA))
        .child(icon(ic, st::ICON).color(rgb(color)))
}

/// Icon-Schalter (Rolle `switch`): an = `on_icon` in `on_color`, aus = `off_icon` gedämpft.
fn icon_toggle(
    s: &State,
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
    icon_button(s, key, label, ic, st::SMALL_BTN, color)
        .role("switch")
        .checked(on)
}

fn divider() -> El {
    el().size(1.0, 20.0).fill(rgb(st::CONTROL_BORDER))
}
