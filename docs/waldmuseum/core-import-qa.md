# Waldmuseum – isolierte Kernteam-Importprüfung (29.12.2026)

## Unveränderter Import

Reservierung E199-E201-MUSEUM-IMPORT, abgestimmte Übergabe `doti-6faaadbf3efb`. Isolierter Branch `feature/e199-e201-waldmuseum-import` auf Basis `b83e1867dbc131c13685960d0db794bc97263f32`, ohne Eingriff in den gemeinsamen Spieleinstieg. Upstream `feature/waldmuseum`: `b8cec5e42172cf3b0c0bedeb512ef5702b9dfd6e` (88 Pfade) und `7efaa4bf1dc99e55b9f99dff50333c88ad51f868` (11 Pfade). Lokale Cherry-picks `c9c24205a6bc6ab5e0a6069985ba8f65f624aeb4` und `96829ba771a4b0b3454731ecbc24d0e66d62d42a`.

Tatsächliche Git-Prüfung: 99/99 ausschließlich neu hinzugefügte Pfade, alle Modi und Blob-IDs identisch mit der Upstream-Spitze, vollständige exakte Liste [dateien.txt](dateien.txt), alle 99 Dateien materialisiert. Keine Änderung außerhalb der reservierten sechs Bereiche, `git diff --check` erfolgreich. Diese getrennte QA-Notiz ist die einzige zusätzliche Datei. Der vorherige QA-Pin `19f87fb663fdc9b398554931b2705bfa03efac29` bleibt unter `qa/geometry-pin-19f87fb6` erhalten.

## Tatsächlich neu geprüfte Daten

Ausgeführt im isolierten Windows-Checkout `E:/lc-e250-geometry-v2-20261229` auf `96829ba7` (Konsolenausgabe; keine zusätzliche Rohbilddatei oder native Aufzeichnung erzeugt):

| Befehl | Ergebnis |
| --- | --- |
| `python -B tools/waldmuseum/check_run.py docs/waldmuseum/film.tsv` | Exit 0: 350 Protokollzeilen, 1 eindeutiger Fund, 1.374998 m², Schwelle 98 %. |
| `python -B tools/waldmuseum/check_run.py --all docs/waldmuseum/feldrunde.tsv` | Exit 0: 112 Protokollzeilen, 16 eindeutige Funde, 52.726449 m², Schwelle 98 %. |
| `python -B tools/waldmuseum/caps.py --check` | Exit 1: `ModuleNotFoundError: No module named 'verify_models'`. Der E200-Prüfer `assets/studio/discoveries/verify_models.py` ist im Git-Baum vorhanden, im Sparse-Checkout aber nicht materialisiert. Zusätzlich fehlt nach tatsächlichem `import PIL` Pillow in Python 3.15. Keine Abhängigkeit installiert, kein Drape-Recompute behauptet. |

Unabhängige schlanke Standardbibliothek-Prüfung über exakte Git-Blobs: 7/7 Kappen `assets/museum/caps/*.bin`, Magic `DRP2`, 97×97 gepaarte Rasterfelder, jeweils 37 658 Byte; Radius/Höhe stimmen exakt mit aktuellem `assets/balancing.toml` und `art/claude-cozy/discoveries/manifest.json` überein. 28/28 im Originalmanifest bezeichnete Originaldateien per SHA-256 aus Git bestätigt. Dies prüft Binärheader, Größen, Maße und Originaldateiidentität, **nicht** die erneute Berechnung der geometrischen Hüllen.

Upstream-Belege bleiben bytegenau erhalten: [abnahme.md](abnahme.md) dokumentiert u. a. historische 11/11 Tests auf `b8cec5e4`, Film und Bilder sowie weitere isolierte Typprüfung. [film.tsv](film.tsv) und [feldrunde.tsv](feldrunde.tsv) sind die beiden jetzt erneut geprüften Protokolle; keine neue Bild- oder Hörbewertung. Der stumme Film und die separate damalige Szene sind kein Ergebnis des aktuell integrierten Spiels.

## Getrennter aktueller Produktblocker

Aktueller gemeinsamer Produkt-Compilerlauf auf `365891b11206bacb841ee35d18cf635604657eab` (separater Checkout, ohne Museumseinbindung, Exit 101 nach 98.2237754 s) scheitert bereits für `forest_planet_global_play` mit sieben Fehlern. Darunter E0282, E0308, E0599 (`StationOwnerRead::paid_stage`) und E0277 (`[u8; 41]: serde::Serialize`). Nachweise `E:/lunar-cleaner-playtests/E250-QA-365891b1/compiler/check-meta.txt` SHA-256 `5E953376BDA35C4363B63D75F65647EC4753C346E6CFFE5B525B5DD97D58C664`, `check.txt` SHA-256 `94412DA16111E387FD750E6C3C501010C7B5A0E650499371DD711CEF2D0CD3B2`. Kein Museum-Fehler daraus ableiten. Die getrennte Typprüfung des Museum-Beispiels ist für den nachstehenden exakten Import-Pin erfolgreich; keine Aussage über neuere Quellstände.

## Offen / keine Freigabe

Das Museum ist ein eigenständiges Beispiel, kein produktiver Spieleinstieg. Offen bleiben: tatsächlicher Live-Save/Cold-Resume und Koop samt eingefrorener Katalogkennung im gemeinsamen Weltprofil, integrierte UI/Fokus/Bedienung, reale Hindernisse/Streaming und Heimatbasis, vollständige Laufzeit-Asset-/Paketclosure einschließlich Originalmodell-/Maskenpaaren und Herkunftshinweisen sowie native Bild-/Audio-/Performance-/Zwei-PC-Prüfung. Das historische Normal-Homebase-Beispiel wurde ausdrücklich nicht freigegeben. Keine Ticketfreigabe für E199–E201, kein Abschluss von E250, keine Produkt-/Releasefreigabe. Kein Cargo-Test-, GPU- oder nativer Lauf im Rahmen dieses Imports; ausschließlich die gezielte Typprüfung unten.

## Gezielte aktuelle Museum-Metadatenprüfung

Im einzigen gemeinsamen CPU-Runner auf exakt `d1b8f5e6f277b33db93a070f5b5aa8699785c79f` (vor dieser Dokumentation), sauberer isolierter Windows-Checkout `E:/lc-e250-geometry-v2-20261229`. Vor Start und nach Ende tatsächlicher administrativer Prozesscheck ohne laufendes Cargo/rustc.

`cargo check --locked --offline -j1 --example forest_planet_museum` mit `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_INCREMENTAL=0`, `CARGO_TARGET_DIR=E:/lunar-cleaner-cache/target-run`. **Exit 0**, Compiler 12.27 s, Gesamtzeit 12.3630861 s. 14 Warnungen (ungenutzte Importe/veraltete Atomic-Methode), keine Fehler. Nachweise `E:/lunar-cleaner-playtests/E250-QA-d1b8f5e6/museum/check.txt`, SHA-256 `58DE63D57983C58F01644DF5D2F1BB6439FA796642CA66A135753F61E35D5EDA`; `check-meta.txt`, SHA-256 `9DFA99756A233FB65DD80D09542772F2DCCED8CA511C63EDB9BFA2E42EE9358F`. Quellpin unverändert, Arbeitsbaum sauber. Keine Tests ausgeführt, keine native/visuelle oder produktive Freigabe. Der getrennte Produkt-Compilerfehler auf `365891b1` bleibt hiervon unberührt.

## Aktuelle isolierte Museum-CPU-Suite auf Main

Exakter koordinierter Main-Pin `13c725bd67bb420f54520c7b8b6ad43bf5f5117a`, vorheriger Import-Branch erhalten. Nur die vorhandenen sieben originalen LOD0-GLBs und sieben Silhouettenmasken aus dem exakten Git-Stand im Sparse-Checkout materialisiert; keine neuen Assetdateien oder Quellcode. Isolierter Checkout `E:/lc-e250-geometry-v2-20261229`, ein einziger gemeinsamer CPU-Runner (Prozesscheck vor Start und nach Ende frei).

`cargo test --locked --offline -j1 --example forest_planet_museum -- museum --include-ignored --test-threads=1 --nocapture` mit `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_INCREMENTAL=0`, `CARGO_TARGET_DIR=E:/lunar-cleaner-cache/target-run`. **Exit 0, 11/11 Tests bestanden**, 243 abgewählt, keine Fehler/ignorierten Tests. Compiler 3m02s, reine Tests 75.53 s, Gesamtzeit 258.5933592 s.

- 16/16 Funde aus realem 204912-Byte-Standard-Globe-Save rekonstruiert; alle sieben Familien mit Pointer-Eingaben (8/6/12/17/8/5/4 Schritte), Lunex-Trefferflächen 720p/Ultrawide/DPI geprüft.
- Tatsächlicher Localhost-Rejoin sowie Wiederholung/Restore; Solo und Host von 39.355 m auf 0.355 m herangelaufen, Sequenz 2 und ein Fund nach Cold-Restore aus 10575/10602 Byte.
- 16 Funde aus 901570 Byte kompaktem Frost, ohne neue Save-Felder; exakte Schwellengrenze, keine Center-Abkürzung, Wiederholung und Austausch, Profilvalidierung. Seeds 42/17/91 jeweils 16 Funde, 136817/123181/119929 Footprint-Zellen.

Rohlog `E:/lunar-cleaner-playtests/E250-QA-13c725bd/museum/test.txt` SHA-256 `72E5FA7269B9A8A74E3EE7F234B9EF5A6D52CE3CF5B160886CB372A5B902F248`, `test-meta.txt` SHA-256 `FBB5572E920FCEC3BE7F0A9CA65823D8F5F7029DE2834DFAC8C32F7D8A289C26`. Exakter Quellpin nach dem Lauf unverändert, Arbeitsbaum sauber. Dies ist die aktuelle CPU-Abnahme der **isolierten** 11 Museumtests, nicht des aktiven Spiels oder einer Zwei-PC-/GPU-/Audio-Runde und keine E199-E201-/E250-Ticketfreigabe.
