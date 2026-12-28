# E240 – Tatsächlich neueste Winterfigur im echten Waldplanet-Eintrag

**Korrektur der Herkunft:** 06979fa6 / `art/claude-cozy/infrastructure/player` aus Main war nur ein älterer Zwischenstand, **nicht** das gewünschte neueste Spielermodell. Die tatsächliche neueste Auftraggeber-Art befindet sich auf `origin/feature/art-figur` (`1e0cb67b`, Winterfigur 8d8fe937, Handschuhe b42c9019, Körperkorrektur b4623b8a). Diese Feststellung ersetzt ausdrücklich den ersten, inzwischen überholten Nachweis in `5ffb826f`.

## Quellintegration 6d270ffc

- Gemeinsamer Ego-Werkzeug-Mount verwendet die neuesten Produktionsaliases `models/player/hand_r.glb`, `models/player/hand_l.glb` aus dem exakt identifizierten Branch, keine historischen Handschuhe/kein älteres Infrastruktur-Asset. Alle authored Änderungen aus dem Figur-Branch sind übernommen: neue Griffabstände für die Mittengriffe, Feuerstein und Feuerzeug, separater Zeigefinger, Handfach schließt fest, korrekte Drehrichtung rechts +Y / links -Y. Bestehende Instanziierung, Gelenk-/Finger-Bindung, Griff-Marker, Sichtbarkeitswechsel und Skin-Hierarchie bleiben erhalten.
- `GlobalPlayerAvatar` lädt `models/player/host.glb`, die tatsächliche produktive Winterfigur mit orangefarbenem Parka, Fellkapuze, Schneebrille, Mütze und Schal. Belegt mit Ground am Ursprung, vorne -Z, oben +Y. Fußpunkt und Richtung stammen ausschließlich aus der akzeptierten Bewegung; reine Umrechnung in aktuellen LocalFrame. Die Instanz muss authored Ground, Camera und tatsächliches Mesh enthalten. Ausstehende/ungültige Instanz, Ego-Perspektive und Fahrzeugmodus bleiben verborgen. Sitzpfad und Koop-Autorität bleiben unberührt. Keine eingebetteten Animationsclips, keine neuen Animationen behauptet.

## Exakte Herkunftsprüfung

Branch `1e0cb67b` via Git archive separat nach `E:\lc-figure-1e0cb67b-reference\assets\models\player` extrahiert, ohne fremden Worktree zu verändern. Alle vier stehenden und sitzenden Körper-GLBs (Host/Gast) haben **identischen GLB-BIN und identische parsed JSON-Objekte** mit den jeweiligen `art/claude-cozy/figur/*_lod0.glb`, abgesehen von der vorgesehenen Umschreibung der 12 Bild-URIs (`../texturen/` zu `texturen/`, siehe `einbauen.py`). Alle 12 PNGs sind bytegenau dieselben Originale aus `art/claude-cozy/texturen`. Alle vier Ego-Handvarianten sind bytegenau ihre `art/claude-cozy/figur`-Originale. Die neuen Hände enthalten 6 eingebettete Texturen; der Körper referenziert die 12 tatsächlichen `models/player/texturen/*.png`.

| Tatsächlich verwendete Datei | Bytes | Skin-Gelenke je Skin | Finger-Gelenke | SHA256 |
| --- | ---: | --- | ---: | --- |
| host.glb | 5932592 | 6 / 6 / 12 | 16 | 3b60e3cde32dca8bc9b2d564916991bf6e25e0cb0544f8bfe489b18c6b752a57 |
| hand_r.glb | 2294880 | 6 | 8 | 191c732fb92d39327db7bc7c0d0e4fe651bcb99cf9998879123084d35c506311 |
| hand_l.glb | 2294696 | 6 | 8 | bc6cbb369d7562f47009018ca76cf92122f7900ad8f4bff9aa12b448b0eca1b8 |

## Restnachweis

Die endgültige Staging-Menge muss die neuen Runtime-Aliases samt 12 Texturen nach der Main-Übernahme enthalten. Der frühere 07ec2353-Paketstand ist ausdrücklich **nicht** für die neueste Figur gültig. Aktueller CPU-Test liest die echten Git-Aliases, prüft die Skin-Verträge und alle referenzierten Texturen auf Bytegleichheit. Native Instanzbereitschaft, volle visuelle Darstellung, Umschalten zwischen Ego-/Drittperson, Sitzdarstellung und Griffhaltung bleiben Bestandteil der gemeinsamen echten Windows-Spielabnahme im produktiven Eintrag. Keine GPU gestartet und keine fremden laufenden Spielinstanzen berührt.

## CPU- und Kandidaten-Nachlauf (6d270ffc)

Direkt gelinktes `examples/forest_global_player_avatar_cpu.rs`, tatsächliche neueste Winter-GLBs/alle 12 Körpertexturen gegen exakten Git-Export: **1/1 erfolgreich (0,06 s), Exit 0**. Dasselbe Executable anschließend gegen den tatsächlich neuen Paketkandidaten `E:\lc-stage-latest-player-b98a841c` erneut ausgeführt: **1/1 erfolgreich (0,04 s), Exit 0**, alle drei verwendeten Alias-Dateien und sämtliche 12 referenzierten PNGs exakt gleich dem Git-Export. Der Nachweis bezieht sich auf den Spieler-Teil des Kandidaten, nicht auf das Gesamtmanifest. `E240_WINTER_PLAYER_GLTF ... exact_alias=true` (Host 5932592 Bytes, Skins [6,6,12], 16 Finger, 12 Texturen; beide Hände ~2,295 MB, Skins [6], 8 Finger, jeweils 6 eingebettete Texturen). `E240_PLAYER_POSE active_frame=true latest_exact=true pending_hidden=true invalid_hidden=true teardown=true`.
