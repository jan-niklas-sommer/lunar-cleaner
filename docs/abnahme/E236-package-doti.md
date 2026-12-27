# E236 – Paketnachweis der aktivierten GLB-Modelle

## Abgrenzung

Die E226-Modelle liegen unter `assets/models/e226/`, nicht im Studio-Vertrag. `tools/e191_runtime_assets.json` und sein unabhängiger Pin bleiben unverändert: exakt 461 Basis-Assets einschließlich 450 Cozy-PNGs plus sechs Ambience-Dateien, zusammen 467. Originale unter `art/`, Blender-Dateien, Generatoren, npm und Editor-Nachweise sind keine Paketbeigaben.

## Zwei voneinander unabhängige Kontrollen

* `Package-Library.ps1`: Der Plan liest die produktiven, expliziten Modellpfade aus `src/models/{early,heavy,transport,work}.rs` aus genau dem angeforderten Git-Commit (nicht aus Tests). Zu jedem Modell sind LOD0, LOD1 und LOD2 erforderlich. Jeder Pfad und die Familien-README müssen als regulärer Blob getrackt sein; die Arbeitskopie wird gegen Git geprüft. Ein zusätzliches unregistriertes Tripel wird nicht einfach mitkopiert. Für abweichende zukünftige Registry-Syntax den Abgleich erweitern, nicht deaktivieren.
* `Verify-Playtest.ps1`: Nach der normalen Datei-/Inventarprüfung vergleicht der Offline-Prüfer den gesamten aktiven Satz mit einem vom Archivmanifest unabhängigen, vorab geprüften SHA-256. Kanonisierung: für jede GLB-Datei eine UTF-8-Zeile `relativer/Pfad:sha256-kleinbuchstaben\n`, ordinal nach Pfad aufsteigend. So fehlen selbst dann keine ganzen Slots unbemerkt, wenn ein neues Manifest mit passenden Einzelhashes erstellt wurde. Der Volltext der Familien-README ist separat gepinnt (nur CRLF/LF wird normalisiert). Ein Austausch durch ein anderes gültiges LOD oder eine nachträglich hinzugefügte Rohquelle wird abgelehnt.
* Bei einer beabsichtigten Aktivierungsänderung nur die tatsächlich im Produktionsstand referenzierten, vollständig freigegebenen Tripel und ihre tatsächlichen Bytes pinnen. Nicht gleichzeitig alte und neue Gesamtdigests erlauben: sonst könnte ein vollständig ausgelassenes neues Modellset durch die frühere Freigabe rutschen.

## Reproduktion (CPU, keine Spielausführung)

```powershell
$proof=Join-Path ([IO.Path]::GetTempPath()) ('E236-package-'+[guid]::NewGuid().ToString('N'))
pwsh -NoProfile -File tools/studio/build/Test-PackageRules.ps1 -ProofDirectory $proof
Get-Content (Join-Path $proof rules-summary.json)
```

Der Test kopiert die echten E226-Exporte und die Belege bytegleich, packt ein synthetisches ZIP und prüft eine frische Extraktion. Das EXE-Element der Fixture ist Text, kein spielbares Programm. Fünf isolierte Git-Negativfälle: schmutzige Exportdatei, unvollständige Slot-Aktivierung, fehlender getrackter LOD, fehlende Familienprovenienz, unregistriertes vollständiges Tripel. Sieben Offline-Negativfälle mit **passend neu berechnetem** Inventar: einzelne Stufe entfernt, ganzes Tripel entfernt, Provenienz entfernt, LOD-Bytes vertauscht, Provenienz ersetzt, zusätzliche Familienbeilage sowie neu eingeschleuste Roh-Art. Die bisherigen E191/E234-Regressionen in dieser Suite bleiben aktiv.

Das ist weder ein Windows-Release noch ein nativer Bevy-, GPU-, Animations-, Kontakt- oder Koop-Nachweis. Diese Prüfungen gehören in die entsprechenden Spiel- und Release-Nachweise.

## Geprüfter Kandidat

Quelle `7f99403`: 18 produktive Namen / 54 GLBs / 18.181.308 Byte. Alle vier Slot-Dateien und der exakte komplette Git-Baum wurden bei der Paketplanung abgeglichen; alle 54 GLB-Dateien wurden zusätzlich direkt aus Git gelesen, lokal byteweise verglichen und unabhängig in Python gehasht.

* SHA-256 des Pfad-/Inhaltsinventars: `e1e9b05f69443ccadfca44194f7fe0a3ee8dbc26f722ef2ce5cb668a843dbce6`
* SHA-256 der Familien-README mit Git-LF: `fb2e9fffd269b9a4c809054e05bbe6670e481eccb173287df71d89a4de81d83f`
* Enthalten: bunsenbrenner, buschflugzeug, doppel_unkrautbrenner, feuerstock, feuerzeug, flammenwerfer, gelaendewagen, grosser_flammenwerfer, hovercraft, lava_gun, lavawerfer, plasmagewehr, plasmapistole, plasmawerfer, raumschiff, sturmfeuerzeug, unimog, unkrautbrenner.

### Tatsächliche Prüfergebnisse, 27.12.2026

* `Test-PackageRules.ps1`, Modellkandidat `7f99403`, bytegleicher finaler Verifier: **Exit 0**. 1.357 geplante Dateien; 54 aktive GLBs; 467 Studio-Ressourcen. 545 Fixture-Dateien, 546 ZIP-Einträge inklusive Manifest, frische Extraktion erfolgreich. Alle fünf E236-Quell- und sieben E236-Paket-Negativfälle sowie die 22 bestehenden E191-Auslassungen abgelehnt. SHA-256 der erzeugten `rules-summary.json`: `9dba320e19cd27e5a070f2280253ba4ac7e948674c49cfcf263908838ca6c56a`.
* Bestehende unabhängige Gegenprüfung auf dem zusammengeführten `4409477`: `Test-E234RuntimeContract.ps1 -ProofDirectory <neuer Temp-Ordner> -FixtureArchive <proof>/fixture.zip`, **Exit 0**. Alle 468 E191-Quell-/Vertragsdateien mit Archivbytes verglichen, 11 nicht freigegebene Kandidaten ausgeschlossen; gesetzte Smoke-Markierung und isolierter Startbefehl nachgewiesen. SHA-256 der erzeugten `runtime-contract-summary.json`: `fbe0be090397b7662ace28cf29923202402d225f66f84b9e351eb2ff7df3a0c8`.
