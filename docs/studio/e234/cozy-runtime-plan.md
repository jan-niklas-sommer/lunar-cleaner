# E234: Cozy-Laufzeitpaket – vorläufiger Vertragskandidat

**Nicht aktiviert.** Isolierte Paketvorbereitung auf Basis `5c680cb`. Die laufenden Core-Agenten besitzen die produktiven Verbraucher und `tools/e191_runtime_assets.json`; die vorhandene freigegebene Liste mit 17 Studio-Dateien bleibt bis zur ausdrücklich abgestimmten finalen Übergabe auf Main gültig. Hier keine Core-Manifest-, Modell-, Material-, UI-Logik- oder Assetänderungen, kein Cargo-/GPU-Lauf und kein Release-Build.

## Bedingter Vertragsumfang

Nach den Core-Board-Nachrichten `kernteam-e32c7224b82b` und `kernteam-7e420ba9e264`:

| Gruppe | Zusätzliche PNG-Pfade |
| --- | ---: |
| Status: 22 Motive, 4 Varianten, 4 Größen | 352 |
| Equipment: 19 Motive, 4 Größen | 76 |
| Feldbuch-Menü | 14 |
| Feldtaschen-HUD | 8 |
| Summe | **450** |

Die vorgeschlagene JSON-Datei behält die bisherigen 11 `base`-Pfade in exakt gleicher Reihenfolge, hängt die lexikographisch sortierten 450 zusätzlichen Pfade an und belässt `ambience` (6) unverändert. UTF-8 ohne BOM, `json.dumps(data, ensure_ascii=False, indent=2) + "\n"`. Unabhängig im echten Git-Assetstand ermittelt: 428 Status-/Equipment-Raster, 14 benannte Menü-Raster, 8 benannte HUD-Raster; 947.136 Bytes zusätzlicher PNG-Payload, exakt normalisierter SHA-256 `b4681618f3a5c3c4b2ecc63bc01c33974fd8052daaa726a59c93874b7a33c659`. **461 base + 6 ambience = 467** Studio-Pfade. Die Auslieferungsliste bleibt ausschließlich der abgestimmte exakte Produktionsvertrag. Keine pauschale `assets/studio/cozy/`-Freigabe, keine Heater-Emotionen, SVG-Quellen, Studien, unbenutzte Postkarten, Trim-Sheets, Demos, Bildtafeln oder Generatoren.

Die vorhandenen Fira-Originaltexte, die bereits ausgelieferten E146/E149-Quellenhinweise und die vollständige bestehende Lizenz-/Audio-/Notizbeilage bleiben erhalten. Die [Cozy-Icon-Gestaltung](../cozy/icons/README.md), [Menü-Gestaltung](../cozy/menus/README.md) und [HUD-Gestaltung](../cozy/hud/README.md) dokumentieren eigene Illustrationen und die Wiederverwendung des bestehenden Projektmaterials; keine neuen Drittanbieter-Assets behauptet. Keine neue juristische Freigabe und keine zusätzlichen Studio-Dateien auf Verdacht.

## Änderung im Packager-Kandidaten

- Ein Pin, nicht zwei: die bedingte Kandidatenfassung akzeptiert nur den vorgeschlagenen neuen Hash und die Struktur 461/6. Der alte Produktionsvertrag wird bewusst abgelehnt. Kein optionaler Produktions-Bypass, kein Aufweichen der Offline-Verifikation, keine Manifestableitung aus dem Paketinhalt. Der Verifier muss denselben neuen Vertragsstand separat prüfen.
- Die frühere Übergabe aller Pfade an `git ls-tree` würde bei 468 Namen inklusive Vertrag das Windows-Argument-Limit erreichen. Die neue Fassung liest ausschließlich Git-Identitäten für den Studio-Baum und die einzelne Vertragdatei und filtert danach auf **exakte** Vertragsnamen. Kein anderer Baum-Eintrag erhält damit eine Auslieferungsfreigabe. Ein einziger `git hash-object --stdin-paths`-Lauf prüft jeden Pfad mit dessen Git-Filtern gegen seinen exakten Commit-Blob; die separat ermittelten SHA-256 der Checkout-Bytes bleiben Kopiersnapshot. Reparse-, Typ-, Leerdatei-, Case- und Commit-Grenzen bleiben bestehen.
- Build kopiert nur `plan.Files`, vergleicht Quell-/Zielhashes und den Runtime-Snapshot, verifiziert vollständig das Staging mit dem gepackten Verifier und dem bestehenden Core-Checker, prüft jede ZIP-Datei. Einmal berechneter Zielhash wird auch für den Runtime-Snapshot verwendet. Keine neuen Build-Overrides.
- `Test-PackageRules.ps1` kann ausschließlich für isolierte Tests mit `-SourceRepository` auf eine getrennte Git-Fixture und `-VerifierPath` auf die separate Verifier-Implementierung zeigen. Bei künftiger produktiver Integration ist keine solche Variable nötig. Der Test vergleicht die vollständige exakte Liste und alle Originalbytes, bewahrt die 18 bisherigen Einzel-Auslassungsfälle und prüft zusätzlich repräsentative Fehler aus jeder der vier neuen PNG-Familien. Er berechnet kein neues Release-Manifest aus unreviewten Assets.

## CPU-Kandidatennachweis (getrennt vom Produktionsvertrag)

QA stellte dazu einen temporären, sauberen Git-Quellbaum aus dem tatsächlichen `5c680cb`-Assetstand bereit: 2.110 getrackte Assetdateien, ursprüngliche Firing-Order-Beilage und Vertragsdatei; ausschließlich in diesem synthetischen Baum wurde die Kandidaten-JSON als zweiter lokaler Commit `e520111` abgelegt. Das reale Core-Manifest und Main blieben unberührt. Source und Kandidat waren voneinander getrennt; die aktuelle 17-Dateien-JSON wurde vom vorgeschlagenen neuen Plan wie vorgesehen abgewiesen.

| Prüfung | Beobachtung |
| --- | --- |
| `Get-AssetPlan` auf sauberem synthetischen Kandidaten-Git-Stand mit echten Assetbytes | **1.302** Pfade = 834 Basis + 467 Studio + 1 exakte Vertragdatei; **183** GLB-Ressourcenbeziehungen unverändert; jede der 468 Runtime-/Vertragsdateien Hash/Snapshot exakt kopiert |
| `Test-PackageRules.ps1` mit separatem Kandidaten-Verifier | PASS: echtes kleines Fixture-ZIP (8.928.991 Bytes), 490 inventarisierte Nutzdateien + Manifest; frische Entpackung und wiederhergestellte Fixture bestanden; 13 Original-Font-/Audio-/Lizenzbeilagen erhalten |
| Negative Tests | PASS: 22 Auslassungen trotz gekürztem Manifest (17 alte Pfade + Vertragsdatei + je ein Vertreter Status, Equipment, Menü, HUD); zusätzlicher nicht zugelassener Studio-Pfad, doppelter Runtime-Eintrag, gekürzter Vertrag mitsamt neuem Inventar; außerdem die bisherigen fünf Pfad-Traversals, gleichlange Byteänderung, zusätzliche uninventarisierte Datei und fehlender Fira-Mono-Lizenztext abgewiesen |
| `Test-E234NoticeClosure.ps1` mit Kandidaten-Verifier | PASS: alle 9 bisherigen Original-Lizenz-, Referenz- und Dependency-Notice-Negativfälle |
| Syntax / Diff | Keine Parsefehler in den drei bearbeiteten `.ps1`-Dateien, `git diff --check` sauber |

Reproduktion mit der final gemeinsam integrierten Vertragsdatei auf demselben Checkout (vor dem tatsächlichen Build):

```powershell
$proof = Join-Path $env:TEMP ('e234-cozy-runtime-' + [guid]::NewGuid().ToString('N'))
pwsh -NoProfile -File tools/studio/build/Test-PackageRules.ps1 -ProofDirectory $proof
pwsh -NoProfile -File tools/studio/build/Test-E234NoticeClosure.ps1 -FixtureArchive (Join-Path $proof 'fixture.zip')
python -B tools/verify_e191_package.py --self-test
Get-Content (Join-Path $proof 'rules-summary.json')
```

Die CPU-Fixture ist keine lauffähige Spielversion: synthetische EXE und synthetische ausgewählte Basisinhalte, reale abgenommene Asset- und Lizenzbytes, Marker `commit=synthetic-verifier-test`, `version=0.0.0-test`. Der tatsächliche Core-Release-Build und dessen native Integration bleiben zwingend gesondert nachzuweisen. Kein Upload.

## Aktivierung erst gemeinsam

1. Core bestätigt die tatsächlich eingebundenen Verbraucher und den finalen exakten Pfadvertrag mit Commit und SHA. Falls zusätzliche bzw. weniger reale Pfade nötig sind: Pin, Counts und Testfamilien auf den **bestätigten** Stand ändern, nicht den vorläufigen Kandidaten erfinden oder still erweitern.
2. Core-Manifest und Packager-/Verifier-/QA-Pins gemeinsam auf demselben geprüften Feature-Stand integrieren. Kein Main-Commit mit zwischenzeitlich defektem Pin oder nur einer der beiden Vertragsseiten. Den Source-Vertrag niemals aus einem ausgelieferten Inventar ableiten.
3. E234 bisherige Lizenzregression, exakt gebundene neue Liste, negativer Abgleich bei fehlenden/zusätzlichen/doppelten Dateien, unabhängiger SHA-/ZIP-/Originalbeilagen-Abgleich durchführen. Die eigentliche Abnahme eines neu gelockten Windows-Release einschließlich normalem Start und isoliertem Review-/Demo-Nachweis bleibt getrennt gebunden an E191/E234.

Der bisherige [17-Dateien-CPU-Nachweis](runtime-plan.md) bleibt unverändert gültig für seinen historischen Produktionsstand, nicht als Abnahme des neuen Cozy-Runtime-Kandidaten.
