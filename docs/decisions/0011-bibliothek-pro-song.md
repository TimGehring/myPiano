# 0011 – Bibliothek: Auswahl pro Song, zuletzt geöffnet

**Datum:** 2026-12-19 · **Status:** angenommen

## Kontext
Schritt 9: Wer einen Song übt, stellt jedes Mal dieselben Stimmen, dasselbe Tempo und denselben Loop ein. Das soll pro Song gespeichert und beim nächsten Öffnen wiederhergestellt werden. Dazu eine Liste der zuletzt geöffneten Songs, auf einem Startbildschirm (statt des Demo-Songs) und im Menü. Die App ist privat und läuft auf einem Mac, Daten bleiben lokal.

## Entscheidung
- **Eine Datei** `~/Library/Application Support/myPiano/library.json` (neben `soundfonts/`), mit `"schema": 1`. JSON, weil von Hand lesbar und reparierbar. Geschrieben mit `rune-json`, gehasht mit `rune-sha`: beide aus der gepinnten Rune-rev, ohne weitere Abhängigkeiten (kein serde).
- **Schlüssel = SHA-256 des Dateiinhalts** (hex). Umbenennen oder Verschieben ändert ihn nicht. Dazu pro Song der letzte Pfad (für die Liste und das Wiederöffnen), Titel, Dauer, zuletzt geöffnet (Unix-Sekunden).
  - **Datei geändert** (anderer Hash, aber derselbe Pfad wie ein bekannter Eintrag, z. B. in einer DAW nachbearbeitet): Der Eintrag wird übernommen und auf den neuen Hash umgeschlüsselt. Stimmen passen über ihre ID, Loop und Position werden an die neue Dauer angepasst.
  - Gleicher Inhalt unter zwei Pfaden: ein Eintrag, der zuletzt benutzte Pfad gilt.
- **Stimmen-ID = (Spur, Kanal)**, wie die Stimmen beim Import entstehen ([[0006-stimmen-spurwahl]]). Nicht der Index (verschiebt sich, wenn eine Stimme dazukommt) und nicht der Name (wird durchnummeriert und hängt vom Programm ab). Stimmen ohne gespeicherten Eintrag bekommen den Vorschlag (`suggest_mix`), gespeicherte ohne passende Stimme fallen weg.
- **Pro Song:** Sehen/Hören pro Stimme, Tempo, Loop A–B mit an/aus, letzte Position. **Global:** Notennamen, Wahl der Seitenleiste (`SidebarChoice` mit `open` und `narrow`, gilt wie bisher nur auf derselben Seite der 1100-pt-Schwelle). Unbekannter Song: Vorschlag, Tempo bleibt (wie bisher).
- **Rein und IO getrennt:** `library` (Datenmodell, JSON hin und zurück, Zuordnung der Stimmen, Liste, Debounce, „vor 3 Tagen“) ist reines Rust ohne Datei und Uhr; `library::store` liest und schreibt. Tests laufen mit eigenem temp-Verzeichnis. `Store::default_location()` liefert in Testbuilds und headless nie die echte Datei.
- **Änderungen erkennen per Vergleich, nicht per Aufruf:** `poll` vergleicht nach jedem Handler den gespeicherten Stand mit dem aktuellen (ohne Allokation: Slices und Zahlen). Weicht er ab, startet ein Debounce von 1 s (`Tx::wake_after`, kein Timer-Thread). Kein Setter muss daran denken, „dirty“ zu melden. Die Position zählt nur, solange angehalten ist: Während der Wiedergabe ändert sie sich jeden Frame und würde sonst ständig speichern.
- **Wann geschrieben wird:** 1 s nach der letzten Änderung, beim Wechsel des Songs (im Speicher, die Datei mit dem Debounce) und beim Beenden (`App::on_quit`, synchron, mit der aktuellen Position auch während der Wiedergabe). Nie pro Frame, nie im Audio-Thread: geschrieben wird im UI-Thread (Datei wenige KB, < 1 ms).
- **Atomar:** in `library.json.tmp` im selben Ordner schreiben, `sync_all`, dann `rename` über `library.json`. Ein Absturz mitten im Schreiben lässt die alte Datei stehen.
- **Kaputt oder zu neu** (`schema` > 1): Die Datei wird als `library.json.bak` gesichert (eine ältere `.bak` wird ersetzt), die App startet mit leerer Bibliothek und zeigt einen Hinweis über der Roll bzw. dem Startbildschirm. Kein Panic. Einzelne unbrauchbare Felder (falscher Typ) fallen auf den Standard zurück, ohne die ganze Datei zu verwerfen.
- **Liste:** die 10 zuletzt geöffneten, neueste zuerst. „Entfernen“ und „Liste leeren“ nehmen Songs nur aus der Liste, ihre Einstellungen bleiben (`recent: false`); öffnet man sie wieder, ist alles da. Höchstens 500 Einträge insgesamt, darüber fallen die am längsten nicht geöffneten weg.
- **Startbildschirm** statt Demo-Song, wenn ohne Datei gestartet (kein `--song`, nichts per Finder): im Roll-Bereich die Liste (Titel, Dauer, „zuletzt geübt vor …“), Button „Öffnen…“, Hinweis auf Drag-and-drop. Fehlende Dateien (beim Aufbau der Liste geprüft) ausgegraut mit „nicht gefunden“ und Entfernen-Button. Der Demo-Song fällt aus dem Bundle. Headless-Snapshots ohne `--song` nehmen weiter `test.mid` (deterministisch), Scene `start` zeigt den Startbildschirm mit Beispieleinträgen.
- **Menü:** Ablage → „Öffnen…“ (⌘O) und „Zuletzt geöffnet“ (`MenuItem::submenu`) mit denselben Einträgen (fehlende deaktiviert), Trenner, „Liste leeren“. Ändert sich die Liste, ersetzt `AppHandle::set_menu` das Menü (die `AppHandle` kommt per `App::init`-Closure in den State). Beim Bauen der App registriert `main` die Einträge mit leerer Liste (`App::menu_item`), `setup` setzt die echte: Ohne Einträge beim Start zeigte macOS das Menü nie, `set_menu` aus `init` scheitert mit `NotRunning`. Rune benennt Menüs englisch; `rune::set_labels` übersetzt „File“ → „Ablage“ und die Standardeinträge ins Deutsche. Der Menüname bleibt intern `"File"`, damit macOS es an die richtige Stelle (vor „Bearbeiten“) setzt.

## Alternativen
- **Schlüssel = Pfad:** einfach, aber Umbenennen oder Verschieben verliert alles. Der Hash kostet beim Öffnen < 1 ms (Datei liegt ohnehin im Speicher).
- **Eine Datei pro Song** (`songs/<hash>.json`): kein Umschreiben großer Dateien, aber die Liste müsste alle Dateien lesen. Bei ein paar hundert Songs ist eine Datei kleiner als 200 KB.
- **SQLite:** zu viel für ein paar Felder, und nicht von Hand lesbar.
- **serde + serde_json:** weniger Code für die Abbildung, aber zwei neue Abhängigkeiten. Die Abbildung von Hand ist auch die Stelle, an der wir fehlertolerant lesen (Feld für Feld mit Standardwert).
- **Speichern in jedem Setter melden** (`mark_dirty`): vergisst man leicht bei neuen Einstellungen. Der Vergleich in `poll` fängt alles ab.
- **Speichern in einem Hintergrund-Task:** Dann könnten sich zwei Schreibvorgänge überholen. Synchron im UI-Thread ist die Reihenfolge klar, die Datei ist klein.
- **Stimmen-ID = Name:** Namen sind abgeleitet (GM-Name, Durchnummerierung) und ändern sich mit der Datei leichter als Spur und Kanal.

## Folgen
- Beim Beenden kostet das Speichern einmal wenige ms.
- Zwei laufende myPiano-Prozesse überschreiben sich gegenseitig (der zuletzt schreibende gewinnt). Bei einer privaten Ein-Fenster-App hingenommen.
- Ein neues Schema-Feld lässt sich ohne Versionssprung ergänzen (fehlende Felder = Standard). Erst eine inkompatible Änderung braucht `schema: 2` und eine Migration.
