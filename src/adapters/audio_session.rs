//! Adapter iOS-Audio-Session ([[ipad-port]] Nr. 11): Kategorie „Wiedergabe“ statt cpals
//! Standard `SoloAmbient`. Dann spielt myPiano auch mit dem Stumm-Schalter, und andere Musik
//! endet, wenn geübt wird (ohne `MixWithOthers`). Vor dem ersten Stream aufrufen. Nur über die
//! sicheren Funktionen von `rune-objc` (kein eigenes `unsafe`).

use rune_objc::av_foundation::{AVAudioSession, AVAudioSessionCategoryOptions};
use rune_objc::foundation::NSString;

/// Kategorie `Playback`, Modus `Default`, Session aktiv. Fehler nur ins Log: Ohne bleibt der
/// Ton, nur mit dem iOS-Standard (Stumm-Schalter schaltet stumm).
pub fn configure() {
    let session = AVAudioSession::shared_instance();
    // Die Konstanten `AVAudioSessionCategoryPlayback` und `AVAudioSessionModeDefault` haben
    // genau diese Strings als Wert.
    let set = session.set_category_mode_options(
        &NSString::from_str("AVAudioSessionCategoryPlayback"),
        &NSString::from_str("AVAudioSessionModeDefault"),
        AVAudioSessionCategoryOptions::empty(),
    );
    if let Err(e) = set {
        eprintln!("Audio-Session: Kategorie nicht gesetzt ({})", describe(e));
    }
    if let Err(e) = session.set_active(true) {
        eprintln!("Audio-Session: nicht aktiviert ({})", describe(e));
    }
}

fn describe(e: Option<rune_objc::Retained<rune_objc::foundation::NSError>>) -> String {
    e.map_or_else(
        || "ohne Grund".to_string(),
        |e| e.localized_description().to_string(),
    )
}
