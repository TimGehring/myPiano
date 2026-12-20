//! SVG-Icons der Bedienleiste und Seitenleiste (auch Warte-Modus und MIDI-Keyboard), 16-pt-Raster, Strich 1,5 pt (wie Runes
//! Beispiel `cursed-settings`). Gefärbt wird mit `.color()` (`currentColor`).

use rune::Icon;

macro_rules! stroke_icon {
    ($name:ident, $id:literal, $body:literal) => {
        pub static $name: Icon = Icon {
            name: $id,
            view: 16.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>"
            ),
        };
    };
}

stroke_icon!(
    FOLDER,
    "mypiano-folder",
    r#"<path d="M2 4.75C2 3.92 2.67 3.25 3.5 3.25H6.2L7.7 4.75H12.5C13.33 4.75 14 5.42 14 6.25V11.25C14 12.08 13.33 12.75 12.5 12.75H3.5C2.67 12.75 2 12.08 2 11.25Z"/>"#
);

// Menü-Knopf ohne natives Menü (Windows): drei Striche.
stroke_icon!(
    MENU,
    "mypiano-menu",
    r#"<path d="M2.75 4.25H13.25 M2.75 8H13.25 M2.75 11.75H13.25"/>"#
);

/// Zum Anfang: Strich links, Dreieck nach links.
pub static SKIP_BACK: Icon = Icon {
    name: "mypiano-skip-back",
    view: 16.0,
    body: r#"<path d="M3.5 3.5V12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><path d="M12.5 3.9V12.1C12.5 12.6 11.95 12.9 11.53 12.63L5.6 8.53C5.23 8.28 5.23 7.72 5.6 7.47L11.53 3.37C11.95 3.1 12.5 3.4 12.5 3.9Z" fill="currentColor"/>"#,
};

pub static PLAY: Icon = Icon {
    name: "mypiano-play",
    view: 16.0,
    body: r#"<path d="M5 3.4V12.6C5 13.1 5.55 13.4 5.97 13.13L13.07 8.53C13.45 8.28 13.45 7.72 13.07 7.47L5.97 2.87C5.55 2.6 5 2.9 5 3.4Z" fill="currentColor"/>"#,
};

pub static PAUSE: Icon = Icon {
    name: "mypiano-pause",
    view: 16.0,
    body: r#"<path d="M4.25 3.75C4.25 3.2 4.7 2.75 5.25 2.75H6C6.55 2.75 7 3.2 7 3.75V12.25C7 12.8 6.55 13.25 6 13.25H5.25C4.7 13.25 4.25 12.8 4.25 12.25Z M9 3.75C9 3.2 9.45 2.75 10 2.75H10.75C11.3 2.75 11.75 3.2 11.75 3.75V12.25C11.75 12.8 11.3 13.25 10.75 13.25H10C9.45 13.25 9 12.8 9 12.25Z" fill="currentColor"/>"#,
};

stroke_icon!(
    LOOP,
    "mypiano-loop",
    r#"<path d="M2.75 7.25V6.75C2.75 5.37 3.87 4.25 5.25 4.25H13.25M10.75 1.75L13.25 4.25L10.75 6.75M13.25 8.75V9.25C13.25 10.63 12.13 11.75 10.75 11.75H2.75M5.25 9.25L2.75 11.75L5.25 14.25"/>"#
);

stroke_icon!(
    EYE,
    "mypiano-eye",
    r#"<path d="M1.75 8C1.75 8 4 3.75 8 3.75C12 3.75 14.25 8 14.25 8C14.25 8 12 12.25 8 12.25C4 12.25 1.75 8 1.75 8Z"/><circle cx="8" cy="8" r="2"/>"#
);

stroke_icon!(
    EYE_OFF,
    "mypiano-eye-off",
    r#"<path d="M1.75 8C1.75 8 4 3.75 8 3.75C12 3.75 14.25 8 14.25 8C14.25 8 12 12.25 8 12.25C4 12.25 1.75 8 1.75 8Z"/><circle cx="8" cy="8" r="2"/><path d="M2.5 2.5L13.5 13.5"/>"#
);

stroke_icon!(
    SPEAKER,
    "mypiano-speaker",
    r#"<path d="M2.25 6.25V9.75H4.75L8.25 12.75V3.25L4.75 6.25Z"/><path d="M10.75 5.75C11.9 6.9 11.9 9.1 10.75 10.25M12.75 3.75C15 6 15 10 12.75 12.25"/>"#
);

stroke_icon!(
    SPEAKER_OFF,
    "mypiano-speaker-off",
    r#"<path d="M2.25 6.25V9.75H4.75L8.25 12.75V3.25L4.75 6.25Z"/><path d="M10.75 6.25L14.25 9.75M14.25 6.25L10.75 9.75"/>"#
);

stroke_icon!(
    SIDEBAR,
    "mypiano-sidebar",
    r#"<path d="M3.5 2.75H12.5C13.33 2.75 14 3.42 14 4.25V11.75C14 12.58 13.33 13.25 12.5 13.25H3.5C2.67 13.25 2 12.58 2 11.75V4.25C2 3.42 2.67 2.75 3.5 2.75Z M6.25 2.75V13.25"/>"#
);

// Entfernen (aus der Liste „Zuletzt geöffnet“).
stroke_icon!(
    CLOSE,
    "mypiano-close",
    r#"<path d="M4.5 4.5L11.5 11.5M11.5 4.5L4.5 11.5"/>"#
);

/// MIDI-Keyboard (Gerät in der Bedienleiste): Tastatur von oben, zwei schwarze Tasten.
pub static KEYBOARD: Icon = Icon {
    name: "mypiano-keyboard",
    view: 16.0,
    body: concat!(
        r#"<g fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">"#,
        r#"<rect x="1.75" y="3.25" width="12.5" height="9.5" rx="1.5"/><path d="M6 9V12.75M10 9V12.75"/>"#,
        "</g>",
        r#"<path d="M4.75 3.25H7.25V9H4.75ZM8.75 3.25H11.25V9H8.75Z" fill="currentColor"/>"#
    ),
};

// Warte-Modus: Sanduhr.
stroke_icon!(
    WAIT,
    "mypiano-wait",
    r#"<path d="M4 2.25H12M4 13.75H12M5 2.25C5 5.25 8 6 8 8C8 10 5 10.75 5 13.75M11 2.25C11 5.25 8 6 8 8C8 10 11 10.75 11 13.75"/>"#
);

// Erster Start: Pfeil nach oben aus einer Schale (Ablagefläche), wie im Mockup.
stroke_icon!(
    UPLOAD,
    "mypiano-upload",
    r#"<path d="M8 10.5V2.75"/><path d="M4.75 6L8 2.75L11.25 6"/><path d="M2.75 10.5V12.5C2.75 12.9 3.1 13.25 3.5 13.25H12.5C12.9 13.25 13.25 12.9 13.25 12.5V10.5"/>"#
);

// ─────────── Touch (iPad) ───────────

// ☰ „Stimmen & Üben“: drei Striche, der mittlere kürzer (Mockup iPad).
stroke_icon!(
    PANEL,
    "mypiano-panel",
    r#"<path d="M2.75 4H13.25 M2.75 8H9.75 M2.75 12H13.25"/>"#
);

// Tempo-Knopf: Tacho (Bogen mit Zeiger).
stroke_icon!(
    GAUGE,
    "mypiano-gauge",
    r#"<path d="M8 8.75L10.75 6 M2.75 12A5.25 5.25 0 1 1 13.25 12"/>"#
);

// Lautsprecher mit Wellen (rechts am großen Lautstärke-Regler).
stroke_icon!(
    SPEAKER_LOUD,
    "mypiano-speaker-loud",
    r#"<path d="M7.25 3.5L4.25 6H2.25V10H4.25L7.25 12.5Z M10 6A2.75 2.75 0 0 1 10 10 M12 4A5.5 5.5 0 0 1 12 12"/>"#
);
