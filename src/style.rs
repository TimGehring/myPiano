//! Design-Tokens aus `docs/design/ui-redesign.md` (Schritt 7): Farben, Radien, Schriften, Maße,
//! Stimmenpalette und die kleinen Regeln, die daran hängen. Die View (`ui`) nimmt Farben und
//! Maße nur von hier, keine Hex-Werte in `ui.rs`.
//!
//! Farben stehen als `0xRRGGBB` (sRGB), weil `rune::Color::srgb` kein `const fn` ist;
//! [`rgb`] macht daraus eine `Color`.

use rune::{Color, TextStyle};

use crate::hands::Hand;

// ─────────── Farben ───────────

/// Fenster.
pub const BG: u32 = 0x0e0f12;
/// Bedienleiste, Seitenleiste, Roll-Fläche.
pub const SURFACE: u32 = 0x121418;
/// Buttons, ausgewählte Zeile, ausgewähltes Segment.
pub const SURFACE_2: u32 = 0x1a1d22;
/// Trennlinien.
pub const BORDER: u32 = 0x1d2026;
/// Rahmen von Buttons und Controls.
pub const CONTROL_BORDER: u32 = 0x2a2e36;
/// Primärtext.
pub const TEXT: u32 = 0xe8eaed;
/// Sekundärtext (≥ 4,5 : 1 auf `SURFACE`).
pub const TEXT_2: u32 = 0x9aa0a6;
/// Notenanzahl, Nebeninfos, Gesamtdauer, nächster Akkord.
pub const TEXT_3: u32 = 0x858b94;
/// Ausgeschaltete Icons.
pub const MUTED_ICON: u32 = 0x6f757e;
/// Akzent, nur für UI-Zustände (Loop aktiv, Tempo-Regler), nie für Stimmen.
pub const ACCENT: u32 = 0x9db8ff;
pub const ACCENT_SURFACE: u32 = 0x1b2a47;
pub const ACCENT_BORDER: u32 = 0x3a5ea8;
/// Play/Pause: helle Fläche, dunkles Icon.
pub const PRIMARY_BTN: u32 = 0xf2f3f5;
pub const PRIMARY_BTN_TEXT: u32 = BG;
/// Klaviatur.
pub const KEY_WHITE: u32 = 0xf4f2ee;
pub const KEY_WHITE_BORDER: u32 = 0xc9c6bf;
pub const KEY_BLACK: u32 = 0x1b1c20;
/// Beschriftung „C4“ auf weißen Tasten. Nicht in der Spezifikation: dunkles Grau mit
/// ≥ 4,5 : 1 auf [`KEY_WHITE`] (`MUTED_ICON` hätte nur 4,3 : 1).
pub const KEY_LABEL: u32 = 0x5f646c;
/// Notenname auf einem Balken.
pub const NOTE_LABEL: u32 = BG;
/// Notenname auf abgedunkelten Balken (schwarze Tasten), wenn er dort mehr Kontrast hat als
/// [`NOTE_LABEL`]. Ergänzung zur Spezifikation: #0e0f12 erreicht auf den ~35 % dunkleren
/// Balken nur 3,3–5,6 : 1, die bessere der beiden Farben mit [`BLACK_KEY_PALETTE`] überall
/// ≥ 4,6 : 1.
pub const NOTE_LABEL_LIGHT: u32 = WHITE;
/// Hinweise über der Roll („Lädt Klänge…“, Fehler). Nicht in der Spezifikation: gedämpftes
/// Bernstein, damit sie weder wie Akzent noch wie eine Stimme aussehen.
pub const NOTICE_BG: u32 = 0x3a2a12;
pub const NOTICE_TEXT: u32 = 0xffc266;

/// MIDI-Keyboard (Schritt 10): Feedback eines Anschlags auf der Taste, richtig und falsch.
/// Mittlere Helligkeit, damit beide auf weißen **und** schwarzen Tasten ≥ 3 : 1 erreichen
/// (WCAG 1.4.11, Nicht-Text-Kontrast); kräftiger und dunkler als die Stimmen-Grün/-Rot der
/// Palette, damit sie nicht wie ein Glow aussehen. Die Tastenbeschriftung darauf wählt
/// [`label_on`] (Weiß auf Rot 4,66 : 1, Dunkel auf Grün 4,87 : 1); dafür ist das Rot etwas
/// dunkler als 0xe0383e, auf dem weder Weiß noch Dunkel 4,5 : 1 erreichte.
pub const FEEDBACK_OK: u32 = 0x1f9d55;
pub const FEEDBACK_WRONG: u32 = 0xd9343a;
/// Kontur einer gedrückten Taste: Ring außen weiß, innen dunkel. Ein weißer Rahmen allein wäre
/// auf weißen Tasten unsichtbar, ein dunkler auf schwarzen; zusammen tragen sie auf beiden und
/// über jedem Glow.
pub const PRESSED_RING_OUTER: u32 = WHITE;
pub const PRESSED_RING_INNER: u32 = BG;
/// Breite der beiden Ringe (Punkte).
pub const PRESSED_RING_W: f32 = 2.0;
pub const PRESSED_RING_INNER_W: f32 = 1.5;
/// Gerätename in der Bedienleiste: höchstens so breit (gekürzt mit „…“).
pub const DEVICE_MAX_W: f32 = 140.0;

// ─────────── Erklären & Orientierung (Schritt 14, `docs/design/ux-pass-2.md`) ───────────

/// Hinweis-Stil (Tooltip und Info-Box, Regel 4): Fläche, Rand, Text der zweiten Zeile.
pub const HINT_BG: u32 = 0x23262d;
pub const HINT_BORDER: u32 = 0x3a3f48;
/// Zweite Zeile eines Hinweises („was tun“), auch Beschreibungen in der Tastenkürzel-Übersicht
/// und „APP“. Aus dem Mockup: heller als `TEXT_2`, damit sie auf `HINT_BG` gut lesbar bleibt.
pub const HINT_TEXT: u32 = 0xc9ccd1;
pub const HINT_RADIUS: f32 = 8.0;
pub const HINT_PX: f32 = 12.0;
pub const HINT_PY: f32 = 10.0;
pub const HINT_MAX_W: f32 = 360.0;
/// Schatten `0 8 24 rgba(0,0,0,.4)`.
pub const HINT_SHADOW_Y: f32 = 8.0;
pub const HINT_SHADOW_BLUR: f32 = 24.0;
pub const HINT_SHADOW_ALPHA: f32 = 0.4;
/// Abstand zwischen Element und Tooltip.
pub const HINT_GAP: f32 = 6.0;
/// So lange ruht die Maus, bevor ein Tooltip erscheint (wie AppKit, etwas kürzer).
pub const HINT_DELAY_S: f64 = 0.5;
/// Erste Zeile fett („was“), zweite normal („was tun“), 12 pt.
pub const HINT_TITLE: TextStyle = TextStyle::new(12.0, 600.0);
pub const HINT_BODY: TextStyle = TextStyle::new(12.0, 400.0);

/// Kontext-Satz unter dem Übemodus: eigene Box, `TEXT_2`, wichtige Wörter fett in `TEXT`.
pub const CONTEXT_BG: u32 = 0x15171b;
/// „i“-Knopf (rund, 22 pt): Rand wie der Hinweis, aktiv auf Akzentfläche.
pub const INFO_BTN: f32 = 22.0;
/// Text im aktiven „i“-Knopf (Mockup).
pub const ACCENT_TEXT: u32 = 0xc7d6ff;

/// Keyboard-Chip in der Bedienleiste (Tabelle in Abschnitt 1): Punkt, Fläche, Rand, Text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChipLook {
    pub dot: u32,
    pub bg: u32,
    pub border: u32,
    pub text: u32,
}

/// Neutral: kein Eingang (grauer Punkt).
pub const CHIP_NONE: ChipLook = ChipLook {
    dot: MUTED_ICON,
    bg: SURFACE_2,
    border: CONTROL_BORDER,
    text: HINT_TEXT,
};
/// Verbunden: grüner Punkt, sonst wie heute (`TEXT_2`). Grün aus der Stimmenpalette, hell
/// genug für ≥ 3 : 1 auf `SURFACE_2` (Nicht-Text-Kontrast).
pub const CHIP_CONNECTED: ChipLook = ChipLook {
    dot: 0x6bcb77,
    bg: SURFACE_2,
    border: CONTROL_BORDER,
    text: TEXT_2,
};
/// Eingang erkannt, noch keine Taste: gelb.
pub const CHIP_PRESS_KEY: ChipLook = ChipLook {
    dot: 0xf7d154,
    bg: 0x2a2614,
    border: 0x5c5226,
    text: 0xf3e3a1,
};
/// Klangquelle lädt: Akzent.
pub const CHIP_LOADING: ChipLook = ChipLook {
    dot: ACCENT,
    bg: ACCENT_SURFACE,
    border: ACCENT_BORDER,
    text: ACCENT_TEXT,
};
/// MIDI-Ausgang getrennt: rot.
pub const CHIP_LOST: ChipLook = ChipLook {
    dot: 0xff7a6b,
    bg: 0x2c1614,
    border: 0x6b2f2a,
    text: 0xffc2ba,
};
pub const CHIP_DOT: f32 = 8.0;
/// Warte-Schalter ohne (bestätigtes) Keyboard: gedimmt, ohne Rahmenfarbe.
pub const WAIT_DIMMED: u32 = 0x4a4f57;

/// Rollen-Etiketten „DU“/„APP“ in der Stimmenliste: 10 pt fett, Radius 4.
pub const ROLE_TAG: TextStyle = TextStyle::new(10.0, 700.0);
pub const ROLE_TAG_RADIUS: f32 = 4.0;
/// Text auf „DU“ (Fläche = Stimmfarbe).
pub const ROLE_TAG_DARK: u32 = BG;

/// Erster Start: Karten (hervorgehoben = Schritt „jetzt“), Ablagefläche, Titel.
pub const WELCOME_MAX_W: f32 = 1120.0;
pub const WELCOME_CARD_BG: u32 = SURFACE;
pub const WELCOME_CARD_BORDER: u32 = BORDER;
pub const WELCOME_CURRENT_BG: u32 = 0x16192a;
pub const WELCOME_CURRENT_BORDER: u32 = ACCENT_BORDER;
pub const WELCOME_NUMBER: f32 = 28.0;
pub const WELCOME_CARD_RADIUS: f32 = 12.0;
pub const DROP_ZONE_H: f32 = 220.0;
pub const DROP_ZONE_RADIUS: f32 = 14.0;
pub const DROP_ZONE_BORDER: u32 = HINT_BORDER;
/// Unter dieser Breite des Inhalts stehen die drei Karten untereinander.
pub const WELCOME_CARDS_ROW_MIN_W: f32 = 760.0;
pub const WELCOME_TITLE: TextStyle = TextStyle::new(32.0, 700.0);
pub const WELCOME_SUBTITLE: TextStyle = TextStyle::new(15.0, 400.0);
pub const CARD_TITLE: TextStyle = TextStyle::new(15.0, 600.0);

/// Tastenkürzel-Übersicht: abgedunkeltes Fenster, Karte, Tastenkappen, Gruppen-Überschrift.
pub const SCRIM: u32 = 0x08090b;
pub const SCRIM_ALPHA: f32 = 0.92;
pub const SHORTCUTS_W: f32 = 720.0;
pub const SHORTCUTS_BG: u32 = 0x16181d;
pub const SHORTCUTS_RADIUS: f32 = 14.0;
pub const KEYCAP_BG: u32 = 0x1f2228;
pub const KEYCAP_BORDER: u32 = HINT_BORDER;
pub const GROUP_HEADING: TextStyle = TextStyle::new(11.0, 600.0);
pub const DIALOG_TITLE: TextStyle = TextStyle::new(20.0, 700.0);
pub const KEYCAP: TextStyle = TextStyle::new(12.0, 600.0);

/// Reines Weiß und Schwarz, nur mit Deckkraft verwendet (Überlagerungen, Linien, Streifen).
pub const WHITE: u32 = 0xffffff;
pub const BLACK: u32 = 0x000000;

/// Führungslinien in der Roll: weiß mit dieser Deckkraft an jeder weißen Taste, stärker an C.
pub const GUIDE_ALPHA: f32 = 0.035;
pub const GUIDE_C_ALPHA: f32 = 0.10;
/// Fortschrittsleiste: Loop-Bereich (Akzent) und gespielter Teil (weiß) als Deckkraft.
pub const LOOP_FILL_ALPHA: f32 = 0.18;
pub const PLAYED_ALPHA: f32 = 0.06;
/// Ausgeschalteter Loop auf der Leiste (nicht in der Spezifikation): neutral statt Akzent.
pub const LOOP_OFF_ALPHA: f32 = 0.07;
/// Taktstriche auf der Leiste (nicht in der Spezifikation): `MUTED_ICON` mit dieser Deckkraft.
pub const TICK_ALPHA: f32 = 0.55;
/// Abschnitt mit eigenem Trennpunkt der Hände: Strich unten in der Fortschrittsleiste
/// (Schritt 18), deckend über Loop-Bereich und Taktstrichen. Kontrast ≥ 3 : 1 auf der Leiste,
/// dem Loop-Bereich (an und aus) und dem gespielten Teil (Test
/// `hand_section_marks_stand_out_on_the_progress_bar`).
pub const HAND_SECTION: u32 = TEXT_2;
pub const HAND_SECTION_H: f32 = 3.0;
/// Rand eines Balkens, dessen Hand von Hand gesetzt ist (Klick in der Roll, Schritt 18).
pub const EDITED_BAR_ALPHA: f32 = 0.8;
pub const EDITED_BAR_BORDER: f32 = 1.5;
/// Hover über transparenten Icon-Buttons (nicht in der Spezifikation): weiß, 5 %.
pub const HOVER_ALPHA: f32 = 0.05;
/// Hover über dem hellen Play-Button: schwarz, 8 %.
pub const PRIMARY_HOVER_ALPHA: f32 = 0.08;
/// Farbpunkt einer ausgeblendeten Stimme.
pub const HIDDEN_DOT_ALPHA: f32 = 0.55;
/// Streifen auf Balken ab Stimme 17: schwarz mit dieser Deckkraft (über dunklem Grund
/// unsichtbar, falls ein Streifen über eine abgerundete Ecke ragt).
pub const STRIPE_ALPHA: f32 = 0.28;

pub fn rgb(c: u32) -> Color {
    Color::srgb(c)
}

pub fn rgba(c: u32, alpha: f32) -> Color {
    Color::srgb(c).alpha(alpha)
}

// ─────────── Stimmenpalette ───────────

/// 16 Stimmenfarben, Reihenfolge = Zuweisung (Index = `Song::voices`).
pub const VOICE_PALETTE: [u32; 16] = [
    0x5b9bff, 0xff9f43, 0x2ec4b6, 0xff6b9a, 0xf7d154, 0xa78bfa, 0x6bcb77, 0xff7a6b, 0x4fd1e8,
    0xc4e05a, 0xe36bff, 0xffc08a, 0x8ab4ff, 0x7fe0c2, 0xffa3c7, 0xd4b8ff,
];

/// Balken auf schwarzen Tasten: dieselbe Farbe, ~35 % dunkler, pro Farbe so gewählt, dass der
/// Notenname (dunkel oder weiß, siehe [`note_label_rgb`]) mindestens 4,6 : 1 erreicht. Faktor
/// je Kanal möglichst nah an 0,65: 0,64 für Orange (2) und Grün (7), 0,66 für Rosa (15), sonst
/// 0,65. Mit fest 0,65 kam Grün nur auf 4,499 : 1.
pub const BLACK_KEY_PALETTE: [u32; 16] = [
    0x3b65a6, 0xa3662b, 0x1e7f76, 0xa64664, 0xa18837, 0x6d5aa2, 0x44824c, 0xa64f46, 0x338897,
    0x7f923a, 0x9446a6, 0xa67d5a, 0x5a75a6, 0x53927e, 0xa86c83, 0x8a78a6,
];

/// Farbe einer Stimme (Farbpunkt, Glow, Balken auf weißen Tasten). Ab Stimme 17 wiederholt.
pub fn voice_rgb(voice: usize) -> u32 {
    VOICE_PALETTE[voice % VOICE_PALETTE.len()]
}

/// Ab Stimme 17 (Index 16) wiederholt sich die Palette; diese Balken sind diagonal gestreift.
pub fn is_striped(voice: usize) -> bool {
    voice >= VOICE_PALETTE.len()
}

/// Balkenfarbe einer Note: Farbe der Stimme, auf schwarzen Tasten abgedunkelt.
pub fn bar_rgb(voice: usize, black_key: bool) -> u32 {
    if black_key {
        BLACK_KEY_PALETTE[voice % BLACK_KEY_PALETTE.len()]
    } else {
        voice_rgb(voice)
    }
}

// ─────────── Hände (Schritt 13) ───────────

/// Wie eine Stimme aussieht: Platz in der Palette (beide Hände teilen einen, siehe
/// `hands::color_slots`), Hand (Abstufung) und ob sie blass ist (die mitspielende Hand im
/// Übemodus, nur in der Roll).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceLook {
    pub slot: usize,
    pub hand: Option<Hand>,
    pub faded: bool,
}

impl VoiceLook {
    /// Eine Stimme ohne Hand auf Platz `slot`.
    pub fn plain(slot: usize) -> VoiceLook {
        VoiceLook {
            slot,
            hand: None,
            faded: false,
        }
    }
}

/// Rechte Hand: so viel Weiß dazu.
pub const RIGHT_HAND_LIGHTEN: f64 = 0.30;
/// Linke Hand: Faktor je Kanal.
pub const LEFT_HAND_DARKEN: f64 = 0.78;
/// Balken einer Hand auf schwarzen Tasten: zusätzlich (wie [`BLACK_KEY_PALETTE`]).
pub const HAND_BLACK_KEY_DARKEN: f64 = 0.65;
/// Blasse Balken: so viel Stimmfarbe über der Roll-Fläche.
pub const FADED_MIX: f64 = 0.35;
/// Kleinster Kontrast für Beschriftungen auf Balken (WCAG AA, Text).
pub const LABEL_MIN_CONTRAST: f64 = 4.5;

fn channels(c: u32) -> [f64; 3] {
    [16, 8, 0].map(|s| f64::from((c >> s) & 0xff))
}

fn from_channels(ch: [f64; 3]) -> u32 {
    ch.iter()
        .fold(0, |acc, &x| (acc << 8) | x.round().clamp(0.0, 255.0) as u32)
}

/// `a × (1 − t) + b × t` je Kanal.
pub fn mix_rgb(a: u32, b: u32, t: f64) -> u32 {
    let (a, b) = (channels(a), channels(b));
    from_channels([0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t))
}

pub fn scale_rgb(c: u32, f: f64) -> u32 {
    from_channels(channels(c).map(|x| x * f))
}

/// Dunkelt `c` in kleinen Schritten nach, bis eine Beschriftung ([`note_label_rgb`]) mindestens
/// [`LABEL_MIN_CONTRAST`] erreicht (Farben in der Mitte schaffen es weder mit Weiß noch mit
/// Dunkel).
pub fn readable(mut c: u32) -> u32 {
    for _ in 0..60 {
        if contrast(note_label_rgb(c), c) >= LABEL_MIN_CONTRAST {
            break;
        }
        c = scale_rgb(c, 0.97);
    }
    c
}

/// Farbe einer Stimme für Farbpunkt und Glow: Palette, bei Händen abgestuft (rechts heller,
/// links dunkler). Nie blass.
pub fn look_rgb(look: VoiceLook) -> u32 {
    let base = voice_rgb(look.slot);
    match look.hand {
        None => base,
        Some(Hand::Right) => mix_rgb(base, WHITE, RIGHT_HAND_LIGHTEN),
        Some(Hand::Left) => scale_rgb(base, LEFT_HAND_DARKEN),
    }
}

/// Balkenfarbe: wie [`bar_rgb`], bei Händen abgestuft und lesbar ([`readable`]), blass über der
/// Roll-Fläche (ohne Beschriftung).
pub fn look_bar_rgb(look: VoiceLook, black_key: bool) -> u32 {
    let fill = match look.hand {
        None => bar_rgb(look.slot, black_key),
        Some(_) if black_key => readable(scale_rgb(look_rgb(look), HAND_BLACK_KEY_DARKEN)),
        Some(_) => readable(look_rgb(look)),
    };
    if look.faded {
        mix_rgb(SURFACE, fill, FADED_MIX)
    } else {
        fill
    }
}

/// Farbe in OKLCH: Helligkeit `l` (0–1), Buntheit `c`, Farbton `h` (Grad). Für die Dynamik-
/// Stufen: Helligkeit und Buntheit ändern sich, der Farbton der Stimme bleibt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oklch {
    pub l: f64,
    pub c: f64,
    pub h: f64,
}

fn to_linear(v: f64) -> f64 {
    let v = v / 255.0;
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(v: f64) -> f64 {
    let v = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    v * 255.0
}

impl Oklch {
    pub fn from_rgb(rgb: u32) -> Oklch {
        let [r, g, b] = channels(rgb).map(to_linear);
        let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
        let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
        let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
        let ok_l = 0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s;
        let ok_a = 1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s;
        let ok_b = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s;
        Oklch {
            l: ok_l,
            c: ok_a.hypot(ok_b),
            h: ok_b.atan2(ok_a).to_degrees().rem_euclid(360.0),
        }
    }

    /// Lineares RGB, ohne Begrenzung (Werte außerhalb 0–1: nicht darstellbar).
    fn linear(self) -> [f64; 3] {
        let (a, b) = (
            self.c * self.h.to_radians().cos(),
            self.c * self.h.to_radians().sin(),
        );
        let l = (self.l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
        let m = (self.l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
        let s = (self.l - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
        [
            4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
            -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
            -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s,
        ]
    }

    /// Nach sRGB; liegt die Farbe außerhalb, sinkt nur die Buntheit (Farbton und Helligkeit
    /// bleiben, kein Kippen etwa von Hellblau nach Türkis).
    pub fn to_rgb(self) -> u32 {
        let fits = |c: f64| {
            Oklch { c, ..self }
                .linear()
                .iter()
                .all(|v| (-1e-4..=1.0 + 1e-4).contains(v))
        };
        let mut c = self.c;
        if !fits(c) {
            let (mut lo, mut hi) = (0.0, c);
            for _ in 0..24 {
                let mid = (lo + hi) * 0.5;
                if fits(mid) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            c = lo;
        }
        from_channels(
            Oklch { c, ..self }
                .linear()
                .map(|v| from_linear(v.clamp(0.0, 1.0))),
        )
    }
}

/// Dynamik (Menü „Aa“, `docs/design/dynamics.md`): pro Stufe 0–4 Verschiebung der Helligkeit
/// (OKLCH `l`) und Faktor der Buntheit (`c`); der Farbton bleibt. Leise: dunkler und grauer,
/// laut: heller und satter. Stufe 2 ist die Grundfarbe. Die leiseste bleibt klar heller als
/// „blass“ ([`FADED_MIX`]), Test `dynamic_levels_stay_readable_and_apart_from_faded`.
pub const DYNAMIC_LIGHTNESS: [f64; 5] = [-0.17, -0.085, 0.0, 0.05, 0.1];
pub const DYNAMIC_CHROMA: [f64; 5] = [0.45, 0.72, 1.0, 1.25, 1.5];

/// Balkenfarbe mit Dynamik-Stufe (`None`: ohne, wie [`look_bar_rgb`]). Blasse Balken (die Hand,
/// die die App spielt) zeigen keine Dynamik: Blass bleibt das eindeutige Zeichen für „nicht du“.
/// Ist die Beschriftung nicht lesbar, sinkt die Helligkeit weiter (Farbton fest).
pub fn dynamic_bar_rgb(look: VoiceLook, black_key: bool, level: Option<u8>) -> u32 {
    let fill = look_bar_rgb(look, black_key);
    let Some(level) = level.filter(|&l| !look.faded && l != 2) else {
        return fill;
    };
    let i = usize::from(level.min(4));
    let base = Oklch::from_rgb(fill);
    let mut color = Oklch {
        l: (base.l + DYNAMIC_LIGHTNESS[i]).clamp(0.0, 1.0),
        c: base.c * DYNAMIC_CHROMA[i],
        h: base.h,
    };
    let mut rgb = color.to_rgb();
    // Leise Stufen nicht bis an „blass“: dann wieder etwas heller (dunkle Grundfarben, etwa
    // Balken auf schwarzen Tasten).
    let faded = mix_rgb(SURFACE, fill, FADED_MIX);
    for _ in 0..40 {
        if level >= 2 || contrast(rgb, faded) >= DYNAMIC_FADED_MIN_CONTRAST {
            break;
        }
        color.l += 0.01;
        rgb = color.to_rgb();
    }
    for _ in 0..40 {
        if contrast(note_label_rgb(rgb), rgb) >= LABEL_MIN_CONTRAST {
            break;
        }
        color.l -= 0.01;
        rgb = color.to_rgb();
    }
    rgb
}

/// Kleinster Kontrast der leisen Stufen gegen „blass“ (Test mit 1,3).
pub const DYNAMIC_FADED_MIN_CONTRAST: f64 = 1.35;

/// Pedal-Spur am rechten Rand der Roll: gefüllte, halbtransparente Segmente in eigener warmer
/// Farbe (Bernstein, keine Stimmfarbe, kein Grau wie eine Scrollleiste), Halbpedal blasser. Am
/// unteren Ende (Pedalbeginn) ein Schild „Ped.“. Breite, Abstand zum Rand, Deckkraft (ganz,
/// halb), Schildgröße.
pub const PEDAL_RGB: u32 = 0xffb547;
pub const PEDAL_LANE_W: f32 = 12.0;
pub const PEDAL_LANE_INSET: f32 = 4.0;
pub const PEDAL_ALPHA: f32 = 0.5;
pub const PEDAL_HALF_ALPHA: f32 = 0.22;
pub const PEDAL_TAG_W: f32 = 36.0;
pub const PEDAL_TAG_H: f32 = 18.0;
/// Text auf dem Schild (auf [`PEDAL_RGB`], Test `pedal_tag_is_readable`).
pub const PEDAL_TAG_TEXT: u32 = 0x2a1a00;

/// Fläche des Etiketts „DU“: die Farbe der Stimme (bei Händen abgestuft), so weit mit Weiß
/// aufgehellt, bis [`ROLE_TAG_DARK`] darauf ≥ 4,5 : 1 hat. Ergänzung zur Spezifikation
/// („Fläche = Stimmfarbe, Text #0e0f12“): Die dunkleren linken Hände erreichen mit dem dunklen
/// Text sonst nur ~4,3 : 1.
pub fn role_tag_rgb(look: VoiceLook) -> u32 {
    let base = look_rgb(VoiceLook {
        faded: false,
        ..look
    });
    (0..=20)
        .map(|i| mix_rgb(base, WHITE, f64::from(i) * 0.05))
        .find(|&c| contrast(ROLE_TAG_DARK, c) >= LABEL_MIN_CONTRAST)
        .unwrap_or(WHITE)
}

/// Schriftfarbe für einen Notennamen auf `fill`: [`NOTE_LABEL`], außer [`NOTE_LABEL_LIGHT`]
/// hat mehr Kontrast (nur auf den dunkleren Balken schwarzer Tasten).
pub fn note_label_rgb(fill: u32) -> u32 {
    if contrast(NOTE_LABEL_LIGHT, fill) > contrast(NOTE_LABEL, fill) {
        NOTE_LABEL_LIGHT
    } else {
        NOTE_LABEL
    }
}

/// Relative Leuchtdichte nach WCAG 2.
pub fn luminance(rgb: u32) -> f64 {
    let channel = |shift: u32| {
        let c = f64::from((rgb >> shift) & 0xff) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

/// `fg` mit Deckkraft `alpha` über `bg` (sRGB-Werte gemischt, wie die Flächen gezeichnet
/// werden), für Kontrastprüfungen.
#[cfg(test)]
pub fn over(fg: u32, alpha: f32, bg: u32) -> u32 {
    [16, 8, 0].iter().fold(0, |acc, &shift| {
        let (f, b) = (((fg >> shift) & 0xff) as f32, ((bg >> shift) & 0xff) as f32);
        acc | (((f * alpha + b * (1.0 - alpha)).round() as u32) << shift)
    })
}

/// Kontrastverhältnis nach WCAG 2 (1 bis 21).
pub fn contrast(a: u32, b: u32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Textfarbe auf einer farbigen Fläche: Weiß oder die dunkle Tastenfarbe, je nachdem, was mehr
/// Kontrast hat.
pub fn label_on(bg: u32) -> u32 {
    if contrast(WHITE, bg) >= contrast(KEY_BLACK, bg) {
        WHITE
    } else {
        KEY_BLACK
    }
}

// ─────────── Radien ───────────

pub const RADIUS_CONTROL: f32 = 8.0;
pub const RADIUS_SEGMENT: f32 = 6.0;
pub const RADIUS_BAR: f32 = 5.0;

// ─────────── Schrift ───────────
// Runes eingebaute Schrift Inter (`AppSpec::families`, Standard `("Inter", …)`), auf Windows
// Segoe UI ([`WINDOWS_SANS`]). 13 pt Standard, 11 pt klein, Zahlen tabellarisch.

/// Schriftfamilien auf Windows (CSS-Liste, `AppSpec::families`): Systemschrift, sonst Inter.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub const WINDOWS_SANS: &str = "Segoe UI, Inter";

pub const FONT: f32 = 13.0;
pub const FONT_SMALL: f32 = 11.0;
const TNUM: &str = "'tnum' 1";

pub const BODY: TextStyle = TextStyle::new(FONT, 400.0);
pub const BODY_MEDIUM: TextStyle = TextStyle::new(FONT, 500.0);
pub const BODY_BOLD: TextStyle = TextStyle::new(FONT, 650.0);
pub const SMALL: TextStyle = TextStyle::new(FONT_SMALL, 400.0);
/// Zahlen (Zeit, Tempo): tabellarische Ziffern, damit nichts springt.
pub const NUMBERS: TextStyle = TextStyle {
    features: TNUM,
    ..TextStyle::new(FONT, 500.0)
};
pub const NUMBERS_SMALL: TextStyle = TextStyle {
    features: TNUM,
    ..TextStyle::new(FONT_SMALL, 500.0)
};
/// Notenname auf einem Balken: 11 pt fett.
pub const NOTE_NAME: TextStyle = TextStyle::new(FONT_SMALL, 700.0);
/// Etikett einer Akkord-Markierung in der Roll.
pub const CHORD_MARK: TextStyle = TextStyle::new(12.0, 700.0);
/// „C4“ auf der Klaviatur.
pub const KEY_NAME: TextStyle = TextStyle::new(10.0, 500.0);
/// Akkordzeile: aktueller Akkord (breit / schmal) und nächster Akkord.
pub const CHORD: TextStyle = TextStyle::new(44.0, 700.0);
pub const CHORD_NARROW: TextStyle = TextStyle::new(32.0, 700.0);
pub const NEXT_CHORD: TextStyle = TextStyle::new(22.0, 500.0);
pub const NEXT_CHORD_NARROW: TextStyle = TextStyle::new(18.0, 500.0);

// ─────────── Maße ───────────

/// Unter dieser Fensterbreite gilt das schmale Layout: Seitenleiste automatisch eingeklappt,
/// „Öffnen“ nur als Icon, kein „Tempo“-Label, kürzerer Regler, Titel höchstens 150 pt.
pub const NARROW_W: f32 = 1100.0;
/// Was in der Bedienleiste zuerst wegfällt, wenn sie nicht mehr passt (Reihenfolge laut
/// Spezifikation: Tempo-Label → Infozeile → Gesamtdauer). Das Tempo-Label fällt schon bei
/// [`NARROW_W`]. Die beiden Schwellen sind aus den Breiten der Gruppen geschätzt (Mitte fest
/// ~300 pt mit Warte-Schalter, rechts schmal ~300 pt mit Keyboard-Icon, links Icon + Titel);
/// `the_toolbar_fits_with_a_keyboard_at_every_width` prüft jede Breite.
pub const HIDE_INFO_W: f32 = 860.0;
pub const HIDE_TOTAL_W: f32 = 820.0;
/// Kleinstes Fenster, bis zu dem die Bedienleiste noch ohne Umbruch passt. Auf Windows
/// [`MIN_WINDOW_WITH_CAPTIONS`].
pub const MIN_WINDOW: (f32, f32) = if cfg!(target_os = "windows") {
    MIN_WINDOW_WITH_CAPTIONS
} else {
    (720.0, 560.0)
};
/// Kleinstes Fenster mit Fensterknöpfen rechts in der Leiste (Windows, 3 × 46 pt) und
/// Menü-Knopf links: Die rechte Hälfte der Leiste trägt die Knöpfe allein, darunter überlappen
/// Wiedergabe-Gruppe und Tempo-Regler (Test `the_toolbar_leaves_room_for_the_caption_buttons`).
pub const MIN_WINDOW_WITH_CAPTIONS: (f32, f32) = (960.0, 560.0);

pub fn is_narrow(window_w: f32) -> bool {
    window_w < NARROW_W
}

/// Bedienleiste = Titelleiste des Fensters (`App::titlebar`): macOS zentriert die Ampel darin.
pub const TOOLBAR_H: f32 = 52.0;
pub const TOOLBAR_PX: f32 = 16.0;
/// Abstand zwischen Ampel und „Öffnen“. Die Ampel selbst meldet Rune
/// (`Cx::chrome_insets().leading`, rechte Kante des Zoom-Knopfs, im Vollbild 0).
pub const TRAFFIC_LIGHT_GAP: f32 = 14.0;
/// Abstand vor den Fensterknöpfen auf Windows (= Abstand der Ansichtsgruppe).
pub const CAPTION_BUTTONS_GAP: f32 = 8.0;
pub const TITLE_MAX_W_NARROW: f32 = 150.0;
pub const ICON_BTN: f32 = 36.0;
pub const PLAY_BTN: f32 = 40.0;
pub const SMALL_BTN: f32 = 32.0;
pub const ICON: f32 = 16.0;
pub const SPEED_SLIDER_W: f32 = 140.0;
pub const SPEED_SLIDER_W_NARROW: f32 = 80.0;
/// Unter [`HIDE_TOTAL_W`] (Warte-Schalter und Keyboard-Icon brauchen Platz): noch kürzer, und
/// der Trenner vor „Aa“ fällt weg.
pub const SPEED_SLIDER_W_TIGHT: f32 = 52.0;

pub const PROGRESS_H: f32 = 44.0;
pub const PROGRESS_TRACK_H: f32 = 24.0;
/// Platz für „Loop T. 24–30“ rechts neben der Leiste.
pub const LOOP_LABEL_W: f32 = 96.0;
/// Mindestabstand zweier Taktstriche; bei engeren Takten nur jeder 2./4./8./… .
pub const MIN_TICK_GAP: f32 = 4.0;

pub const SIDEBAR_W: f32 = 288.0;
pub const SIDEBAR_COLLAPSED_W: f32 = 56.0;
pub const VOICE_ROW_H: f32 = 44.0;
/// Lautstärke-Regler in der Stimmenzeile.
pub const VOICE_VOLUME_W: f32 = 52.0;
pub const VOICE_DOT: f32 = 10.0;
pub const SEGMENT_H: f32 = 28.0;
/// Buttons am Trennpunkt der Hände (Höhe, Mindestbreite).
pub const HAND_BTN: f32 = 24.0;
/// Schalter der Übe-Hilfen (Schritt 15): Pille mit Knopf, an = Akzent.
pub const SWITCH_W: f32 = 28.0;
pub const SWITCH_H: f32 = 16.0;
pub const SWITCH_KNOB: f32 = 12.0;
pub const SWITCH_ON: u32 = ACCENT;
pub const SWITCH_OFF: u32 = CONTROL_BORDER;
pub const SWITCH_KNOB_ON: u32 = BG;
pub const SWITCH_KNOB_OFF: u32 = TEXT_2;
/// Breite der Beschriftung links in den Zeilen der Übe-Hilfen.
pub const AIDS_LABEL_W: f32 = 64.0;

/// Startbildschirm (Liste „Zuletzt geöffnet“ im Roll-Bereich): Breite der Spalte, Zeilenhöhe
/// wie die Stimmenzeilen plus Luft für zwei Zeilen Text.
pub const START_PANEL_W: f32 = 560.0;
pub const RECENT_ROW_H: f32 = 52.0;
/// Überschrift „Zuletzt geöffnet“.
pub const HEADING: TextStyle = TextStyle::new(17.0, 650.0);

/// Hauptbereich: Innenabstand und Abstände zwischen Roll, Akkordzeile und Klaviatur.
pub const MAIN_PADDING: f32 = 16.0;
pub const MAIN_GAP: f32 = 8.0;
pub const MIN_ROLL_H: f32 = 120.0;
pub const CHORD_H: f32 = 64.0;
pub const CHORD_H_NARROW: f32 = 48.0;
pub const KEYBOARD_H: f32 = 150.0;
pub const KEYBOARD_H_NARROW: f32 = 112.0;
/// Schwarze Tasten: Anteil der Höhe (die Breite, 60 %, steht in `keys`).
pub const BLACK_KEY_H: f32 = 0.62;
/// Weiße Taste mindestens so breit; sonst Zoom auf die sichtbaren Noten (`KeyLayout::fit_zoomed`).
pub const MIN_WHITE_KEY_W: f32 = 18.0;
pub const MAX_WHITE_KEY_W: f32 = 56.0;

// ─────────── Touch (iPad, `docs/design/ipad-touch.md`) ───────────
// Farben wie oben; hier nur, was auf Touch anders ist (Größen, Panel, Popover).

/// Stufen der Bedienleiste nach Breite: quer, hoch, Split View (siehe `ui::TouchBar`).
pub const TOUCH_FULL_W: f32 = 1000.0;
pub const TOUCH_COMPACT_W: f32 = 820.0;
pub const TOUCH_REDUCED_W: f32 = 590.0;
/// Trefferfläche (Apple HIG), auch wenn das Sichtbare kleiner ist.
pub const TOUCH_TARGET: f32 = 44.0;
pub const TOUCH_TOOLBAR_H: f32 = 64.0;
pub const TOUCH_TOOLBAR_PX: f32 = 16.0;
pub const TOUCH_PLAY_BTN: f32 = 56.0;
pub const TOUCH_RADIUS: f32 = 10.0;
pub const TOUCH_ICON: f32 = 20.0;
pub const TOUCH_TITLE_MAX_W: f32 = 260.0;
pub const TOUCH_TITLE: TextStyle = TextStyle::new(15.0, 650.0);
pub const TOUCH_INFO: TextStyle = TextStyle::new(12.0, 400.0);
pub const TOUCH_TIME: TextStyle = TextStyle {
    features: "'tnum' 1",
    ..TextStyle::new(15.0, 500.0)
};
pub const TOUCH_TEMPO_TEXT: TextStyle = TextStyle {
    features: "'tnum' 1",
    ..TextStyle::new(14.0, 600.0)
};
pub const TOUCH_AA: TextStyle = TextStyle::new(15.0, 700.0);
/// Fortschrittsleiste: Zeile, Spur, Griffe (sichtbar 18 × 34, Trefferfläche 44).
pub const TOUCH_PROGRESS_H: f32 = 56.0;
pub const TOUCH_PROGRESS_PX: f32 = 22.0;
pub const TOUCH_TRACK_H: f32 = 28.0;
pub const TOUCH_TRACK_RADIUS: f32 = 8.0;
pub const LOOP_HANDLE_W: f32 = 18.0;
pub const LOOP_HANDLE_H: f32 = 34.0;
pub const LOOP_HANDLE_TEXT: TextStyle = TextStyle::new(11.0, 700.0);
/// Hauptbereich: Innenabstand oben/seitlich/unten, Abstände, Akkordzeile, Klaviatur.
pub const TOUCH_MAIN_PT: f32 = 12.0;
pub const TOUCH_MAIN_PX: f32 = 16.0;
pub const TOUCH_MAIN_PB: f32 = 16.0;
pub const TOUCH_MAIN_GAP: f32 = 6.0;
pub const TOUCH_CHORD_H: f32 = 52.0;
pub const TOUCH_KEYBOARD_H: f32 = 170.0;
pub const TOUCH_BLACK_KEY_H: f32 = 104.0;
pub const TOUCH_CHORD: TextStyle = TextStyle::new(40.0, 700.0);
pub const TOUCH_NEXT_CHORD: TextStyle = TextStyle::new(20.0, 600.0);
/// Panel „Stimmen & Üben“ (schwebend über der Roll) und Tempo-Popover.
pub const PANEL_W: f32 = 380.0;
pub const PANEL_MARGIN: f32 = 12.0;
pub const PANEL_RADIUS: f32 = 16.0;
pub const PANEL_BG: u32 = 0x16181d;
pub const PANEL_BORDER: u32 = CONTROL_BORDER;
pub const PANEL_PAD: f32 = 18.0;
pub const PANEL_GAP: f32 = 14.0;
pub const PANEL_SHADOW_Y: f32 = 20.0;
pub const PANEL_SHADOW_BLUR: f32 = 60.0;
pub const PANEL_SHADOW_ALPHA: f32 = 0.5;
/// Abdunklung hinter dem Panel.
pub const TOUCH_SCRIM_ALPHA: f32 = 0.45;
pub const PANEL_HEADING: TextStyle = TextStyle::new(17.0, 700.0);
/// ×-Knopf (rund) und Zeilen-/Segmentflächen im Panel.
pub const PANEL_CLOSE_BG: u32 = HINT_BG;
pub const PANEL_ROW_BG: u32 = 0x1f2228;
pub const PANEL_SEGMENT_BG: u32 = 0x1f2228;
pub const PANEL_SEGMENT_SELECTED: u32 = 0x2f333c;
pub const PANEL_CONTEXT_BG: u32 = SURFACE_2;
pub const PANEL_ROW_RADIUS: f32 = 12.0;
pub const TOUCH_SEGMENT_H: f32 = 40.0;
pub const TOUCH_VOICE_ROW_H: f32 = 56.0;
pub const TOUCH_VOICE_DOT: f32 = 12.0;
pub const TOUCH_VOLUME_BTN_W: f32 = 56.0;
/// „i“: sichtbarer Kreis in der 44-pt-Fläche.
pub const TOUCH_INFO_DOT: f32 = 28.0;
pub const TOUCH_BODY: TextStyle = TextStyle::new(15.0, 400.0);
pub const TOUCH_BODY_MEDIUM: TextStyle = TextStyle::new(15.0, 500.0);
pub const TOUCH_LABEL: TextStyle = TextStyle::new(14.0, 400.0);
pub const TOUCH_SEGMENT_TEXT: TextStyle = TextStyle::new(14.0, 600.0);
pub const TOUCH_CONTEXT: TextStyle = TextStyle::new(13.0, 400.0);
pub const TOUCH_SMALL: TextStyle = TextStyle::new(12.0, 400.0);
pub const TOUCH_STEP_TEXT: TextStyle = TextStyle::new(18.0, 500.0);
pub const TOUCH_VALUE: TextStyle = TextStyle {
    features: "'tnum' 1",
    ..TextStyle::new(13.0, 600.0)
};
/// Großer Regler: Griff 28 pt, Spur 6 pt, Fläche 44 pt hoch.
pub const TOUCH_KNOB: f32 = 28.0;
pub const TOUCH_SLIDER_TRACK_H: f32 = 6.0;
pub const TOUCH_KNOB_SHADOW_ALPHA: f32 = 0.4;
/// Schalter der Übe-Hilfen auf Touch.
pub const TOUCH_SWITCH_W: f32 = 44.0;
pub const TOUCH_SWITCH_H: f32 = 26.0;
pub const TOUCH_SWITCH_KNOB: f32 = 22.0;
pub const POPOVER_W: f32 = 340.0;
pub const POPOVER_RADIUS: f32 = 14.0;
pub const POPOVER_GAP: f32 = 8.0;

/// Notenname nur auf Balken, die mindestens so breit und hoch sind.
pub const NAME_MIN_W: f32 = 22.0;
pub const NAME_MIN_H: f32 = 24.0;

/// Passt ein Notenname auf einen Balken dieser Größe (≥ 22 × 24 pt)?
pub fn note_name_fits(width: f32, height: f32) -> bool {
    width >= NAME_MIN_W && height >= NAME_MIN_H
}

/// Akkord-Markierungen in der Roll: Linie (Weiß mit wenig Deckkraft, unter den Balken),
/// Etikett am linken Rand (surface-2, leicht transparent, über den Balken).
pub const CHORD_MARK_LINE_ALPHA: f32 = 0.14;
pub const CHORD_MARK_BG_ALPHA: f32 = 0.85;
pub const CHORD_MARK_TEXT: u32 = TEXT;
pub const CHORD_MARK_H: f32 = 20.0;
/// Etiketten brauchen so viel Abstand (pt) zum vorigen, sonst nur die Linie.
pub const CHORD_MARK_GAP: f32 = CHORD_MARK_H + 4.0;

/// Fläche eines Akkord-Etiketts über `under` (Roll, Führungslinie oder Notenbalken).
#[cfg(test)]
pub fn chord_mark_bg_over(under: u32) -> u32 {
    mix_rgb(under, SURFACE_2, f64::from(CHORD_MARK_BG_ALPHA))
}

/// Streifen ab Stimme 17: Abstand (Periode) und Breite eines Streifens, entlang der Waagrechten.
pub const STRIPE_PERIOD: f32 = 8.0;
pub const STRIPE_WIDTH: f32 = 3.0;

#[cfg(test)]
mod tests {
    /// Abschnitts-Markierung (Schritt 18): ≥ 3 : 1 (WCAG 1.4.11, Bedienelemente) auf der Leiste,
    /// dem Loop-Bereich (an/aus) und dem gespielten Teil darüber.
    #[test]
    fn hand_section_marks_stand_out_on_the_progress_bar() {
        let loop_on = over(ACCENT, LOOP_FILL_ALPHA, SURFACE_2);
        let loop_off = over(WHITE, LOOP_OFF_ALPHA, SURFACE_2);
        for bg in [SURFACE_2, loop_on, loop_off] {
            for under in [bg, over(WHITE, PLAYED_ALPHA, bg)] {
                let c = contrast(HAND_SECTION, under);
                assert!(c >= 3.0, "{under:06x}: {c:.2}");
            }
        }
        assert_eq!(over(WHITE, 0.0, SURFACE_2), SURFACE_2);
        assert_eq!(over(WHITE, 1.0, SURFACE_2), WHITE);
    }

    use super::*;

    #[test]
    fn palette_has_16_distinct_colors_that_stand_out_on_the_roll() {
        let mut sorted = VOICE_PALETTE.to_vec();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 16);
        for c in VOICE_PALETTE {
            assert!(
                contrast(c, SURFACE) >= 4.5,
                "{c:06x}: {}",
                contrast(c, SURFACE)
            );
        }
    }

    /// Stimme 1–16 je eine eigene Farbe ohne Streifen, ab Stimme 17 dieselben Farben gestreift.
    #[test]
    fn voices_from_17_repeat_the_palette_striped() {
        for (v, &c) in VOICE_PALETTE.iter().enumerate() {
            assert!(!is_striped(v), "Stimme {}", v + 1);
            assert_eq!(voice_rgb(v), c);
        }
        for v in 16..40 {
            assert!(is_striped(v), "Stimme {}", v + 1);
            assert_eq!(voice_rgb(v), voice_rgb(v - 16));
        }
        assert_ne!(voice_rgb(0), voice_rgb(1));
    }

    /// Jede Farbe auf schwarzen Tasten ist dieselbe Farbe, 34–36 % dunkler (gleicher Faktor
    /// auf allen Kanälen, auf ±1 gerundet).
    #[test]
    fn bars_on_black_keys_are_about_35_percent_darker() {
        assert_eq!(bar_rgb(0, false), 0x5b9bff);
        assert_eq!(bar_rgb(16, true), bar_rgb(0, true));
        for (v, (&c, &dark)) in VOICE_PALETTE.iter().zip(&BLACK_KEY_PALETTE).enumerate() {
            assert_eq!(bar_rgb(v, true), dark);
            let fits = (64..=66).any(|f| {
                let f = f64::from(f) / 100.0;
                (0..3).all(|i| {
                    let ch = |x: u32| f64::from((x >> (8 * i)) & 0xff);
                    (ch(c) * f - ch(dark)).abs() <= 1.0
                })
            });
            assert!(
                fits,
                "Stimme {}: {dark:06x} ist nicht {c:06x} × 0,64–0,66",
                v + 1
            );
        }
    }

    /// Akkord-Etikett: Text ≥ 4,5 : 1 auf der leicht transparenten Fläche, egal was darunter
    /// liegt (Roll, jede Balkenfarbe hell und dunkel, Weiß als schlimmster Fall).
    #[test]
    fn chord_mark_labels_stay_readable_over_anything() {
        let unders = VOICE_PALETTE
            .iter()
            .chain(&BLACK_KEY_PALETTE)
            .copied()
            .chain([SURFACE, WHITE]);
        for under in unders {
            let c = contrast(CHORD_MARK_TEXT, chord_mark_bg_over(under));
            assert!(c >= 4.5, "über {under:06x}: {c:.2}");
        }
    }

    #[test]
    fn note_names_need_22_by_24_points() {
        assert!(note_name_fits(22.0, 24.0));
        assert!(note_name_fits(40.0, 100.0));
        assert!(!note_name_fits(21.9, 100.0), "zu schmal");
        assert!(!note_name_fits(40.0, 23.9), "zu niedrig");
    }

    /// Auf weißen Tasten immer der dunkle Name (Spezifikation), auf allen Balken ≥ 4,5 : 1,
    /// streng (4,499 gilt als nicht bestanden).
    #[test]
    fn note_names_are_readable_on_every_bar() {
        for v in 0..16 {
            assert_eq!(note_label_rgb(bar_rgb(v, false)), NOTE_LABEL);
            for black in [false, true] {
                let fill = bar_rgb(v, black);
                let c = contrast(note_label_rgb(fill), fill);
                assert!(c >= 4.5, "Stimme {} schwarz {black}: {c:.3}", v + 1);
            }
        }
    }

    #[test]
    fn secondary_text_and_key_labels_are_readable() {
        assert!(contrast(TEXT_2, SURFACE) >= 4.5);
        assert!(contrast(KEY_LABEL, KEY_WHITE) >= 4.5);
    }

    /// Feedback und Kontur sind auf weißen und schwarzen Tasten sichtbar (≥ 3 : 1), und Grün
    /// und Rot unterscheiden sich von den Stimmenfarben.
    #[test]
    fn keyboard_feedback_stands_out_on_every_key() {
        for c in [FEEDBACK_OK, FEEDBACK_WRONG] {
            for key in [KEY_WHITE, KEY_BLACK] {
                let ratio = contrast(c, key);
                assert!(ratio >= 3.0, "{c:06x} auf {key:06x}: {ratio:.2}");
            }
            assert!(!VOICE_PALETTE.contains(&c));
        }
        assert!(contrast(PRESSED_RING_INNER, KEY_WHITE) >= 3.0);
        assert!(contrast(PRESSED_RING_OUTER, KEY_BLACK) >= 3.0);
        assert!(contrast(PRESSED_RING_OUTER, PRESSED_RING_INNER) >= 3.0);
    }

    /// Die Tastenbeschriftung bleibt während des Aufleuchtens lesbar (Text, ≥ 4,5 : 1).
    #[test]
    fn key_labels_stay_readable_on_feedback() {
        for c in [FEEDBACK_OK, FEEDBACK_WRONG] {
            let label = label_on(c);
            let ratio = contrast(label, c);
            assert!(ratio >= 4.5, "{label:06x} auf {c:06x}: {ratio:.2}");
        }
        assert_eq!(label_on(FEEDBACK_WRONG), WHITE);
        assert_eq!(label_on(FEEDBACK_OK), KEY_BLACK);
    }

    /// Schritt 14: Jeder neue Text hat auf seiner Fläche ≥ 4,5 : 1 (streng), die Punkte im
    /// Chip ≥ 3 : 1 (Nicht-Text-Kontrast).
    #[test]
    fn new_texts_of_ux_pass_2_are_readable() {
        let pairs: &[(&str, u32, u32)] = &[
            ("Hinweis, fett", TEXT, HINT_BG),
            ("Hinweis, normal", HINT_TEXT, HINT_BG),
            ("Kontext-Satz", TEXT_2, CONTEXT_BG),
            ("Kontext-Satz, fett", TEXT, CONTEXT_BG),
            ("„i“", HINT_TEXT, SURFACE),
            ("„i“ aktiv", ACCENT_TEXT, ACCENT_SURFACE),
            ("APP", HINT_TEXT, SURFACE),
            ("APP auf gewählter Zeile", HINT_TEXT, SURFACE_2),
            ("Willkommen, Titel", TEXT, BG),
            ("Willkommen, Unterzeile", TEXT_2, BG),
            ("Karte, Titel", TEXT, WELCOME_CARD_BG),
            ("Karte, Text", TEXT_2, WELCOME_CARD_BG),
            ("Karte, Etikett", TEXT_3, WELCOME_CARD_BG),
            ("Karte jetzt, Titel", TEXT, WELCOME_CURRENT_BG),
            ("Karte jetzt, Text", TEXT_2, WELCOME_CURRENT_BG),
            ("Karte jetzt, Etikett", TEXT_3, WELCOME_CURRENT_BG),
            ("Nummer jetzt", BG, ACCENT),
            ("Nummer", HINT_TEXT, HINT_BG),
            ("Ablagefläche", TEXT, SURFACE),
            ("Datei auswählen…", PRIMARY_BTN_TEXT, PRIMARY_BTN),
            ("Tipp", TEXT_3, BG),
            ("Tastenkappe", TEXT, KEYCAP_BG),
            ("Kürzel, Beschreibung", HINT_TEXT, SHORTCUTS_BG),
            ("Kürzel, Gruppe", TEXT_3, SHORTCUTS_BG),
            ("Kürzel, Titel", TEXT, SHORTCUTS_BG),
            ("Hinweis über der Roll", NOTICE_TEXT, NOTICE_BG),
        ];
        for &(what, fg, bg) in pairs {
            let c = contrast(fg, bg);
            assert!(c >= 4.5, "{what}: {fg:06x} auf {bg:06x} {c:.2}");
        }
        for look in [
            CHIP_NONE,
            CHIP_CONNECTED,
            CHIP_PRESS_KEY,
            CHIP_LOADING,
            CHIP_LOST,
        ] {
            let c = contrast(look.text, look.bg);
            assert!(c >= 4.5, "Chip {look:?}: {c:.2}");
            let dot = contrast(look.dot, look.bg);
            assert!(dot >= 3.0, "Chip-Punkt {look:?}: {dot:.2}");
        }
        for slot in 0..VOICE_PALETTE.len() {
            for hand in [None, Some(Hand::Right), Some(Hand::Left)] {
                let fill = role_tag_rgb(VoiceLook {
                    slot,
                    hand,
                    faded: false,
                });
                let c = contrast(ROLE_TAG_DARK, fill);
                assert!(c >= 4.5, "DU, Farbe {slot} {hand:?}: {fill:06x} {c:.2}");
            }
        }
    }

    /// Jede Dynamik-Stufe hält Notennamen lesbar (≥ 4,5 : 1), die leiseste ist klar von „blass“
    /// zu unterscheiden, benachbarte Stufen sind verschieden. Für alle Stimmfarben, Hände und
    /// schwarze Tasten.
    #[test]
    fn oklch_round_trip_keeps_the_color() {
        for &c in VOICE_PALETTE
            .iter()
            .chain(&[WHITE, BLACK, SURFACE, PEDAL_RGB])
        {
            assert_eq!(Oklch::from_rgb(c).to_rgb(), c, "{c:06x}");
        }
        let blue = Oklch::from_rgb(0x5b9bff);
        assert!((blue.h - 259.0).abs() < 2.0, "Blau bei {:.1}", blue.h);
    }

    #[test]
    fn pedal_tag_is_readable() {
        let c = contrast(PEDAL_TAG_TEXT, PEDAL_RGB);
        assert!(c >= LABEL_MIN_CONTRAST, "{c:.2}");
    }

    #[test]
    fn dynamic_levels_stay_readable_and_apart_from_faded() {
        use mypiano_core::song::dynamics::LEVELS;
        for slot in 0..VOICE_PALETTE.len() {
            for hand in [None, Some(Hand::Right), Some(Hand::Left)] {
                for black in [false, true] {
                    let look = VoiceLook {
                        slot,
                        hand,
                        faded: false,
                    };
                    let faded = look_bar_rgb(
                        VoiceLook {
                            faded: true,
                            ..look
                        },
                        black,
                    );
                    let what = format!("Farbe {slot} {hand:?} schwarz {black}");
                    let fills: Vec<u32> = (0..LEVELS)
                        .map(|l| dynamic_bar_rgb(look, black, Some(l)))
                        .collect();
                    for (l, &fill) in fills.iter().enumerate() {
                        let c = contrast(note_label_rgb(fill), fill);
                        assert!(c >= LABEL_MIN_CONTRAST, "{what} Stufe {l}: {c:.2}");
                    }
                    let c = contrast(fills[0], faded);
                    assert!(c >= 1.3, "{what}: leiseste gegen blass {c:.2}");
                    for w in fills.windows(2) {
                        assert_ne!(w[0], w[1], "{what}: Stufen gleich");
                    }
                    // Farbton fest (OKLCH): kein Kippen etwa von Hellblau nach Türkis.
                    let hue = Oklch::from_rgb(fills[2]).h;
                    for (l, &fill) in fills.iter().enumerate() {
                        let c = Oklch::from_rgb(fill);
                        let diff = (c.h - hue + 180.0).rem_euclid(360.0) - 180.0;
                        assert!(
                            c.c < 0.03 || diff.abs() < 4.0,
                            "{what} Stufe {l}: Farbton {:.1} statt {hue:.1}",
                            c.h
                        );
                    }
                    // Laut heller als leise (Helligkeit in OKLCH steigt mit der Stufe).
                    assert!(
                        Oklch::from_rgb(fills[0]).l < Oklch::from_rgb(fills[4]).l,
                        "{what}: leise nicht dunkler als laut"
                    );
                    assert_eq!(
                        dynamic_bar_rgb(
                            VoiceLook {
                                faded: true,
                                ..look
                            },
                            black,
                            Some(4)
                        ),
                        faded,
                        "blass ohne Dynamik"
                    );
                }
            }
        }
    }

    #[test]
    fn narrow_below_1100() {
        assert!(is_narrow(1099.0));
        assert!(!is_narrow(1100.0));
        assert!(!is_narrow(1440.0));
        const { assert!(HIDE_TOTAL_W < HIDE_INFO_W && HIDE_INFO_W < NARROW_W) };
    }

    /// Hände: rechts heller als links, Beschriftung („R“/„L“, Notenname) auf jeder Abstufung
    /// ≥ 4,5 : 1, auf weißen und schwarzen Tasten, für alle 16 Farben. Blass: deutlich näher
    /// an der Roll-Fläche.
    #[test]
    fn hand_shades_stay_readable() {
        for slot in 0..VOICE_PALETTE.len() {
            let look = |hand, faded| VoiceLook {
                slot,
                hand: Some(hand),
                faded,
            };
            for black in [false, true] {
                let right = look_bar_rgb(look(Hand::Right, false), black);
                let left = look_bar_rgb(look(Hand::Left, false), black);
                assert!(
                    luminance(right) > luminance(left),
                    "Farbe {slot}, schwarz {black}: {right:06x} nicht heller als {left:06x}"
                );
                for fill in [right, left] {
                    let c = contrast(note_label_rgb(fill), fill);
                    assert!(c >= 4.5, "Farbe {slot}, schwarz {black}: {fill:06x} {c:.2}");
                }
                let faded = look_bar_rgb(look(Hand::Left, true), black);
                assert!(contrast(faded, SURFACE) < contrast(left, SURFACE));
            }
            assert_ne!(
                look_rgb(look(Hand::Right, false)),
                look_rgb(look(Hand::Left, false))
            );
            assert_eq!(
                look_rgb(look(Hand::Right, true)),
                look_rgb(look(Hand::Right, false))
            );
        }
        // Ohne Hand: wie bisher.
        assert_eq!(look_bar_rgb(VoiceLook::plain(3), true), bar_rgb(3, true));
        assert_eq!(look_rgb(VoiceLook::plain(20)), voice_rgb(4));
    }
}
