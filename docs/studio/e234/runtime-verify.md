# E234: unabhängiger Laufzeit-Paketvertrag (Studio-Teil)

**Teilnachweis, kein abgeschlossenes Release.** Stand: `33e173c813a5ae201ec9bdf54b257f88ce3ba347` plus disjunkte E234-Paket-/Verifier-Arbeit. Windows, PowerShell 7, ohne Cargo, nativen Spielstart, GPU- oder Audio-Tests. Der [bisherige Beilagenprüfer](verify.md) und seine Original-Lizenz-/Cargo-Notice-Prüfungen bleiben bestehen. Diese Ergänzung verhindert, dass die 17 für E191/E235 notwendigen Studio-Dateien durch einen konsistent kürzeren Paketmanifest-Export unbemerkt fehlen.

## Schnittstelle und Herkunft

- Der [Quellvertrag](../../../tools/e191_runtime_assets.json) ist `tools/e191_runtime_assets.json` im Repository (Schema `eisplanet.e191-runtime-assets/v1`). Er enthält 11 Basis- und 6 Ambience-Pfade. Der aktuelle produktive Adapter benötigt beide Gruppen: es gibt keinen optionalen Weg, die Ambience-Dateien im Paket wegzulassen.
- [Verify-Playtest.ps1](../../../tools/studio/build/Verify-Playtest.ps1) bleibt eigenständig offline ausführbar: `-Directory <frisch entpacktes Paket>`, keine Python-, Repo- oder Netzwerk-Abhängigkeit. Das Paket muss die vom Packager unverändert übernommene Vertragsdatei **genau unter** `tools/e191_runtime_assets.json` zusätzlich zum normalen `manifest.json` enthalten, einschließlich ihres eigenen exakten Inventareintrags.
- Der Quellvertrag hat die normalisierte UTF-8-SHA256 `392b32f08d307c3ffc5f801ffba0624e51f04781087eedb99cd6745be3413395` (Git-LF, lediglich CRLF wird gleichgesetzt). Der vertrauenswürdige Verifier enthält diesen unabhängigen Pin. Ein neues, in sich konsistentes Paketmanifest mitsamt absichtlich gekürztem, erweitertem, dupliziertem oder anders formatiertem Vertrag reicht deshalb nicht. Eine bewusst vereinbarte Änderung der Vertragsdatei erfordert im selben Quellstand die Aktualisierung des Pins, des Plans, der Strukturprüfung (derzeit 11 + 6) und der Tests.
- Sämtliche 17 Pfade sind verpflichtend, exakt kanonisch geschrieben, nicht leer, inventarisiert und mit passenden Dateigrößen sowie SHA-256 im Payload-Manifest. Jede andere Datei unter `assets/studio/` wird abgewiesen, auch wenn sie korrekt inventarisiert/gehasht oder in den selbst veränderten Vertrag aufgenommen wird. Insbesondere keine Studio-Vorschau, kein Baker, keine optionalen Cozy-Designstudien, keine pauschale Studio-Ordner-Ausnahme.
- Die Dateipfadprüfung lehnt Aliasformen (Punktsegmente, Backslashes, doppelte Separatoren, abschließende Punkte/Leerzeichen), case-insensitive Duplikate und von der tatsächlich vorhandenen Schreibweise abweichende Inventarpfade ab. Die bestehende Verzeichnisgrenzen-/Reparse-/Byteprüfung bleibt aktiv.
- Die Vertragspfade erzwingen auch die README-Dateien E169/E176/E179 und E180-Credits/Manifest. Aus den echten E180-Credits werden zusätzlich die Verweise auf `assets/audio/world/CREDITS.md`, `assets/audio/ice_layers/README.md`, `assets/audio/engines/CREDITS.md` sowie `tools/firing_order/upstream/LICENSE` samt vorhandener Original-MIT-Prüfung gefordert. Die genaue Quell- und Attributionsangabe für das projekteigene E235-Wolkenrelief bleibt beim [Originalbaker und der Studio-Dokumentation](../skybox-probe/README.md); die beiden erlaubten E235-Laufzeitdateien sind keine externen Drittbilder, und ihre Rohquelle/Beweisaufnahmen gehören nicht ins Release.

**Prüfgrenze:** SHA-256 des Quellvertrags ist keine digitale Signatur für ein Spielpaket. Der Offline-Prüfer setzt einen vertrauenswürdigen Verifier voraus und erkennt Auslassungen/Erweiterungen der deklarierten Studio-Dateipfade sowie defekte Byteinventare. Er kann nicht allein aus einem selbst erzeugten Payload-Manifest bestätigen, dass alle veränderten Spielbinär- oder Assetbytes authentisch sind. Die unabhängige Gegensicht auf Git-Quellbaum und dessen tatsächliche Byteinhalte bleibt Aufgabe des gelockten Build-/Packagers. Der historische E190-Build vor diesem Laufzeitvertrag ist kein neuer Release; dessen altes Beilagen-Repack ist nur mit dem damaligen Prüfer nachweisbar und darf nicht als neuer E191/E235-Build wiederveröffentlicht werden.

## Reproduzierbare isolierte Abnahme

In einem integrierten Checkout (Paketregeln und unabhängiger Verifier aus derselben Revision):

```powershell
$rules = Join-Path ([IO.Path]::GetTempPath()) ('E234-rules-' + [guid]::NewGuid().ToString('N'))
& ./tools/studio/build/Test-PackageRules.ps1 -ProofDirectory $rules
& ./tools/studio/build/Test-E234RuntimeAssets.ps1 -FixtureArchive (Join-Path $rules 'fixture.zip')
& ./tools/studio/build/Test-E234NoticeClosure.ps1 -FixtureArchive (Join-Path $rules 'fixture.zip')
```

Der [neue Regressionstest](../../../tools/studio/build/Test-E234RuntimeAssets.ps1) akzeptiert ausschließlich die synthetische Ein-Komponenten-Fixture des Test-Packagers; die EXE ist **künstlicher Testinhalt, kein Spiel**. In der Fixture werden alle 17 Studio-Laufzeitdateien, Quellvertrag, Fonts und Originalbeilagen tatsächlich aus dem Projekt kopiert. Er prüft Archiv und Basisentpackung positiv und vergleicht die 17 Dateien und den Vertrag zusätzlich bytegenau mit den lokalen Originalen. Jede Mutation erhält eine neue isolierte Entpackung und ein vollständig neu berechnetes Dateiinventar mit korrekten Byte-/SHA-Werten; Ausnahmen sind ausschließlich die gezielt manipulierten Pfadnamen/Doppelzeilen in sonst korrekten Inventaren. Der Eingangs-Archivhash und die unveränderte positive Entpackung werden abschließend erneut geprüft. Ausgegeben werden ein neuer temporärer Proof-Root mit `runtime-verify.json` und der positiven Entpackung; die einzeln neu erzeugten Negativ-Fixtures werden unter diesem eigenen Root nach Prüfung verworfen.

## Tatsächlicher Dateinachweis

Finale synthetische Paketregel-Fixture vom E234-Assetplan-Agenten: 40 Payload-Dateien, 41 ZIP-Einträge inkl. Manifest, 7.869.643 Bytes, ZIP-SHA256 `61e3b03bf6e6e64ef7e678a272b7986a2c66644d1b310c389725651e7a580955`. Positivprüfung des vollständigen Inventars und des ZIP sowie Originalvergleich aller 17 Studio-Dateien und des separaten Quellvertrags erfolgreich; positive Entpackung nach Negativfällen erneut vollständig verifiziert.

| Regression (alle mit neu berechnetem Inventar) | Ergebnis |
|---|---:|
| Je eine der 17 Laufzeitdateien entfernt, einschließlich beider E235-Dateien und aller README/CREDITS/Manifest-Dateien | 17/17 mit konkretem fehlendem Runtime-Pfad abgewiesen |
| Vertrag + Inventareintrag entfernt; Vertrag und Shader zugleich gekürzt; Duplikat im Vertrag; reale vorhandene Vorschau in Vertrag und Payload ergänzt; falsches Schema; nur neu formatierter Vertrag | 6/6 abgewiesen |
| E235-Reliefdatei leer; echte vorhandene Brenner-Vorschau ohne Vertragsänderung; echter Sky-Baker ohne Vertragsänderung | 3/3 abgewiesen |
| Doppelzeile; Doppelzeile anderer Großschreibung; falsche Pfadgroßschreibung; Punktsegment; Backslash; Punkt am Segmentende | 6/6 abgewiesen |
| Je World-/Ice-/Engine-Credits bzw. Firing-Order-MIT-Beilage fehlt; echter E180-Quellenverweis verfälscht | 5/5 abgewiesen |
| Git-LF statt Checkout-CRLF im unveränderten Quellvertrag, gesamtes Inventar neu berechnet | 1/1 erwartet akzeptiert |

**37/37 Negativtests**, 1/1 zusätzliche Positivprobe, Basis positiv. Tatsächlicher JSON-Beleg aus diesem Lauf: `%TEMP%/E234-runtime-023a3d95e4054bfaa09e673c34e4daa0/runtime-verify.json`, SHA256 `e88be45238f2ba7f16f1a491cd09ed48c78a354d1cff82102c04c9c0e96e54d2`. Der Pfad ist nur ein lokaler Testbeleg, keine Abhängigkeit des Prüfers.

**Offen:** produktive neue Release-EXE am abgestimmten Main-Stand, vollständiger aktueller Asset- und Cargo-Notice-Baum, archivierte und frisch entpackte Releaseprüfung einschließlich des vorhandenen `tools/verify_e191_package.py --verify <Paket> --ambience`, echte normale und Review-/Save-Isolation-Startprobe und E191-Spielintegration. Keine dieser Abnahmen wird durch die synthetische Datei-Fixture ersetzt.
