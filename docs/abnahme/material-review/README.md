# Materialprüfung E257–E259

## Einordnung

Diese lokale Messreihe dokumentiert die Optimierung bis `6dd48c36`. Die [Wegfahrt](pathwalk.mp4), die [Waldfahrt](grove.mp4) und der [Gang ins Wasser](bankwalk.mp4) gehören zu diesem Stand. Die [spätere Nahprüfung](../E257.md) ergänzt feinere Moosstriche, Erdkörnung, Stammkontakt und die Hauchstelle. Der [globale Vergleich](../global-materials/README.md) enthält die Aufnahmen und Kosten auf der gestreamten Kugel.

## Wiederholen

Seed 42, lokale Vorschau auf RTX 2070 SUPER, 1920 × 1080 physisch, Skalierung 1, AutoNoVsync. [Route](route.txt) und [Kontaktkameras](contact.txt) laufen nur in der isolierten Vorschau mit eigener Ausgabe. Pro Zeile stehen Name, Bildzahl, Licht, Auge XYZ, Blickziel XYZ und die gemeinsame XZ-Verschiebung. Y ist der Abstand über dem Gelände bzw. Wasserspiegel. Keine Änderung der Spielkamera außerhalb der Prüfung.

Mit leerem Zielordner und ohne FOREST_SAVE_PATH oder FOREST_LOAD in PowerShell aus dem Projektstamm starten.

```powershell
python tools/forest_preview_assets.py --out runtime-assets
python tools/forest_preview_assets.py --out runtime-assets --verify-only
$env:FOREST_PROOF = "$PWD/materialbilder"
$env:FOREST_REVIEW_ROUTE = "$PWD/docs/abnahme/material-review/route.txt"
cargo run --locked --example forest_planet_play
$env:FOREST_REVIEW_ROUTE = "$PWD/docs/abnahme/material-review/contact.txt"
cargo run --locked --example forest_planet_play
Remove-Item Env:FOREST_REVIEW_ROUTE,Env:FOREST_PROOF
```

Der dokumentierte Lauf nutzte direkt rustc mit den von Cargo gebauten Abhängigkeiten des Beispiels, einschließlich Bevy 0.20.1. Die Vergleichsbilder mit Präfix before zeigen den alten Boden und das alte Layout aus 258b9abd mit denselben Kameras. Die JPG-Vergleiche sind aus den nativen Vollbildern exportiert. Die MP4s enthalten aufeinanderfolgende Kamerapositionen mit 12 Bildern/s. Sie messen keine Echtzeitgeschwindigkeit.

## Kosten der beiden Materialstrecken

[Einzelwerte](frames.csv) und [Auswertung](report.py). Je Strecke 120 Positionen nach 80 bzw. 24 Vorlaufbildern, keine Screenshots während der Messung. Die erste Strecke führt vom Weg auf den Grasrand, die zweite von Land ins Flachwasser. qa1 nutzt die ursprüngliche Materialversion 32aed282 mit Messmodul. qa2 prüft die gewichtsabhängigen Texturabfragen und Habitatmasken. qa3 entspricht 6dd48c36 einschließlich der Korrektur des untergetauchten Bodens. Der spätere Bankanschluss gehört zur separaten Kontaktprüfung.

| Strecke | Version | Bildzeit P50/P95/P99 ms | Hauptwelt P50/P95/P99 ms | GPU P50/P95/P99 ms | 1 % Low FPS |
|---|---|---|---|---|---:|
| Weg | qa1 | 39,37 / 45,17 / 46,13 | 6,26 / 17,75 / 19,32 | 8,03 / 9,37 / 9,53 | 21,21 |
| Weg | qa3 | 35,89 / 39,37 / 41,28 | 5,35 / 15,54 / 17,06 | 7,10 / 8,02 / 8,37 | 23,77 |
| Ufer | qa1 | 16,22 / 18,77 / 19,24 | 5,47 / 9,31 / 10,66 | 4,03 / 5,28 / 5,73 | 45,08 |
| Ufer | qa3 | 15,61 / 17,56 / 18,25 | 5,05 / 8,64 / 11,50 | 3,82 / 5,10 / 5,35 | 53,06 |

Bildzeit aus Bevy Realzeit, Hauptwelt vom Messpunkt in First bis zum Messpunkt in Last. Hauptwelt umfasst weder alle CPU-Threads noch Präsentationswartezeit. GPU umfasst den Rendergraphen gemäß E172 und wird asynchron zurückgemeldet. Fehlende neue GPU-Messungen sind −1 und bleiben unberücksichtigt, je eine am Ufer bei qa1 und qa3. Perzentile nach nächsthöherem Rang. 1 % Low ist der Kehrwert der mittleren Dauer der langsamsten aufgerundeten 1 % der Bilder. Gleiche lokale Kamera, identische GPU und Auflösung, keine isolierte Kausalmessung oder Release-Profilierung. Auf dem Weg verfehlt bereits der Median die 16,67 ms des 60-FPS-Ziels. E256 braucht weiterhin den Gesamtvergleich mit Qualitätsprofilen, Uploads, Draw Calls und Speicher.

## Technische Belege der lokalen Messreihe

[71 Tests](tests.txt) einschließlich Habitatgrenzen, Uferfeld, Mips, Boden unter Wasser, Sitzkontakt und bestehender Fortschrittsprüfungen. [49 vorbereitete Maps](mips.txt) aus PREPARED nach den Formatprüfungen des Loaders. [check_maps.py](check_maps.py) vergleicht Rollen, Auflösung und vollständige Mipketten mit [allen angeforderten GLB-Gruppen](../E259/materials.tsv). Das optionale Argument ist die Standardausgabe eines neuen Routenlaufs. Keine fehlenden Maps im Abgleich. Der Vergleich prüft den CPU-Uploadpfad, keinen GPU-Speicherauszug.

Die lokale Vorschau baut die 100 Erdkacheln beim Start auf. Sie schaltet keine globalen Kugel-Chunks um. Für dynamische Übergänge stehen inzwischen die [Fahrt über die Würfelflächengrenze](../global-materials/seam.mp4), das [Kameraprotokoll](../global-materials/reference.txt) und die [Tests für Ursprungwechsel und LOD](../global-materials/global-tests.txt) zur Verfügung.

Die 49 vorbereiteten Maps und 71 Tests oben beziehen sich ausschließlich auf die frühe lokale Messreihe. Das spätere Paket enthält 58 externe PBR-Texturen. Bestanden sind [53 globale Tests](../global-materials/global-tests.txt) und [134 lokale Beta-Tests](../global-materials/beta-tests.txt). Die Messwerte aus der Tabelle sind kein Profil dieser späteren Fassung.

Playtest-Feedback ausstehend.
