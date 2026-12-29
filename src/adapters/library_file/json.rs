//! `library.json` als JSON (rune-json) und der Schlüssel eines Songs (SHA-256, rune-sha).

use std::path::PathBuf;

use rune_json::Value;

use crate::aids::{CountInSettings, RampSettings};
use crate::hands::{Hand, HandEdits, HandMode, NoteHand, SectionSplit};
use crate::lang::Lang;
use crate::library::*;
use crate::playback::LoopSpan;
use crate::song::mix::VoiceMix;
use crate::theory::NoteNaming;

/// Schlüssel eines Songs: SHA-256 des Dateiinhalts (hex, klein). Bleibt beim Umbenennen und
/// Verschieben gleich.
pub fn song_key(bytes: &[u8]) -> SongKey {
    SongKey(rune_sha::hex_lower(&rune_sha::sha256(bytes)))
}

/// Warum eine Datei nicht gelesen wurde.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadError {
    /// Kein JSON oder ohne Schema.
    Corrupt(String),
    /// Von einer neueren Version (Schema größer als [`SCHEMA`]).
    TooNew(u64),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Corrupt(why) => write!(f, "beschädigt ({why})"),
            LoadError::TooNew(schema) => {
                write!(f, "von einer neueren myPiano-Version (Schema {schema})")
            }
        }
    }
}

fn obj_owned(fields: Vec<(String, Value)>) -> Value {
    Value::Object(fields)
}

fn obj(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

/// Auf Millisekunden gerundet (lesbare Datei, keine 17 Nachkommastellen).
fn seconds(x: f64) -> Value {
    Value::Float((x * 1000.0).round() / 1000.0)
}

/// Abschnitte mit eigenem Trennpunkt: `[{ "start", "end", "split": 57 | "auto" }]`.
fn sections_json(sections: &[SectionSplit]) -> Value {
    Value::Array(
        sections
            .iter()
            .map(|sec| {
                obj(vec![
                    ("start", seconds(sec.start)),
                    ("end", seconds(sec.end)),
                    (
                        "split",
                        sec.split
                            .map_or(Value::String("auto".into()), |k| Value::Uint(u64::from(k))),
                    ),
                ])
            })
            .collect(),
    )
}

/// Noten mit fester Hand: `[{ "midi", "start_s", "hand": "left" }]`.
fn note_hands_json(notes: &[NoteHand]) -> Value {
    Value::Array(
        notes
            .iter()
            .map(|n| {
                obj(vec![
                    ("midi", Value::Uint(u64::from(n.midi))),
                    ("start_s", seconds(n.start_s)),
                    ("hand", Value::String(n.hand.key().into())),
                ])
            })
            .collect(),
    )
}

/// Korrekturen der Händetrennung; fehlt (Einträge vor Schritt 18) = keine. Ungültige Einträge
/// fallen weg (aufgeräumt per [`HandEdits::normalized`]).
fn hand_edits_from(v: &Value) -> HandEdits {
    let array = |key| v.get(key).and_then(Value::as_array).unwrap_or(&[]);
    let sections = array("hand_sections")
        .iter()
        .filter_map(|x| {
            let split = match x.get("split")? {
                Value::String(s) if s == "auto" => None,
                k => Some(u8::try_from(k.as_u64()?).ok()?),
            };
            Some(SectionSplit {
                start: get_f64(x, "start")?,
                end: get_f64(x, "end")?,
                split,
            })
        })
        .collect();
    let notes = array("hand_notes")
        .iter()
        .filter_map(|x| {
            Some(NoteHand {
                midi: u8::try_from(x.get("midi")?.as_u64()?).ok()?,
                start_s: get_f64(x, "start_s")?,
                hand: Hand::from_key(x.get("hand")?.as_str()?)?,
            })
        })
        .collect();
    HandEdits { sections, notes }.normalized()
}

fn sidebar_json(choice: Option<SidebarChoice>) -> Value {
    match choice {
        None => Value::Null,
        Some(c) => obj(vec![
            ("open", Value::Bool(c.open)),
            ("narrow", Value::Bool(c.narrow)),
        ]),
    }
}

fn entry_json(e: &SongEntry) -> Value {
    let mut fields = vec![
        ("key", Value::String(e.key.0.clone())),
        ("path", Value::String(e.path.to_string_lossy().into_owned())),
        ("title", Value::String(e.title.clone())),
        ("duration_s", seconds(e.duration_s)),
        ("last_opened", Value::Uint(e.last_opened)),
        ("recent", Value::Bool(e.recent)),
    ];
    if let Some(s) = &e.settings {
        fields.push(("speed_pct", Value::Float(f64::from(s.speed_pct))));
        if let Some(span) = s.loop_span {
            fields.push((
                "loop",
                obj(vec![
                    ("start", seconds(span.start)),
                    ("end", seconds(span.end)),
                    ("on", Value::Bool(s.loop_on)),
                ]),
            ));
        }
        fields.push(("position_s", seconds(s.position_s)));
        if let Some(name) = &s.soundfont {
            fields.push(("soundfont", Value::String(name.clone())));
        }
        if let Some(name) = &s.midi_out {
            fields.push(("midi_out", Value::String(name.clone())));
        }
        if let Some(hand) = s.hand_mode.hand() {
            fields.push(("hands", Value::String(hand.key().into())));
        }
        if let Some(key) = s.hand_split {
            fields.push(("hand_split", Value::Uint(u64::from(key))));
        }
        if !s.hand_edits.sections.is_empty() {
            fields.push(("hand_sections", sections_json(&s.hand_edits.sections)));
        }
        if !s.hand_edits.notes.is_empty() {
            fields.push(("hand_notes", note_hands_json(&s.hand_edits.notes)));
        }
        if s.count_in.on() {
            fields.push((
                "count_in",
                obj(vec![
                    ("bars", Value::Uint(u64::from(s.count_in.bars))),
                    ("each_pass", Value::Bool(s.count_in.each_pass)),
                ]),
            ));
        }
        let r = s.tempo_ramp;
        if r != RampSettings::default() {
            fields.push((
                "tempo_ramp",
                obj(vec![
                    ("on", Value::Bool(r.on)),
                    ("start_pct", Value::Uint(u64::from(r.start_pct))),
                    ("target_pct", Value::Uint(u64::from(r.target_pct))),
                    ("step_pct", Value::Uint(u64::from(r.step_pct))),
                    ("clean_only", Value::Bool(r.clean_only)),
                ]),
            ));
        }
        let voices = s
            .voices
            .iter()
            .map(|(id, m)| {
                let mut voice = vec![
                    ("track", Value::Uint(id.track as u64)),
                    ("channel", Value::Uint(u64::from(id.channel))),
                ];
                if let Some(hand) = id.hand {
                    voice.push(("hand", Value::String(hand.key().into())));
                }
                voice.push(("visible", Value::Bool(m.visible)));
                voice.push(("audible", Value::Bool(m.audible)));
                voice.push(("volume", Value::Uint(u64::from(m.volume_pct))));
                obj(voice)
            })
            .collect();
        fields.push(("voices", Value::Array(voices)));
    }
    obj(fields)
}

/// Die Bibliothek als JSON (eingerückt, von Hand lesbar).
pub fn to_json(lib: &Library) -> String {
    let doc = obj(vec![
        ("schema", Value::Uint(SCHEMA)),
        (
            "globals",
            obj(vec![
                ("note_names", Value::Bool(lib.globals.note_names)),
                ("ui_lang", lang_json(lib.globals.ui_lang)),
                ("note_naming", naming_json(lib.globals.note_naming)),
                ("chord_marks", Value::Bool(lib.globals.chord_marks)),
                ("dynamics", Value::Bool(lib.globals.dynamics)),
                ("pedal", Value::Bool(lib.globals.pedal)),
                ("sidebar", sidebar_json(lib.globals.sidebar)),
                ("play_own_notes", Value::Bool(lib.globals.play_own_notes)),
                (
                    "soundfont",
                    lib.globals
                        .soundfont
                        .clone()
                        .map_or(Value::Null, Value::String),
                ),
                (
                    "midi_out",
                    lib.globals
                        .midi_out
                        .clone()
                        .map_or(Value::Null, Value::String),
                ),
                (
                    "midi_latency_ms",
                    obj_owned(
                        lib.globals
                            .midi_latency_ms
                            .iter()
                            .map(|(n, ms)| (n.clone(), Value::Float(*ms)))
                            .collect(),
                    ),
                ),
                (
                    "keyboard",
                    lib.globals
                        .keyboard
                        .clone()
                        .map_or(Value::Null, Value::String),
                ),
            ]),
        ),
        (
            "songs",
            Value::Array(lib.songs.iter().map(entry_json).collect()),
        ),
        (
            "soundfonts",
            Value::Array(lib.fonts.iter().map(font_json).collect()),
        ),
    ]);
    // Nur nicht endliche Zahlen scheitern; `seconds` und `speed_pct` sind immer endlich, weil
    // sie aus Uhr und Regler kommen. Zur Sicherheit trotzdem ohne Panic.
    doc.to_string_pretty()
        .unwrap_or_else(|_| format!("{{\"schema\": {SCHEMA}, \"songs\": []}}"))
}

/// Gemessene SoundFont ([[0028-limiter-und-lautstaerke-ausgleich]]).
fn font_json(f: &FontLevel) -> Value {
    obj(vec![
        ("sha256", Value::String(f.sha256.clone())),
        ("file", Value::String(f.stamp.file.clone())),
        ("size", Value::Uint(f.stamp.size)),
        ("modified", Value::Uint(f.stamp.modified)),
        ("lufs", Value::Float(f.lufs)),
        ("trim_db", Value::Float(f.trim_db)),
        ("method", Value::Uint(u64::from(f.method))),
    ])
}

/// Unbrauchbar (kein Hash aus 64 Hex-Zeichen, keine Messung) → `None`.
fn font_from(v: &Value) -> Option<FontLevel> {
    let sha256 = v
        .get("sha256")
        .and_then(Value::as_str)
        .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))?
        .to_ascii_lowercase();
    Some(FontLevel {
        sha256,
        stamp: FontStamp {
            file: get_name(v, "file").unwrap_or_default(),
            size: v.get("size").and_then(Value::as_u64).unwrap_or(0),
            modified: v.get("modified").and_then(Value::as_u64).unwrap_or(0),
        },
        lufs: get_f64(v, "lufs")?,
        trim_db: get_f64(v, "trim_db")
            .unwrap_or(0.0)
            .clamp(-TRIM_MAX_DB, TRIM_MAX_DB),
        method: u32::try_from(v.get("method").and_then(Value::as_u64)?).ok()?,
    })
}

/// Notennamen-System als `"german"`/`"english"`, nicht gewählt: `null`.
fn naming_json(naming: Option<NoteNaming>) -> Value {
    match naming {
        None => Value::Null,
        Some(NoteNaming::German) => Value::String("german".into()),
        Some(NoteNaming::English) => Value::String("english".into()),
    }
}

/// Fehlt das Feld (Bibliothek vor i18n Phase a) oder ist es unbrauchbar: nicht gewählt.
fn naming_from(v: Option<&Value>) -> Option<NoteNaming> {
    match v.and_then(Value::as_str)? {
        "german" => Some(NoteNaming::German),
        "english" => Some(NoteNaming::English),
        _ => None,
    }
}

fn lang_json(lang: Option<Lang>) -> Value {
    match lang {
        None => Value::Null,
        Some(Lang::German) => Value::String("de".into()),
        Some(Lang::English) => Value::String("en".into()),
    }
}

/// Fehlt das Feld (Bibliothek vor i18n Phase c) oder ist es unbrauchbar: wie das System.
fn lang_from(v: Option<&Value>) -> Option<Lang> {
    match v.and_then(Value::as_str)? {
        "de" => Some(Lang::German),
        "en" => Some(Lang::English),
        _ => None,
    }
}

fn get_bool(v: &Value, key: &str, default: bool) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(default)
}

/// Ein nicht leerer Dateiname ohne Pfadanteil (sonst `None`).
fn get_name(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty() && !n.contains('/') && *n != "." && *n != "..")
        .map(str::to_string)
}

/// Ein nicht leerer Gerätename (Portnamen dürfen alles enthalten, sie werden nie ein Pfad).
fn get_text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|n| !n.trim().is_empty())
        .map(str::to_string)
}

/// Latenz-Ausgleich pro Gerät: Objekt Name → ms, unbrauchbare Werte fallen weg, geklemmt auf
/// 0 … [`MAX_LATENCY_MS`].
fn latencies_from(v: Option<&Value>) -> Vec<(String, f64)> {
    let Some(Value::Object(fields)) = v else {
        return Vec::new();
    };
    fields
        .iter()
        .filter(|(n, _)| !n.trim().is_empty())
        .filter_map(|(n, ms)| {
            let ms = ms.as_f64().filter(|x| x.is_finite())?;
            Some((n.clone(), ms.clamp(0.0, MAX_LATENCY_MS)))
        })
        .collect()
}

fn get_f64(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|x| x.is_finite())
}

fn sidebar_from(v: Option<&Value>) -> Option<SidebarChoice> {
    let v = v?;
    Some(SidebarChoice {
        open: v.get("open")?.as_bool()?,
        narrow: v.get("narrow")?.as_bool()?,
    })
}

fn voice_from(v: &Value) -> Option<(VoiceId, VoiceMix)> {
    let track = usize::try_from(v.get("track")?.as_u64()?).ok()?;
    let channel = u8::try_from(v.get("channel")?.as_u64()?).ok()?;
    // Fehlt (vor Schritt 13) oder unbekannt: die ganze Stimme.
    let hand = v
        .get("hand")
        .and_then(Value::as_str)
        .and_then(Hand::from_key);
    Some((
        VoiceId {
            track,
            channel,
            hand,
        },
        {
            let visible = get_bool(v, "visible", false);
            VoiceMix {
                visible,
                audible: get_bool(v, "audible", true),
                // Fehlt (vor Schritt 16): Standard; `volumes_saved` sagt es dem Aufrufer.
                volume_pct: volume_of(v).unwrap_or(VoiceMix::standard_pct(visible)),
            }
        },
    ))
}

/// Lautstärke einer Stimme (0–100 %), falls gespeichert.
fn volume_of(v: &Value) -> Option<u8> {
    v.get("volume")
        .and_then(Value::as_u64)
        .map(|x| x.min(100) as u8)
}

fn settings_from(v: &Value) -> Option<SongSettings> {
    // Ohne Stimmen und Tempo wurde nie etwas gespeichert.
    if v.get("voices").is_none() && v.get("speed_pct").is_none() {
        return None;
    }
    let d = SongSettings::default();
    let lp = v.get("loop");
    let loop_span = lp.and_then(|l| LoopSpan::new(get_f64(l, "start")?, get_f64(l, "end")?));
    Some(SongSettings {
        voices: v
            .get("voices")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(voice_from).collect())
            .unwrap_or_default(),
        speed_pct: get_f64(v, "speed_pct").map_or(d.speed_pct, |x| x as f32),
        loop_span,
        loop_on: loop_span.is_some() && lp.is_some_and(|l| get_bool(l, "on", false)),
        position_s: get_f64(v, "position_s").unwrap_or(0.0).max(0.0),
        soundfont: get_name(v, "soundfont"),
        midi_out: get_text(v, "midi_out"),
        hand_mode: HandMode::of(
            v.get("hands")
                .and_then(Value::as_str)
                .and_then(Hand::from_key),
        ),
        count_in: count_in_from(v.get("count_in")),
        tempo_ramp: ramp_from(v.get("tempo_ramp")),
        volumes_saved: v
            .get("voices")
            .and_then(Value::as_array)
            .is_none_or(|a| a.is_empty() || a.iter().any(|x| volume_of(x).is_some())),
        // Nur Tasten A0–C8.
        hand_split: v
            .get("hand_split")
            .and_then(Value::as_u64)
            .and_then(|k| u8::try_from(k).ok())
            .filter(|k| (21..=108).contains(k)),
        hand_edits: hand_edits_from(v),
    })
}

/// Vorzähler: fehlt (ältere Einträge) oder unbrauchbar = aus.
fn count_in_from(v: Option<&Value>) -> CountInSettings {
    let Some(v) = v else {
        return CountInSettings::default();
    };
    CountInSettings {
        bars: v
            .get("bars")
            .and_then(Value::as_u64)
            .filter(|&b| b <= u64::from(CountInSettings::MAX_BARS))
            .map_or(0, |b| b as u32),
        each_pass: get_bool(v, "each_pass", false),
    }
}

/// Tempo steigern: fehlende Felder = Standard, Werte in die Grenzen.
fn ramp_from(v: Option<&Value>) -> RampSettings {
    let d = RampSettings::default();
    let Some(v) = v else {
        return d;
    };
    let pct = |key, default: u32| {
        v.get(key)
            .and_then(Value::as_f64)
            .filter(|x| x.is_finite())
            .map_or(default, |x| x.round().clamp(0.0, 1000.0) as u32)
    };
    RampSettings {
        on: get_bool(v, "on", d.on),
        start_pct: pct("start_pct", d.start_pct),
        target_pct: pct("target_pct", d.target_pct),
        step_pct: pct("step_pct", d.step_pct),
        clean_only: get_bool(v, "clean_only", d.clean_only),
    }
    .fitted()
}

/// Ein Eintrag braucht Schlüssel und Pfad, alles andere hat einen Standard.
fn entry_from(v: &Value) -> Option<SongEntry> {
    let key = v.get("key")?.as_str()?.to_string();
    let path = PathBuf::from(v.get("path")?.as_str()?);
    let title = v.get("title").and_then(Value::as_str).map_or_else(
        || {
            path.file_stem()
                .map_or_else(|| "Song".into(), |s| s.to_string_lossy().into_owned())
        },
        str::to_string,
    );
    Some(SongEntry {
        key: SongKey(key),
        title,
        duration_s: get_f64(v, "duration_s").unwrap_or(0.0),
        last_opened: v.get("last_opened").and_then(Value::as_u64).unwrap_or(0),
        recent: get_bool(v, "recent", true),
        settings: settings_from(v),
        path,
    })
}

/// Liest eine Bibliothek. Kaputt ist nur, was kein JSON-Objekt mit Schema ist; einzelne
/// unbrauchbare Felder fallen auf ihren Standard, unbrauchbare Einträge (ohne Schlüssel oder
/// Pfad) und doppelte Schlüssel fallen weg.
pub fn from_json(text: &str) -> Result<Library, LoadError> {
    let doc = rune_json::parse_owned(text).map_err(|e| LoadError::Corrupt(e.to_string()))?;
    if doc.as_object().is_none() {
        return Err(LoadError::Corrupt("kein Objekt".into()));
    }
    let schema = doc
        .get("schema")
        .and_then(Value::as_u64)
        .ok_or_else(|| LoadError::Corrupt("Schema fehlt".into()))?;
    if schema > SCHEMA {
        return Err(LoadError::TooNew(schema));
    }
    let globals = doc.get("globals");
    let globals = Globals {
        note_names: globals.is_none_or(|g| get_bool(g, "note_names", true)),
        ui_lang: globals.and_then(|g| lang_from(g.get("ui_lang"))),
        note_naming: globals.and_then(|g| naming_from(g.get("note_naming"))),
        chord_marks: globals.is_none_or(|g| get_bool(g, "chord_marks", true)),
        dynamics: globals.is_none_or(|g| get_bool(g, "dynamics", true)),
        pedal: globals.is_none_or(|g| get_bool(g, "pedal", true)),
        sidebar: sidebar_from(globals.and_then(|g| g.get("sidebar"))),
        play_own_notes: globals.is_some_and(|g| get_bool(g, "play_own_notes", false)),
        soundfont: globals.and_then(|g| get_name(g, "soundfont")),
        midi_out: globals.and_then(|g| get_text(g, "midi_out")),
        midi_latency_ms: latencies_from(globals.and_then(|g| g.get("midi_latency_ms"))),
        keyboard: globals.and_then(|g| get_text(g, "keyboard")),
    };
    let mut songs: Vec<SongEntry> = Vec::new();
    for e in doc
        .get("songs")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(entry_from)
    {
        if !songs.iter().any(|s| s.key == e.key) {
            songs.push(e);
        }
    }
    let mut fonts: Vec<FontLevel> = Vec::new();
    for f in doc
        .get("soundfonts")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(font_from)
    {
        if !fonts.iter().any(|known| known.sha256 == f.sha256) {
            fonts.push(f);
        }
    }
    Ok(Library {
        globals,
        songs,
        fonts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::*;
    use std::path::Path;

    #[test]
    fn the_key_is_the_sha256_of_the_content() {
        // Bekannter Testvektor (FIPS 180-2).
        assert_eq!(
            song_key(b"abc").as_str(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let bytes = std::fs::read(SONG).unwrap();
        assert_eq!(song_key(&bytes), song_key(&bytes.clone()));
        assert_ne!(song_key(&bytes), song_key(&bytes[1..]));
    }

    /// Alle Felder überstehen den Weg durch JSON.
    #[test]
    fn json_round_trip_keeps_every_field() {
        let mut lib = Library {
            globals: Globals {
                note_names: false,
                ui_lang: Some(Lang::German),
                note_naming: Some(NoteNaming::English),
                chord_marks: false,
                dynamics: false,
                pedal: false,
                sidebar: Some(SidebarChoice {
                    open: false,
                    narrow: true,
                }),
                play_own_notes: true,
                soundfont: Some("GeneralUser-GS.sf2".into()),
                midi_out: Some("MB PRO.DX".into()),
                midi_latency_ms: vec![("MB PRO.DX".into(), 12.5), ("Modul/2".into(), 0.0)],
                keyboard: Some("Digital Piano".into()),
            },
            songs: Vec::new(),
            fonts: vec![FontLevel {
                sha256: "ab".repeat(32),
                stamp: FontStamp {
                    file: "Timbres Of Heaven.sf2".into(),
                    size: 395_249_188,
                    modified: 1_483_401_600,
                },
                lufs: -11.5,
                trim_db: -1.5,
                method: 1,
            }],
        };
        lib.open(
            &key("aa"),
            Path::new("/Noten/Für Elise.mid"),
            "Für Elise",
            180.5,
            1_797_600_000,
        );
        lib.update(&key("aa"), settings());
        lib.open(
            &key("bb"),
            Path::new("/Noten/neu.mid"),
            "neu",
            3.0,
            1_797_600_100,
        );
        lib.forget_recent(&key("bb"));
        let text = to_json(&lib);
        assert!(text.contains("\"schema\": 1"), "{text}");
        assert_eq!(from_json(&text), Ok(lib));
    }

    /// Einträge von vor Schritt 15 (ohne `count_in`/`tempo_ramp`): Vorzähler aus, Steigern mit
    /// Standardwerten aus; der Rest bleibt, wie er war. Unbrauchbare Werte fallen auf den
    /// Standard bzw. in die Grenzen.
    #[test]
    fn entries_before_step_15_get_practice_aids_off() {
        let lib = from_json(
            r#"{"schema": 1, "songs": [
            { "key": "aa", "path": "/x.mid", "title": "x", "duration_s": 10, "speed_pct": 70,
              "loop": { "start": 2, "end": 4, "on": true }, "position_s": 3,
              "voices": [ { "track": 1, "channel": 0, "visible": true, "audible": true } ] },
            { "key": "bb", "path": "/y.mid", "speed_pct": 80,
              "count_in": { "bars": 7, "each_pass": "ja" },
              "tempo_ramp": { "on": true, "start_pct": 10, "target_pct": 300, "step_pct": 0 } }
            ]}"#,
        )
        .unwrap();
        let old = lib.songs[0].settings.as_ref().unwrap();
        assert_eq!(old.count_in, CountInSettings::default());
        assert!(!old.count_in.on());
        assert_eq!(old.tempo_ramp, RampSettings::default());
        assert_eq!(old.speed_pct, 70.0);
        assert!(old.loop_on);
        let odd = lib.songs[1].settings.as_ref().unwrap();
        assert!(odd.volumes_saved, "ohne Stimmen nichts zu ergänzen");
        assert_eq!(odd.count_in.bars, 0, "mehr als 2 Takte gibt es nicht");
        assert!(!odd.count_in.each_pass);
        assert_eq!(
            odd.tempo_ramp,
            RampSettings {
                on: true,
                start_pct: 25,
                target_pct: 100,
                step_pct: 1,
                clean_only: false,
            }
        );
        // Standardwerte schreiben nichts (die Datei bleibt so knapp wie vorher).
        let text = to_json(&lib);
        assert_eq!(text.matches("count_in").count(), 0, "{text}");
        assert_eq!(text.matches("tempo_ramp").count(), 1, "{text}");
    }

    /// Bibliothek vor Schritt 16: Stimmen nur mit an/aus. Sichtbar/hörbar bleiben, die
    /// Lautstärke ist der Standard (sichtbar 100 %, sonst 50 %), und `volumes_saved` ist aus,
    /// damit die App die mitspielende Hand nachzieht. Akkord-Markierungen: an.
    #[test]
    fn entries_before_step_16_get_standard_volumes() {
        let lib = from_json(
            r#"{"schema": 1, "globals": { "note_names": false }, "songs": [
            { "key": "aa", "path": "/x.mid", "speed_pct": 70,
              "voices": [ { "track": 1, "channel": 0, "visible": true, "audible": true },
                          { "track": 2, "channel": 1, "visible": false, "audible": false },
                          { "track": 3, "channel": 2, "visible": false, "audible": true } ] },
            { "key": "bb", "path": "/y.mid", "speed_pct": 80,
              "voices": [ { "track": 1, "channel": 0, "visible": true, "audible": true,
                            "volume": 140 } ] }
            ]}"#,
        )
        .unwrap();
        assert!(lib.globals.chord_marks && !lib.globals.note_names);
        assert!(
            lib.globals.dynamics && lib.globals.pedal,
            "vor Dynamik: beides an"
        );
        assert_eq!(lib.globals.note_naming, None, "vor i18n: nicht gewählt");
        assert_eq!(
            lib.globals.ui_lang, None,
            "vor i18n Phase c: wie das System"
        );
        let old = lib.songs[0].settings.as_ref().unwrap();
        assert!(!old.volumes_saved);
        let mixes: Vec<VoiceMix> = old.voices.iter().map(|v| v.1).collect();
        assert_eq!(
            mixes,
            [VoiceMix::SHOWN, VoiceMix::OFF, VoiceMix::HEARD],
            "an/aus bleibt, Lautstärke Standard"
        );
        let new = lib.songs[1].settings.as_ref().unwrap();
        assert!(new.volumes_saved);
        assert_eq!(new.voices[0].1.volume_pct, 100, "auf 100 % begrenzt");
        // Geschrieben wird die Lautstärke immer mit.
        let text = to_json(&lib);
        assert_eq!(text.matches("\"volume\"").count(), 4, "{text}");
        assert!(
            from_json(&text).unwrap().songs[0]
                .settings
                .as_ref()
                .unwrap()
                .volumes_saved
        );
    }

    #[test]
    fn latency_compensation_is_clamped() {
        let lib = from_json(
            r#"{"schema": 1, "globals": {"midi_latency_ms": {"A": -3, "B": 9000, "C": 7}}}"#,
        )
        .unwrap();
        assert_eq!(
            lib.globals.midi_latency_ms,
            [
                ("A".into(), 0.0),
                ("B".into(), MAX_LATENCY_MS),
                ("C".into(), 7.0)
            ]
        );
    }

    #[test]
    fn broken_and_newer_files_are_errors() {
        assert!(matches!(
            from_json("{\"schema\": 1, "),
            Err(LoadError::Corrupt(_))
        ));
        assert!(matches!(from_json(""), Err(LoadError::Corrupt(_))));
        assert!(matches!(from_json("[1, 2]"), Err(LoadError::Corrupt(_))));
        assert!(matches!(
            from_json("{\"songs\": []}"),
            Err(LoadError::Corrupt(_))
        ));
        assert_eq!(
            from_json("{\"schema\": 7, \"songs\": []}"),
            Err(LoadError::TooNew(7))
        );
        assert_eq!(from_json("{\"schema\": 1}"), Ok(Library::default()));
    }

    /// Einzelne unbrauchbare Felder verwerfen nicht die ganze Datei.
    #[test]
    fn bad_fields_fall_back_to_defaults() {
        let text = r#"{
          "schema": 1,
          "globals": { "note_names": "ja", "note_naming": "klingonisch", "ui_lang": "tlh", "sidebar": { "open": 1 }, "play_own_notes": 1,
                       "soundfont": "../../etc/passwd", "midi_out": "  ", "keyboard": 3,
                       "midi_latency_ms": { "A": "x", "": 4 } },
          "songs": [
            { "key": "aa", "path": "/x.mid", "speed_pct": "schnell", "position_s": -4,
              "soundfont": 7,
              "loop": { "start": 8, "end": 4, "on": true },
              "voices": [ { "track": 1, "channel": 300 }, { "track": 2, "channel": 1 } ] },
            { "path": "/ohne-schluessel.mid" },
            { "key": "aa", "path": "/doppelt.mid" }
          ]
        }"#;
        let lib = from_json(text).unwrap();
        assert_eq!(lib.globals, Globals::default());
        assert_eq!(lib.songs.len(), 1);
        let e = &lib.songs[0];
        assert_eq!(e.title, "x");
        assert!(e.recent);
        let s = e.settings.as_ref().unwrap();
        assert_eq!(s.speed_pct, 100.0);
        assert_eq!(s.position_s, 0.0);
        assert_eq!(s.loop_span, None);
        assert!(!s.loop_on);
        assert_eq!(s.soundfont, None, "kein Name");
        assert_eq!(s.midi_out, None);
        assert_eq!(
            s.voices,
            vec![(
                VoiceId {
                    track: 2,
                    channel: 1,
                    hand: None,
                },
                VoiceMix::HEARD
            )]
        );
    }

    #[test]
    fn unusable_soundfont_entries_are_dropped() {
        let good = "cd".repeat(32);
        let text = format!(
            r#"{{"schema": 1, "soundfonts": [
                {{"sha256": "{good}", "file": "a.sf2", "lufs": -20.0, "method": 1, "trim_db": 99}},
                {{"sha256": "{good}", "file": "doppelt.sf2", "lufs": -1.0, "method": 1}},
                {{"sha256": "kurz", "lufs": -20.0, "method": 1}},
                {{"sha256": "{}", "method": 1}},
                {{"sha256": "{}", "file": "../x", "lufs": -9.0}}
            ]}}"#,
            "ef".repeat(32),
            "01".repeat(32)
        );
        let lib = from_json(&text).unwrap();
        assert_eq!(lib.fonts.len(), 1, "{:?}", lib.fonts);
        assert_eq!(lib.fonts[0].stamp.file, "a.sf2");
        assert_eq!(lib.fonts[0].trim_db, TRIM_MAX_DB);
        assert!(from_json(r#"{"schema": 1}"#).unwrap().fonts.is_empty());
    }
}
