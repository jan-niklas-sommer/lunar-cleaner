# E234 / E191: unabhaengige Cozy-Runtime-Pruefung (isolierte Vorbereitung)

**Keine Aktivierung auf Main, kein Release, kein Spielstart, keine neue Sicht-/Save-/Koop-Abnahme.** Gepruefter Ausgangsstand: 5c680cbc19e367d23d3598c53e94116073c0b2eb. Auftrag gemaess Board-Nachrichten kernteam-e32c7224b82b und kernteam-7e420ba9e264. Core hat anschliessend den bytegleichen finalen Vertragskandidaten auf feature/e191-cozy-runtime-contract, 8ed80d79724c6ad95348757115eadceff8c03157, bereitgestellt. Dieses Dokument und der Regressionstest geben **keine** eigenstaendige Aktivierung frei.

## Unabhaengige Quell- und Planpruefung

Die alte JSON-Datei normalisiert LF: SHA-256 `392b32f08d307c3ffc5f801ffba0624e51f04781087eedb99cd6745be3413395`. Die 450 **exakt getrackten** Original-PNG-Pfade wurden aus den beiden Rasterfamilien, den 14 expliziten Menue- und den 8 expliziten HUD-Namen separat ermittelt, ordinal sortiert hinten an base angehaengt. Bestehende Basis- und Ambience-Reihenfolge blieb unveraendert. UTF-8 ohne BOM, JSON-Indentierung 2, abschliessendes LF. Ergebnis: 31.486 JSON-Bytes, SHA-256 **`b4681618f3a5c3c4b2ecc63bc01c33974fd8052daaa726a59c93874b7a33c659`**, identisch mit Core.

| Neue Familie | Dateien | Originalbytes |
|---|---:|---:|
| Status: 22 IDs, 4 Darstellungsvarianten, 4 physische Tiers | 352 | 614.668 |
| Equipment: 19 IDs, 4 physische Tiers | 76 | 144.043 |
| Feldbuch: 14 explizite Namen | 14 | 120.998 |
| Feldtasche: 8 explizite Namen | 8 | 67.427 |
| **Summe** | **450** | **947.136** |

Alle 450 Dateien sind echte PNGs; alle 428 Status-/Equipment-Raster haben tatsaechlich die zu ihrem Namen passenden 16/24/48/96-Pixel-Quadrate im IHDR. Der neue Test enumeriert die **expliziten IDs/Tiers** und die exakten Menue-/HUD-Namen unabhaengig, vergleicht den ordinalen 450-Pfad-Suffix bytegenau mit dem Source-Vertrag und prüft damit auch falsches Sorting.

Tatsaechlicher Planvergleich auf 5c680cb gegen vollstaendige synthetische Quellkopie:
- 852 -> 1302 geplante Dateien, **+450 und 0 entfernt**;
- SHA-256 aller 450 Originale gegen die tatsaechliche Git-Assetkopie: 0 Abweichungen;
- GLB-Ressourcenbeziehungen unveraendert 183 -> 183. Keine Uebernahme von Claude-Modellen, Texturen oder Studio-Trimreferenzen als Teil dieses Deltas.
- Unverwendet bleiben 288 getrackte Cozy-Dateien, darunter alle 20 Heater-Raster, 244 SVG-Dateien, die 18 Dateien unter Cozy-Trims, Python-Editierquellen und ungenutzte Menue-PNGs. Die bestehende kanonische Produktion und ihre Originalbeilagen bleiben erhalten. Keine breite `assets/studio/**`-Ausnahme.
- Die neue Laufzeitliste hat 461 Basis- und 6 Ambience-Eintraege. Der Vertragsnachweis selbst ist weiterhin genau ein zusaetzlicher, inventarisierter Metadatenpfad.

## Bereits wirklich ausgefuehrte CPU-Teilnachweise

1. **Bestehender Main-Vertrag:** erweiterter [Test-E234RuntimeContract](../../../tools/studio/build/Test-E234RuntimeContract.ps1) gegen unveraenderten 17er-Vertrag auf 5c680cb und bestehende synthetische Fixture (40 Payload-Dateien, kein Start): PASS. 852 Planpfade, alle 738 getrackten Cozy-Dateien ausgeschlossen; 18 Originaldateien inkl. Vertrags-JSON gegen Source/Paket-SHA; beide fehlenden Git-/Arbeitsbaum-E235-Faelle zurueckgewiesen; Verifier und markierte Smoke-Rezeptur bestanden. Laufbeleg `runtime-contract-summary.json` im lokalen Temp-Belegordner `E234-CozyQA-Baseline-98fa631c7e9b42f6b6ad7d619d5b2b43`.
2. **Provisorischer Kandidat:** Quellkopie nur in neuem lokalen Temp-Verzeichnis, aus `git archive 5c680cb -- assets tools/e191_runtime_assets.json tools/firing_order/upstream/LICENSE`. Alle 2.112 getrackten Eingaben; alter synthetischer Commit f3983eb, zweiter synthetischer Commit e520111 mit ausschliesslich geaendertem Vertrag. Beide verschieden vom echten Produkt-Stand; Repository ohne Remote, kein Checkout/Worktree des anderen Teams beruehrt. Der Planagent nutzte diese Kopie fuer den tatsaechlichen 1302-Datei-Plan, die echte kleine ZIP-Fixture mit realen Original-Assets und fiktiver EXE. Der getrennte Offline-Verifier verwendet nur den provisorischen Pin, nicht gleichzeitig zwei akzeptierte Release-Vertraege.
3. **Unveraenderter Core-Python-Checker:** per Import nur seine PLAN/ROOT-Variablen im Speicher auf die synthetische Kopie gelenkt (keine Core-Dateiaenderung). `self_test()` PASS ueber alle 467 nichtleeren Laufzeitdateien mit realer Byte-/SHA-Pruefung; fehlende, zusaetzliche, doppelte und manipulierter Digest abgelehnt. `verify()` auf der frischen synthetischen Entpackung der Plan-Fixture PASS, 467 exakte Studio-Dateien; Version 0.0.0-test, commit=synthetic-verifier-test. Kein veroeffentlichbares Release.

## Kombinierte Abschlusspruefung des Kandidaten (Integrator)

Der neue Test beherrscht zwei bekannte **Testrevisionen** (17 und 467); er kann den eigentlichen, stets einzelnen aktiven Produktions-Pin weder uebergehen noch uebersteuern. Die Inputs sind getrennt. Er liest Originale statt der ZIP-Manifest-Hashangaben allein, vergleicht im Git-Batch 468 Source-Bytesnapshots einschliesslich Vertrags-JSON und waehlt nur fuer die temporaere Quellkopie `-SourceRepository`. Neu getrackte unzulassige Status-/Equipment-PNGs, Heater, alternative Postkarte, Vorschau, Editierquelle und Trimreferenz im kleinen synthetischen Git-Test dürfen nicht in den Plan gelangen. Die bisherigen E235-Minustests, E180-Quellnachweise, normale Launcher- und markierte Smoke-Setup-Pruefung bleiben bestehen.

Nach Zusammenfuehrung des echten Core-Vertrags auf dem abgestimmten **Feature-Branch** mit Plan/Verifier/Test-PackageRules aus derselben Kandidatenrevision:

~~~powershell
$rules=Join-Path $env:TEMP ('e234-cozy-rules-'+[guid]::NewGuid().ToString('N'))
& ./tools/studio/build/Test-PackageRules.ps1 -ProofDirectory $rules
$qa=Join-Path $env:TEMP ('e234-cozy-contract-'+[guid]::NewGuid().ToString('N'))
& ./tools/studio/build/Test-E234RuntimeContract.ps1 -ProofDirectory $qa -FixtureArchive (Join-Path $rules 'fixture.zip')
~~~

Bei vorbereitetem Testaufbau vor echter Aktivierung zusaetzlich `-SourceRepository <temporäre lokale Git-Quellkopie>` an **beide** Pruefscripts. Der Parameter akzeptiert ausschliesslich einen echten, in Temp liegenden lokalen Test-Git-Ordner; keine Main-/Core-Vertragsmutation. Kontrolliere `runtime-contract-summary.json`: 467 Runtime, 468 Originaldateien, 450 PNG, 947136 Bytes, 0 Plan-Ausnahme, 20 ausgeschlossene Heater-PNGs, `native_game_launched=false`, `cargo_run=false`, `real_save_isolation_demonstrated_by_this_test=false`. Ergebnisse des Integrators getrennt bestaetigen; keine kuenstliche Aussage ueber einen noch nicht ausgefuehrten kombinierten Test.

**Rest-Gates:** positive/negative Pruefungen des echten finalen Feature-Branch-Pins; produktive Core-Integration in die regulaeren UI-Owner, aktuelle echte Runtime-Release-EXE mit vollstaendigen Notices, normaler Start, 720p-/Koop-/Save-Nachweise nach E191/E234. Bereits gepruefte historische Native-/Studio-Bilder bleiben gueltige isolierte Artbelege, aber kein neuer produktiver Spielstart. Keine Aenderung an Core-Manifest, Gameplay, Modellen, Texturen oder Claude-Assets durch diese QA-Arbeit.

## Finale kombinierte CPU-Pruefung (15:42 CET)

Exakter veroeffentlichter Core-Vertrag 8ed80d79724c6ad95348757115eadceff8c03157 (LF-SHA256 b4681618f3a5c3c4b2ecc63bc01c33974fd8052daaa726a59c93874b7a33c659; base 461, ambience 6). Alle drei Doti-Teile gemeinsam auf separater Feature-Branch: Test-PackageRules PASS, 490 Payload-Dateien + Manifest (491 ZIP), frische Entpackung und Manipulationsregression; Test-E234RuntimeContract PASS (echte Git-/Plan-/ZIP-Bytes, fehlender E235-Quellpfad, auszuschliessende Vorschlaege, Verifier und markierte Smoke-Rezeptur); Core verify_e191_package.py --self-test PASS, exakt 467 reale Dateien; kein Cargo-, Release- oder GPU-Lauf. Die kombinierte Codeintegration/Native-Abnahme und Main-Merge bleiben Kernteam-Zustaendigkeit.
