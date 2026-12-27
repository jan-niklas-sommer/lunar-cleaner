# E191 / E234 – Produktionspaket- und Lizenzvorbereitung (CPU-/Dateiaudit)

**Teilnachweis, kein neues Release oder Spielstart.** Geprüfter Main `932d401`; beobachteter Checkout `f574e53bc5ac9b9b9ae137d94799586a200c0cd1` mit identischen und sauberen Asset-/Tool-Eingaben gegenüber `932d401`. Keine Änderungen an Doti-Dateien (`tools/studio/`, `src/studio/`, `assets/studio/`), kein Cargo, keine GPU, keine Benutzerinstallation, kein Upload, kein alter Paketpfad/`LATEST.json` verändert. [Maschinenlesbarer Audit](E191-E234-package-fileproof-932d401/audit.json), [Paketregel-Test](E191-E234-package-fileproof-932d401/rules-summary.json), [Notice-Negativtest](E191-E234-package-fileproof-932d401/notice-closure.json).

## Tatsächlich geprüft

| Prüfung | Ergebnis |
|---|---|
| `Get-AssetPlan` aus Doti `tools/studio/build/Package-Library.ps1`, exakter Git-Stand | 1.372 getrackte Assetkandidaten, 834 erlaubte Basispfade (833 `assets/` + ein Original `tools/firing_order/upstream/LICENSE`), 183 lokale GLB-Ressourcenbeziehungen |
| `tools/e191_runtime_assets.json` inkl. aktivem E180-Ambience-/E235-Sky-Anschluss | 17 konkrete Studio-Pfade zur Laufzeit, **0** Überschneidungen mit der kanonischen bisherigen Paketliste; erforderliche Vereinigung gesamt 851 Pfade, noch nicht im Packager eingebaut |
| Realer Dateiabgleich eingefrorenes `dfd7769` ↔ aktuelle identische Assetquelle | alle 850 geplanten tatsächlichen `assets/`-Dateien (76.136.678 Bytes) mit SHA-256 verglichen, **0** fehlende/abweichende Dateien; kein bloßer Namenstest. Außerhalb liegendes Firing-Order-Original separat Bestandteil der Basisliste |
| `tools/verify_e191_package.py --self-test` | PASS, 17 reale nichtleere Quelldateien byte-/hashgeprüft; fehlende, zusätzliche, doppelte Einträge und manipulierten SHA abgewiesen |
| E234 `Test-PackageRules.ps1` in neuer isolierter Fixture | PASS: 18 Nutzdateien + Manifest (19 ZIP-Einträge), echte frische Entpackung und Byteprüfung, 9 echte Originalbeilagen; fünf ungültige Pfade, längengleiche Änderung, unverzeichnete Datei, sogar fehlende Lizenzbeilage mit neu berechnetem Manifest abgewiesen |
| `Test-E234NoticeClosure.ps1` | PASS: positive Fixture + neun gezielte Negativfälle (Fonttext/-Zuordnung, fehlende Originale/Standardtexte/Notice-Auszug, falscher Cargo-Index/Einzelnachweis/Anzahl, Firing Order) |
| E234 Marker-Layout für Paket-Smoke, ohne EXE-Start | PASS: neuer leerer Root, zentrale UTF-8-Markierung plus spezialisiertes `E155-ISOLATED-REVIEW` im enthaltenen `userdata`, drei Child-Profilwerte auf denselben enthaltenen Ordner; erneut markierter nichtfrischer Root abgewiesen |
| Tatsächliche eingefrorene EXE, kein Start | `dfd7769d84a6f007cf2f1539ac806028f4074ecc`, 292.732.251 Bytes, SHA `40364A9548ABBE289C00E26900877EBCE39162ECF967864977CDC908AB0214F0`; PE-Importprüfung 37 Imports, 0 außerhalb der erlaubten vorliegenden Windows-Systemimporte. Das ist eine vorherige geprüfte Core-Testbinärdatei, **keine** neue Release-EXE |

Die Paketregel-Fixture enthält bewusst synthetische Nutzdaten/EXE und genau einen Test-Komponenten-Lizenzbaum, nicht alle echten Abhängigkeiten eines aktuellen Builds. Die vollständige aktuelle Cargo-Notice-Menge bleibt unbewiesen. `Cargo.lock` SHA `b70e12d3b7417ca7a9c351aa70633625b0543367935783e1ad1f2b80be16d80c` entspricht E190, auch Cargo.toml unverändert; dies belegt nicht allein, dass alle 415 historischen Notices aktuell vorliegen. Das bekannte historische E190-Paket/`LICENSES/` war auf diesem angeschlossenen Rechner **nicht verfügbar**. Nicht aus dem Lockfile Lizenztexte oder rechtliche Freigaben erfinden; vorhandene Originale über die tatsächliche, gelockte Target-Metadata verwenden.

Zwischen `dfd7769` und `932d401` änderten sich produktiv `src/planet/coast/render.rs` und `src/planet/nature_view.rs` sowie Tests. Die Assetgleichheit erlaubt einen echten Datei-/Planungscheck, nicht das Umetikettieren der alten EXE als neuer Main oder `profile=release`. Der vorhandene `Build-Playtest.ps1` hat bewusst **keinen** Prebuilt-/Skip-Cargo-Weg; er ruft stets `cargo metadata --locked --filter-platform x86_64-pc-windows-msvc` und `cargo build --locked --release --bin eisplanet --target x86_64-pc-windows-msvc` auf. Die zusätzliche `Assert-Archive`-Routine kann auch eine ausdrücklich nicht als Release bezeichnete private Datei-Fixture mit realem EXE-Payload bytegenau prüfen; das ersetzt keinen Release-Verifier bzw. vollständigen Cargo-Notice-Baum. Kein solches zusätzliches großes ZIP erstellt; die oben ausgeführten realen Asset-/PE-Hashes und kleine ZIP-/Lizenz-Fixture prüfen die relevanten Dateigrenzen ohne erneuten Build oder Last auf dem Spiel.

## Konkrete Doti-Übergabe: vier Paketblocker

1. **`tools/studio/build/Package-Library.ps1::Get-AssetPlan` / `Build-Playtest.ps1` / `Test-PackageRules.ps1`:** Der aktuelle Regex schließt ausdrücklich **alle** `assets/studio/` aus; die 17 benötigten Laufzeitpfade fehlen daher vollständig in der kanonischen Packliste. `tools/e191_runtime_assets.json` als **exakte**, mit Commit geprüfte Erweiterung konsumieren (Schema `eisplanet.e191-runtime-assets/v1`, base + ambience weil `StudioAmbiencePlugin` im echten Main registriert). Bei E235 ausschließlich `assets/studio/skybox-probe/painted.wesl` + `cloud-relief.png` zusätzlich zu E169; keine `.py`-Baker, Musterbilder, Demos, GLB-Source oder kompletten Studio-Ordner. Aktuelle Paketmenge 834+17=851 ist Baseline, nicht für spätere Artstyle-Änderungen festschreiben. Negative Tests müssen jeden fehlenden/zusätzlichen/doppelten Studio-Pfad abweisen; bestehende allgemeine Source-Exclusion bleibt erhalten und lässt nur diese expliziten Namen zu. Prüfe neue Originalquellen/Notices für *tatsächlich* neue Assetfamilien, inkl. vorhandene Studio-Herkunft/README/Credits (Sky-Quellenverweis siehe `docs/studio/skybox-probe/README.md` und `docs/studio/e235/README.md`); keine erfundenen Lizenztexte. Plan-/Tool-Dateien als gelockte Build-Eingaben behandeln.
2. **`Verify-Playtest.ps1`:** Vollständige Inventar-/ZIP-/Original-Lizenzprüfung beibehalten, ergänzt um unabhängige Pflichtprüfung der exakten E191/E235-Runtime-Liste und zugehörigen Originalbeilagen. Ein konsistent neu erzeugtes Manifest mit ausgelassenem Studio-Shader muss wie die bereits geprüften Font-Lizenz-Negativfälle scheitern, ebenso eine nicht freigegebene Vorschau/Source. `python -B tools/verify_e191_package.py --verify <entpacktes-Paket> --ambience` als vorhandenen zusätzlichen Core-Checker in endgültigem Staging und frischer Entpackung verwenden. Er verlangt derzeit ausdrücklich Schema `eisplanet.local-playtest/v1`, `profile=release`; nicht auf alte Dev-Binärdatei mit vorgetäuschtem Release-Manifest anwenden. Falls Verifier offline im Paket allein funktionieren soll: verbindliche erwartete Liste in dessen Paketvertrag einbeziehen und separat gegen Source-Plan verifizieren, nicht nur den Dateihash eines selbst gekürzten Inventars.
3. **`Smoke-Playtest.ps1`:** Das aktuelle Skript markiert nur `E155-ISOLATED-REVIEW` und wird deshalb von produktivem E234-Bootstrap bei gesetztem Review-Fall vor dem Rendern abgewiesen. Unmittelbar nach Erzeugen von `$proof` (noch leer) `. (Join-Path $PSScriptRoot '..\..\test_world.ps1')` und `New-EisplanetTestWorld -Root $proof -Kind review` ausführen; bestehende E155-Markierung im enthaltenen `$profile` beibehalten. In `ProcessStartInfo.Environment` außer `LOCALAPPDATA`, `APPDATA`, `XDG_DATA_HOME` auch `EISPLANET_TEST_WORLD=$proof` setzen, fremde geerbte `EISPLANET_*`/`LUNEX_*` vor eigenen gezielten Werten entfernen. Package Extraction/Spiel-CWD/Proof/Profile getrennt innerhalb Root, nie normaler Save, keine globale Umgebungs-/FP-/DPI-/Audioänderung und keine fremden Prozess-Handles nutzen. Doti-Smoke dividiert derzeit Review-Fenstergröße per `DpiScale`; E234-E190 beobachtete 1280×322 statt 1280×720. Vor Native-Abnahme korrekte tatsächliche physische PNG-/UI-Bedingungen beachten, nicht falsches Bildformat als PASS werten. Der bestehende IHDR-Check bleibt verbindlich; aktuelle E191-Core-Reviews prüfen zusätzlich wirkliche RGB-Readback-Coverage/Retry, nicht Dateiexistenz allein.
4. **Build-/Release-Identität:** Neuer Release-Build aus vollständig sauberem explizitem Main-Checkout, denn `build.rs` bewertet `EISPLANET_SOURCE_CLEAN` über sämtliche Git-/Untracked-Änderungen, `Assert-Source` prüft bisher nur gewählte Build-Eingaben. SemVer+vollständiger Build-Commit im realen Menü müssen dem frozen Manifest entsprechen; keine vorhandene `dfd7769` Debug-/Review-EXE als 932d401 oder als Release ausgeben. Lock-/Metadata-Werte und aktuelle echte Originalbeilagen verwenden. Unveränderliche neue Paket-/ZIP-Namen und erst abschließend atomare LATEST-Aktualisierung ausschließlich im neuen beauftragten Ausgabeordner. Reproduzierbar bedeutet gleicher deklarierter Assetplan und Payload-SHA-Bestand; dynamische ZIP-Zeitstempel/Buildzeit/Nonce machen unabhängig erzeugte ZIPs nicht notwendigerweise bitidentisch.

## Reproduzierbare Befehle (nach Teamabstimmung)

**Jetzt schon ohne Cargo/GPU, nur neu angelegte Testnachweise in einem eigenen Ordner:**

```powershell
$repo = '<sauberer Checkout der gewünschten Revision>'
. (Join-Path $repo 'tools/studio/build/Package-Library.ps1')
$commit = Get-Git $repo @('rev-parse','HEAD')
$plan = Get-AssetPlan $repo $commit
python -B (Join-Path $repo 'tools/verify_e191_package.py') --plan --ambience
python -B (Join-Path $repo 'tools/verify_e191_package.py') --self-test
$proof = Join-Path $env:TEMP ('e191-e234-package-filecheck-' + [guid]::NewGuid().ToString('N'))
& (Join-Path $repo 'tools/studio/build/Test-PackageRules.ps1') -ProofDirectory $proof
& (Join-Path $repo 'tools/studio/build/Test-E234NoticeClosure.ps1') -FixtureArchive (Join-Path $proof 'fixture.zip')
```

**Erst nach Doti-Korrekturen und im zugeteilten Build-Slot:**

```powershell
# Neuer lokaler Ausgabeordner; vorhandenen eigenen Release-Target-Cache
# außerhalb des Checkouts verwenden, keinen Debug-Build umetikettieren.
$out = '<neuer isolierter Release-Ausgabeordner>'
$target = '<bestehender eigener Windows-x64 Release-Cache außerhalb Repo>'
& (Join-Path $repo 'tools/studio/build/Build-Playtest.ps1') -OutputDirectory $out -TargetDirectory $target -Offline -Jobs 3
$latest = Get-Content -LiteralPath (Join-Path $out 'LATEST.json') -Raw | ConvertFrom-Json
$published = Join-Path $out $latest.directory
$zip = Join-Path $out $latest.archive
Assert-Archive $zip (Join-Path $published 'manifest.json')
$extract = Join-Path $env:TEMP ('e191-fresh-release-' + [guid]::NewGuid().ToString('N'))
[IO.Compression.ZipFile]::ExtractToDirectory($zip,$extract)
& (Join-Path $extract 'Verify-Playtest.ps1') -Directory $extract
python -B (Join-Path $repo 'tools/verify_e191_package.py') --verify $extract --ambience
# Native Test erst im späteren wesentlichen GPU-Slot; nur neuer ProofRoot.
# Bei echter Veröffentlichung/Installation ist separate Nutzerentscheidung nötig.
```

**Offen:** Doti muss die vier Produktionslücken beheben; anschließend aktueller echter Release-Build, komplette dependency-notice/Asset-/Manifestprüfung in neuer frischer Entpackung; normaler Start und wesentliche sichtbare/gekennzeichnete Testwelt-Probe aus genau diesem ZIP. Native E191-/E104-/E109-/E110-Belege der bisherigen eingefrorenen Builds werden nicht in neue Release-Belege umdeklariert. Die erfolgreiche reine Dateiprüfung spart zusätzliche GPU-Runs, schließt E191/E234 aber nicht vollständig.


### Finaler exakter Cozy-Vertrag auf Kandidaten-Featurebranches, zentrale CPU-Nachpruefung

Core 8ed80d79724c6ad95348757115eadceff8c03157, Doti f509de38993aae3c1320594f5f5ce88194c6347f, gemeinsamer lokaler d8ad913 und spaeterer aafa60f. Vertrag LF-SHA b4681618f3a5c3c4b2ecc63bc01c33974fd8052daaa726a59c93874b7a33c659; exakt 467 Studio-Pfade (17 bestehende, 450 neue tatsaechlich verwendete Cozy PNGs) plus eigener Vertragsdatei; 1.302 Planpfade. Root fuehrte die tatsaechlichen Test-PackageRules.ps1 und Test-E234RuntimeContract.ps1 mit frischer synthetischer Test-ZIP erfolgreich aus: 490 Payload-Dateien, 491 ZIP inklusive Manifest, vollstaendig SHA256-geprueft. Exact E191/E235 runtime closure, original contract/notices, unsafe paths, byte mutation, missing/extra/duplicate Studio files, ZIP PASS; independent actual Git/source/plan/archive bytes, missing E235, excluded proposals, verifier and marked smoke recipe PASS. Python Core self-test 467 echte nonempty Dateien PASS. Doti's eigenstaendige 59/59 Negative und 2/2 LF/CRLF, 9 Notice-Faelle vorher ebenfalls positiv. Dieses Ergebnis ist **kein** produziertes/spielfertiges Release, no native packaged smoke; E234 final release build/save/normal proof weiterhin offen.

### Unabhängige tatsächliche Paket-Gegenprüfung vollständiger E236-Stand
33425b0 mit 18 Modellen /54 exakten GLBs und 467 Studio-Runtimepfaden:
beide vorhandenen PowerShell CPU-Prüfungen Exit0, 545 Payload/
546 ZIP-Einträge, echte frische Extraktion und 468 Quell-/Archivbytes,
5+7 E236 und 22 vorherige Negativfälle. [Originalsummaries](../review/e234/33425b0/README.md).
Kein echtes Release, keine Native-Smokebehauptung. Paket-/Modellpfade
Doti unverändert übernommen.
