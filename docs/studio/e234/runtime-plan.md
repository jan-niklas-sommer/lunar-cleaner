# E234/E191: Exakter Produktions-Laufzeitvertrag im Windows-Paket

**Teilnachweis (CPU), Quellstand 33e173c.** Die bestehende Asset- und Lizenzliste bleibt unverändert. Neu wird ausschließlich der durch das Kernteam definierte, tatsächlich registrierte E191-/E235-Laufzeitzusatz übernommen. Das ist keine neue Spielabnahme, kein Release-Build und kein Ersatz für den frischen nativen Start nach E191/E234.

## Vertrag und Ablauf

- Einzige Pfadliste für Studio-Laufzeitassets ist [`tools/e191_runtime_assets.json`](../../../tools/e191_runtime_assets.json), Schema `eisplanet.e191-runtime-assets/v1`. Beide Listen (`base` und `ambience`) sind aktiv. 11 Basisdateien einschließlich der beiden E235-Dateien `painted.wesl`/`cloud-relief.png`, 6 E180-Dateien einschließlich ihrer Credits und des Originalmanifests. **Keine** generischen `assets/studio/`-Ausnahmen, Cozy-Alternativen, Vorschauen, Rohquellen oder Baker-Skripte.
- Der Packager übernimmt die genaue Quelldatei als Inventareintrag `tools/e191_runtime_assets.json`, die einzige neue Ausnahme außerhalb `assets/` neben der bestehenden Firing-Order-Originalbeilage. Der Vertrag wird gegen seinen geprüften UTF-8-SHA-256 (nur CRLF wird zu LF normalisiert: `392b32f08d307c3ffc5f801ffba0624e51f04781087eedb99cd6745be3413395`) geprüft. Der eigenständig im Paket ausführbare Verifier besitzt seinen unabhängigen Pin. Eine bewusste Änderung des Produktionsvertrags muss deshalb synchron im Kernteam-Vertrag, in Plan, Verifier und Regressionen geprüft werden; sie ist keine automatische Erweiterung.
- `Get-AssetPlan`: Geschriebene Namen müssen als reguläre Git-Blobs mit **exakter Schreibweise** am angegebenen Commit existieren. Nicht getrackte, fehlende, leere, veränderte oder Reparse-Dateien werden abgewiesen. `git hash-object --path` berücksichtigt Git-Zeilenendefilter; SHA-256 der unveränderten Checkout-Bytes dient zusätzlich als Kopiersnapshot. `Files`, `Refs`, `Tracked` bleiben kompatibel; `RuntimeStudioFiles`, `RuntimeContractPath`, `RuntimeHashes` liefern den strukturierten Zusatz.
- `Build-Playtest`: vollständig sauberer Checkout, passend zur Provenienzmarke in `build.rs`. Assets, Vertrags- und Verifizierungsdateien zählen als Build-Eingaben. Jede Runtime-Kopie stimmt mit dem Planungssnapshot überein. Nach kompletter Payload-Inventarisierung prüft der vorhandene Paket-Verifier das Staging; zusätzlich der gelockte Core-Checker `python -B tools/verify_e191_package.py --verify <Staging> --ambience`. Danach wie vorher vollständiger ZIP-Byte-/SHA-Abgleich. Keine Änderung an Build-Profil, Cargo-Abhängigkeiten, Ausgabepublikation, alten Paketen oder `LATEST.json` außerhalb des neuen beauftragten Builds.
- E169/E176/E179-Original-READMEs und E180-Credits bleiben Bytekopien des aktuellen Projektbestands, einschließlich referenzierter bestehender `audio/world/CREDITS.md`, `audio/ice_layers/README.md`, `audio/engines/CREDITS.md` und der MIT-Originalbeilage. Keine zusätzlich erfundenen Lizenztexte und keine neue rechtliche Freigabe. E235-Entwicklungsdokumentation/Shader-Baker bleiben im Repo und werden nicht als Runtime-Assets verbreitet.

## Tatsächlicher Nachweis

| Prüfung | Beobachtung |
| --- | --- |
| Echter Plan auf HEAD, inklusive inzwischen vorhandener Cozy-Alternativen | 2.110 getrackte Assetkandidaten; **852** Pfade (834 unveränderte Basis + 17 Studio-Laufzeitpfade + 1 exakte Vertragdatei), 183 GLB-Ressourcenbeziehungen unverändert; 0 weitere Studio-Dateien; 7.778.292 Bytes Studio-Payload plus 817 Bytes Checkout-Vertrag |
| `Test-PackageRules.ps1` mit aktuellem E234-Verifier | PASS: 40 inventarisierte Dateien + Manifest im ZIP, frische Extraktion und wiederhergestellte Fixture vollständig geprüft; 13 echte Font-/Audio-/Lizenzbeilagen sowie 17 Studio-Dateien + Vertrag byteidentisch kopiert; Original-Launcher enthalten; EXE und andere ausgewählte Basisinhalte synthetisch |
| E191-Negativfälle | Jede der 17 Runtime-Dateien und der Vertrag separat **samt Manifestzeile** entfernt: alle 18 abgewiesen; zusätzlich nicht zugelassener Cozy-Pfad mit korrektem Hash, doppelter Runtime-Eintrag, verkürzter Runtime-Vertrag mit entsprechend neu inventarisierter Payload abgewiesen |
| Bestehende Negativfälle | 5 unsichere Pfade; gleichlange Byteänderung; zusätzliche uninventarisierte Datei; fehlende Fira-Beilage trotz neu geschriebenem Manifest; PASS |
| `Test-E234NoticeClosure.ps1` gegen neue Fixture | PASS: alle 9 bisherigen Negativfälle. Bereits in der neuen Fixture enthaltene Engine-Credits werden nicht mehr nochmals blind kopiert, sondern gegen die Originalbytes geprüft. |
| `python -B tools/verify_e191_package.py --self-test` | PASS: 17 reale nichtleere Quelldateien; fehlende, zusätzliche, doppelte Einträge und manipulierten Hash abgewiesen. |
| PS-Parser / Diff | Keine Parsefehler in den vier bearbeiteten `.ps1`-Dateien, `git diff --check` sauber. |

Reproduktion im integrierten Checkout (PowerShell 7; Python mit bestehendem Core-Verifier):

```powershell
$proof = Join-Path $env:TEMP ('e234-runtime-plan-' + [guid]::NewGuid().ToString('N'))
pwsh -NoProfile -File tools/studio/build/Test-PackageRules.ps1 -ProofDirectory $proof
pwsh -NoProfile -File tools/studio/build/Test-E234NoticeClosure.ps1 -FixtureArchive (Join-Path $proof 'fixture.zip')
python -B tools/verify_e191_package.py --self-test
Get-Content (Join-Path $proof 'rules-summary.json')
```

Die beiden Testskripte bieten für getrennte Feature-Worktrees optional `-VerifierPath` (nur expliziter CPU-Test, nicht Release-Build). Das positiv geprüfte ZIP heißt `fixture.zip`, enthält absichtlich **keine startfähige EXE** und trägt die Marker `commit=synthetic-verifier-test`, `version=0.0.0-test`. Es darf nicht als Spielrelease oder neuer nativer Nachweis ausgegeben werden.

Die ursprüngliche E234-Teilabnahme auf dem historischen E190-Paket bleibt ein historischer Lizenznachweis. Ein Versuch, denselben alten Payload mit dem aktuellen strikten Verifier erneut als heutiges Release zu prüfen, muss an fehlenden E191/E235-Runtimebestandteilen scheitern. Nicht nachträglich als aktuellen Build deklarieren; historische Archive oder frühere Belege nicht verändern. `Test-E234ReleaseRepack.ps1` bleibt historisch; für neue Releases ist der normale gelockte Build samt kompletter aktueller Cargo-Lizenz-/Assetprüfung und frischer Entpackung maßgeblich.

**Offen:** tatsächlicher neuer Release-Build aus sauberem aktuellem Main, vollständige aktuelle Cargo-Notices, normale native Spielprobe und isolierter Review-/Demo-Nachweis gemäß E234. Kein Cargo-Build, keine GPU, keine Spielausführung und kein Upload in dieser CPU-Teilabnahme.
