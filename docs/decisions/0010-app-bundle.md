# 0010 – App-Bundle mit `rune bundle`, ad-hoc signiert, SoundFont bleibt außerhalb

**Datum:** 2026-12-18 · **Status:** angenommen

## Kontext
Schritt 8: myPiano soll als normale macOS-App laufen, aus dem Finder ohne Terminal, mit Icon, und `.mid`/`.midi` per „Öffnen mit“ und Doppelklick öffnen. Bisher hingen Pfade an `CARGO_MANIFEST_DIR`, und die App startete nur per `cargo run`. Die App ist privat: keine Weitergabe, kein Apple-Developer-Zertifikat.

## Entscheidung
- **`rune bundle`** aus `rune-cli` in derselben gepinnten rev wie `rune` (`cargo install --git … --rev <pin> rune-cli --locked`). Die Konfiguration steht in `Cargo.toml` unter `[package.metadata.rune.bundle]`, nicht in Flags: Name `myPiano`, ID `de.timgehring.mypiano`, Binary `mypiano`, Kategorie Musik, nur das Format `app`.
- **Signatur ad-hoc** (`sign_identity = "-"`, `codesign --force --deep --sign -`), keine Notarisierung. Auf dem eigenen Mac reicht das: Eine lokal gebaute App hat kein Quarantäne-Attribut, Gatekeeper fragt also nicht.
- **Dateitypen** `mid:audio/midi::Viewer` und `midi:audio/midi::Viewer`, **ohne UTI**. Rune schreibt zu jeder angegebenen UTI eine `UTExportedTypeDeclarations`. `public.midi-audio` gehört aber dem System, eine App darf sie nicht exportieren. Ohne UTI stehen nur die Endungen in `CFBundleDocumentTypes`. Das reicht für „Öffnen mit“, und macOS ordnet beide Endungen `public.midi-audio` zu.
- **Doppelklick:** Den Standard-Handler setzt kein Bundle-Eintrag, das tut nur die Nutzerin oder der Nutzer (Finder „Informationen → Öffnen mit → Alle ändern…“) bzw. `NSWorkspace.setDefaultApplication(at:toOpen:)`. Das macht `scripts/install.sh` nach Rückfrage (`scripts/default-app.swift`).
- **Dateien öffnen:** `App::on_open_files` → erste Datei mit Endung `.mid`/`.midi` → `State::open_song`, wie Drag-and-drop. Kommt die Datei beim Start (vor `setup`), startet erst `setup` das Laden des Tons, mit Waker (sonst lüde die SoundFont zweimal, einmal davon ohne Waker).
- **Ressourcen:** (Nachtrag Schritt 9: entfällt, ohne Datei zeigt die App den Startbildschirm, siehe [[0011-bibliothek-pro-song]].) Nur der selbst erzeugte Demo-Song `test.mid` liegt im Bundle (`Contents/Resources/midi/test.mid`). Gefunden wird er über `current_exe()/../../Resources` (`Contents/MacOS/mypiano`). Außerhalb eines Bundles bleibt `CARGO_MANIFEST_DIR` der Fallback.
- **SoundFont nicht im Bundle**, weiter `~/Library/Application Support/myPiano/soundfonts/` (siehe [[0005-soundfont]]). Weitergabe von GeneralUser GS ist nicht ausdrücklich geregelt, und das Bundle bleibt kleiner (47 MB, fast nur die Binary; mit SoundFont ≈ 78 MB).
- **Icon:** Platzhalter als SVG im Repo (`assets/icon/myPiano.svg`), daraus `scripts/make-icon.sh` die `.icns` (AppKit rendert das SVG, `iconutil` packt). Die `.icns` liegt mit im Repo, damit `rune bundle` ohne Swift-Schritt baut.
- **Installieren:** `scripts/install.sh` baut, beendet nach Rückfrage eine laufende myPiano, ersetzt `~/Applications/myPiano.app` nach Rückfrage, registriert sie bei LaunchServices und meldet die Kopie in `target/bundle` ab (sonst bietet „Öffnen mit“ zwei an). `-y` beantwortet alle Fragen mit Ja.

## Alternativen
- **Konfiguration in `rune.toml`:** gleichwertig, aber eine weitere Datei. `Cargo.toml` hat ohnehin schon die Paketdaten.
- **Mit UTI `public.midi-audio`:** Rune exportiert sie dann. Eine System-UTI als eigene zu deklarieren, kann Launch Services durcheinanderbringen.
- **SoundFont mitliefern** (dann FluidR3_GM, MIT): erst sinnvoll, wenn die App weitergegeben wird.
- **`.icon` (Icon Composer):** braucht Xcode (`actool`). Für einen Platzhalter ist eine `.icns` aus einem SVG einfacher.
- **`App::single_instance`:** nicht nötig. Auf macOS schickt Launch Services Dateien an die schon laufende App (`'odoc'`).

## Folgen
- Bundle-Build: `rune bundle` → `target/bundle/myPiano.app` (Release, ohne `rune/tooling`: keine Rune-Flags, kein Inspect-Socket).
- Ohne SoundFont in Application Support ist die App auch im Bundle stumm, mit Hinweis.
- Ein Rune-Bump muss auch `rune-cli` neu installieren (rev in `scripts/install.sh` mitziehen).
