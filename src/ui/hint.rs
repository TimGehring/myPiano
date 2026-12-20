//! Ein Hinweis-Stil für alles (Regel 4 in `docs/design/ux-pass-2.md`): Tooltip und Info-Box
//! sehen gleich aus. Erste Zeile fett = was, zweite = was tun.
//!
//! Tooltips zeichnet die App selbst (`.help()` ist auf macOS AppKits Tooltip und lässt sich
//! nicht gestalten): [`hinted`] hört auf Hover (`on_hover_change`, nimmt keine Klicks), nach
//! [`st::HINT_DELAY_S`] Ruhe zeigt `poll` den Tooltip ([`State::hint_shown`]), dann hängt die
//! View die [`hint_box`] per `portal` in die Overlay-Ebene der Wurzel und richtet sie mit
//! `anchored` am Element aus (rutscht am Fensterrand auf die andere Seite).

use rune::{Align, Side, Span, rich};

use super::*;

/// Name der Overlay-Ebene an der Wurzel der View.
pub(super) const HINT_LAYER: &str = "hints";

/// Inhalt eines Hinweises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hint {
    /// Fett: was.
    pub title: String,
    /// Normal: was tun (leer: nur eine Zeile).
    pub body: String,
}

impl Hint {
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Hint {
        Hint {
            title: title.into(),
            body: body.into(),
        }
    }

    /// Ein Tooltip mit nur einer (fetten) Zeile, z. B. „Play (Leertaste)“.
    pub fn short(title: impl Into<String>) -> Hint {
        Hint::new(title, "")
    }
}

/// Die Box im Hinweis-Stil: Fläche, Rand, Radius 8, Innenabstand 10/12, 12 pt, Schatten,
/// höchstens 360 pt breit (der Text bricht um).
pub fn hint_box(key: impl Into<String>, hint: &Hint) -> El {
    let mut lines = col().gap(2.0).child(
        text(hint.title.as_str())
            .font(st::HINT_TITLE)
            .color(rgb(st::TEXT))
            .wrap(),
    );
    if !hint.body.is_empty() {
        lines = lines.child(
            text(hint.body.as_str())
                .font(st::HINT_BODY)
                .color(rgb(st::HINT_TEXT))
                .wrap(),
        );
    }
    col()
        .key(key.into())
        .role("tooltip")
        .label(match hint.body.as_str() {
            "" => hint.title.clone(),
            body => format!("{}. {body}", hint.title),
        })
        .max_w(st::HINT_MAX_W)
        .px(st::HINT_PX)
        .py(st::HINT_PY)
        .radius(st::HINT_RADIUS)
        .fill(rgb(st::HINT_BG))
        .border(1.0, rgb(st::HINT_BORDER))
        .shadow(
            st::HINT_SHADOW_Y,
            st::HINT_SHADOW_BLUR,
            rgba(st::BLACK, st::HINT_SHADOW_ALPHA),
        )
        .child(lines)
}

/// `el` (mit dem Schlüssel `key`) bekommt einen Tooltip im Hinweis-Stil unter sich. Gilt auch
/// für ausgegraute Elemente (Regel 1: kein ausgegrautes Element ohne Tooltip).
///
/// Touch (iPad): kein Hover. Langer Druck zeigt den Tooltip, bis der Finger loslässt
/// (`on_long_press_drag`: `Down` an der Schwelle, `Up` beim Loslassen); ein Tipp löst danach
/// nichts aus.
pub fn hinted(el: El, s: &State, key: &str, hint: Hint) -> El {
    let k = key.to_owned();
    let mut el = if s.touch {
        el.on_long_press_drag(move |s: &mut State, d: &mut Drag, _| s.touch_hint(&k, d.phase))
    } else {
        let k2 = key.to_owned();
        el.on_hover_change(move |s: &mut State, inside, tx| s.hover_hint(&k, inside, tx))
            .on_pressing_change(move |s: &mut State, pressing, _| {
                if pressing {
                    s.press_hides_hint(&k2);
                }
            })
    };
    if s.hint_shown(key) {
        el = el.portal(
            HINT_LAYER,
            hint_box(format!("hint-{key}"), &hint).anchored(
                key,
                Side::Bottom,
                Align::Start,
                st::HINT_GAP,
            ),
        );
    }
    el
}

/// Text mit fett hervorgehobenen Wörtern: `**so**` wird fett in `bold` gesetzt, der Rest in
/// `color`. Bricht um.
pub fn emphasized(src: &str, style: rune::TextStyle, color: u32, bold: u32) -> El {
    let mut plain = String::with_capacity(src.len());
    let mut spans = Vec::new();
    for (i, part) in src.split("**").enumerate() {
        if i % 2 == 1 {
            let start = plain.len();
            plain.push_str(part);
            spans.push(Span::new(start, plain.len()).bold().color(rgb(bold)));
        } else {
            plain.push_str(part);
        }
    }
    rich(plain, spans).font(style).color(rgb(color)).wrap()
}

/// Ohne Sternchen (Tests, Bedienungshilfen).
pub fn plain_text(src: &str) -> String {
    src.replace("**", "")
}
