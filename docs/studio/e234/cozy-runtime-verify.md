# E234: Cozy-Laufzeitvertrag im vorbereiteten Feature-Zweig

**Dateiprüfung des Kandidaten, keine Freigabe auf Main und kein Nachweis der Spielintegration.** Der am 27.12.2026 abgestimmte Core-Vertrag erweitert die bisherige exakte E191/E235-Liste. Ausgangsbasis für diese disjunkten Verifier-Änderungen: `5c680cbc19e367d23d3598c53e94116073c0b2eb`. Der anschließend verfügbare Core-Vertragszweig, Commit `8ed80d79724c6ad95348757115eadceff8c03157`, wurde mit `git show <Commit>:tools/e191_runtime_assets.json` unabhängig bytegenau überprüft: 31.486 Bytes, derselbe Vertragshash und mit dem in der isolierten Fixture benutzten Kandidaten-Quellvertrag **byteidentisch**. Die Kombination erfolgt erst durch den Hauptagenten im gemeinsam abgestimmten Feature-Zweig; kein vorgezogener Pin auf Main.

## Genaue Vertragsgrenze

| Laufzeitgruppe | Anzahl |
|---|---:|
| Unveränderte vorherige Basis | 11 |
| Status-Icons (22 Motive, 4 Varianten, 4 Rastergrößen) | 352 |
| Equipment-Illustrationen (19 Motive, 4 Rastergrößen) | 76 |
| Freigegebene Menü-PNGs | 14 |
| Freigegebene HUD-PNGs | 8 |
| Unveränderte Ambience inkl. Beilagen | 6 |
| **Summe verpflichtende Studio-Dateien** | **467** |

Die 450 zusätzlichen Original-PNGs wurden unabhängig anhand der bereits getrackten Dateien und der expliziten Namen nachgezählt (428 Icon-PNGs plus 14 Menü- und 8 HUD-PNGs) und ergeben 947.136 Bytes. Menü: `fieldbook`, `button-primary`, `button-rest`, `button-hot`, `button-down`, `button-disabled`, `focus-ring`, `error-ring`, `icon-solo`, `icon-duo`, `icon-settings`, `icon-back`, `postcard-radio`, `postcard-camp`. HUD: `pouch`, `radio`, `instrument`, `scan`, `notice`, `price`, `reticle`, `track`. Es gibt keine Freigabe für Heater-Raster, SVG-Master, Quelldateien, Vorschauen/Belegbilder oder Trim-Studien. Alle PNGs sind vorhandene Projektassets, keine neuen externen Quellen. Die bisherigen Original-Lizenz-/Credits-Familien und die überprüfbaren Quellenverweise bleiben unverändert.

Der normalisierte Git-LF-SHA256 des exakt festgelegten Quellvertrags ist `b4681618f3a5c3c4b2ecc63bc01c33974fd8052daaa726a59c93874b7a33c659`: bisherige 11 Basiseinträge in ihrer bestehenden Reihenfolge, die 450 exakt benannten neuen Einträge lexikographisch sortiert hinten angehängt, die bestehenden 6 Ambience-Einträge unverändert; UTF-8 ohne BOM, JSON-Indentation 2, abschließendes LF. Kein Ändern der produktiven Core-Vertragsdatei durch diesen Arbeitsauftrag.

Der [Offline-Verifier](../../../tools/studio/build/Verify-Playtest.ps1) enthält nur den einzelnen, unabhängig zu erwartenden Hash samt 461 Basis- und 6 Ambience-Einträgen. Der Vertrag im Paket kann weder selbst gekürzt/erweitert werden noch durch eine breite Studio-Pfadregel ersetzt werden. Die gesamte bekannte Pfadmenge wird bei jeder Prüfung vollständig validiert. Der vorherige 17er Pin bleibt bis zur sachlich abgestimmten Kombination auf Main erhalten. Es gibt im Kandidaten keine zweite alternativ akzeptierte Pin-Version und keine Option zur Deaktivierung dieser Prüfung.

SHA-256 ist hier eine überprüfbare Vollständigkeits-/Integritätsbedingung unter Verwendung eines vertrauenswürdigen Verifiers, keine digitale Paket- oder Binärsignatur. Die [bestehende Prüfgrenze](runtime-verify.md) gilt weiterhin. Ein Verifier mit manipuliertem eigenen Code kann nicht sich selbst unabhängig authentifizieren; gelockter Build und tatsächlicher Originalquellenvergleich sind getrennte Nachweise.

## Reproduktion (rein CPU)

Das gemeinsame Test-PackageRules erzeugt eine **synthetische** Ein-Komponenten-Fixture (keine ausführbare Spielbinärdatei). Der [unabhängige Regressionstest](../../../tools/studio/build/Test-E234RuntimeAssets.ps1) vergleicht **alle 467 echten Dateien** und den separaten Quellvertrag bytegenau mit den Quellen. Er behält die 17 früheren Auslassungsprüfungen, die unabhängigen Hash-/Alias-/Doppelzeilenprüfungen und alle Quellenverweisprüfungen, ergänzt 16 konkrete Auslassungen aus den neuen Größen-, Varianten-, Equipment-, Menü- und HUD-Gruppen, eine gemeinsam manipulierte Vertrags-/Icon-Auslassung, eine leere HUD-Datei und vier tatsächlich vorhandene, aber nicht erlaubte Cozy-Dateien. Die Mutation jeder Dateiliste wird durch ein neu berechnetes Payload-Inventar begleitet; fehlerhafte Aliasnamen und Duplikate müssen trotz korrekter Dateihashes scheitern. Alle 17 bisherigen und dieselbe obligatorische Set-Prüfung aller 467 Pfade werden weiterhin geprüft; 450 identische Auslassungsläufe sind bewusst nicht nötig.

Nach dem Zusammenführen des endgültigen Core-Vertrags mit den vorbereiteten Skripten aus genau diesem Feature-Zweig:

```powershell
$rules = Join-Path ([IO.Path]::GetTempPath()) ('E234-cozy-rules-' + [guid]::NewGuid().ToString('N'))
& ./tools/studio/build/Test-PackageRules.ps1 -ProofDirectory $rules
& ./tools/studio/build/Test-E234RuntimeAssets.ps1 -FixtureArchive (Join-Path $rules 'fixture.zip')
& ./tools/studio/build/Test-E234NoticeClosure.ps1 -FixtureArchive (Join-Path $rules 'fixture.zip')
```

Vor der Kombination ist der optionale `-SourceContract <separater Kandidaten-Quellvertrag>` ausschließlich für den **Regressionstest** vorgesehen. Diese explizite Quelle wird bytegenau gegen den Vertragsinhalt des Testarchivs verglichen, nicht an den Offline-Verifier weitergegeben und ändert dessen Pin oder Laufzeitregel nicht. Die 467 Original-Assets werden dabei weiterhin gegen den lokalen Git-Checkout geprüft. Keine produktive Core-Datei mit dem Test überschreiben.

## Tatsächliche Befunde des isolierten Kandidaten

Der unveränderte frühere E234-Original-Notice-Closure-Test bestand auf der unabhängig aus der alten Test-Fixture mit den 450 tatsächlichen neuen PNGs und dem Kandidatenvertrag erweiterten Testdatei: **9/9 Negativfälle** (fehlende/geänderte/falsch zugeordnete Original-Font-Texte, fehlende Cargo-Original-/Standard-/Auszugstexte, divergenter Cargo-Index, fehlerhafte Komponentenanzahl, fehlende Firing-Order-Originalbeilage). Testdatei 490 Payload-Dateien, 491 ZIP-Einträge, SHA256 `065419e1e31ad7c5a5ee9d6593640ff1a2b556421486fe79e7b039e96d636d97`. Belegdatei `%TEMP%/Eisplanet-E234-Closure-65d128e64887454b96770648cc77db2a/result.json`, SHA256 `e1cf97e5d30e2f0f783b0f8cb921a328e7c79a78a7b92f9e83e933959d023bfa`.

Derselbe Kandidat bestand vollständig den unabhängig erweiterten Runtime-Verifier-Test, inklusive 467/467 Originaldateien plus Quellvertrag, vollständiger frischer Basisentpackung und ZIP-Prüfung:

| Testgruppe | Ergebnis |
|---|---:|
| Unveränderte 37 bisherige Negativfälle | 37/37 abgewiesen |
| Zusätzliche Cozy-Auslassungen (Status, Equipment, Menü, HUD je vier) | 16/16 abgewiesen |
| Gekürzter Vertrag **und** fehlendes neues Icon; leere neue HUD-Datei | 2/2 abgewiesen |
| Unerlaubtes Heater-Raster, SVG-Master, Menü-Glütchen-PNG, Trim-Studie | 4/4 abgewiesen |
| Zusätzliche LF- und CRLF-Positivproben des exakt identischen Vertrags | 2/2 akzeptiert |

**59/59 Negativfälle**, positiver Originalvergleich aller 467 Studio-Dateien und des separaten Quellvertrags, 2/2 Zeilenendungs-Positivproben, ZIP und Ausgangsinventar nach allen Mutationen unverändert. Tatsächlicher Beleg: `%TEMP%/E234-runtime-215e4bc32266477e997291195627d785/runtime-verify.json`, SHA256 `2af183884375774b7434aecee73a3d564e21b6f55784a65d2f2ebe1f46e899bd`. Dieser Lauf verwendete eine separate, aus der zuvor geprüften Test-Fixture erweiterte synthetische ZIP-Datei.

**Zweiter unabhängiger Durchgang mit dem endgültigen Testskript gegen die vom Kandidaten-Packager tatsächlich erzeugte Fixture:** 490 Payload-Dateien, 491 ZIP-Einträge, 8.928.991 Bytes, SHA256 `20311cd88b3937aee72d967662009e5bce164a9c7a1f4778ad29e61a0e39dede`. Wieder **59/59 Negative und 2/2 LF/CRLF Positive**, alle 467 Originale und Vertrag byteidentisch, ZIP und Ausgangsinventar nach allen Mutationen unverändert. Tatsächlicher Beleg: `%TEMP%/E234-runtime-520a460d95c14d6bbf1078e85a315515/runtime-verify.json`, SHA256 `7c8cd2a464abd7d2ac6b0f3657b3b56f214cc7894e214d7ff2b12b846c81209a`. Beide Proofs betreffen tatsächliche Assetdateien, aber nur synthetische EXE-/Cargo-Notice-Fixtures; weder neue Spielbinärdatei noch produktiver Spielstart.

### Noch getrennt

Frisch gebauter integrierter echter Release am endgültigen Core-/Doti-Stand, vollständiger aktueller Asset- und Lizenzbaum, ZIP und frisch entpackte Release-Verifikation, normaler Spielstart sowie tatsächliche native und Koop-Abnahme bleiben offen. Keine Spielregistrierung, kein Cargo-/GPU-/Release-Lauf durch diesen isolierten Dateiauftrag. Keine Vorschau- oder Source-Dateien zusätzlich aufgenommen.
