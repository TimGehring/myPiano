//! Adapter Dateisystem: Dateien in einen Ordner der App kopieren (SoundFonts; auf dem iPad
//! auch Songs nach `Documents/Songs`, [[ipad-port]] Nr. 8), ohne zu überschreiben.

use std::path::{Path, PathBuf};

use crate::soundfonts::title_of;

/// Kopiert `src` in den Ordner (legt ihn an) und gibt den Zielpfad zurück. Liegt die Datei
/// schon dort, bleibt alles, wie es ist. Gibt es den Namen schon mit anderem Inhalt, wird
/// „Name 2.ext“, „Name 3.ext“, … daraus; mit gleichem Inhalt wird die vorhandene genommen.
/// Kopiert wird erst unter einem versteckten Namen und dann umbenannt: Ein abgebrochener
/// Import hinterlässt keine halbe Datei in der Liste.
pub fn copy_into(src: &Path, dir: &Path) -> Result<PathBuf, String> {
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| (crate::i18n::current().errors.no_file_name)(&src.display().to_string()))?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if let (Ok(a), Ok(b)) = (src.canonicalize(), dir.canonicalize())
        && a.parent() == Some(b.as_path())
    {
        return Ok(a);
    }
    let stem = title_of(name);
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    for n in 1.. {
        let candidate = if n == 1 {
            dir.join(name)
        } else {
            dir.join(if ext.is_empty() {
                format!("{stem} {n}")
            } else {
                format!("{stem} {n}.{ext}")
            })
        };
        if candidate.exists() {
            if same_content(src, &candidate) {
                return Ok(candidate);
            }
            continue;
        }
        let file_name = candidate
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(name);
        let part = dir.join(format!(".{file_name}.part"));
        let copied = std::fs::copy(src, &part).and_then(|_| std::fs::rename(&part, &candidate));
        if let Err(e) = copied {
            let _ = std::fs::remove_file(&part);
            return Err(format!("{name}: {e}"));
        }
        return Ok(candidate);
    }
    unreachable!("1.. endet nie")
}

fn same_content(a: &Path, b: &Path) -> bool {
    let len = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    if len(a).is_none() || len(a) != len(b) {
        return false;
    }
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}
