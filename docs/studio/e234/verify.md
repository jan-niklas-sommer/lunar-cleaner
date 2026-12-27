# E234: Offline-Verifikation der Paketbeilagen (Studio-Teil)

**Teilnachweis, kein Abschluss von E234.** Das alte [E190-Spielpaket](../e190/package.md) war bytekonsistent, obwohl die Fira-Beilagen fehlten. Mit dem neuen eigenständigen [Prüfer](../../../tools/studio/build/Verify-Playtest.ps1) fällt genau dieses Paket durch: `assets/fonts/FiraSans-License.txt` fehlt im Manifest. Die bereits akzeptierte E190-EXE wurde nicht verändert oder neu kompiliert. Getestet werden Beilagen und Paketierung, nicht ein neuer Stand der Spielintegration. Kein Upload und keine Installation.

## Was unabhängig vom Dateihash geprüft wird

- Fira Sans Regular/Bold und Fira Mono Medium: die beiden Originaltexte und der Quellenverweis je Schriftfamilie. Für die Volltextprüfung werden ausschließlich CRLF/LF gleichgesetzt. Unterschiedliche Copyrightzeilen, unvollständige Texte oder versehentlich für beide Fonts dieselbe OFL-Kopie fallen durch, selbst mit neu berechnetem Manifest. Die dateigenauen manifestierten Hashes bleiben davon unabhängig.
- Zu tatsächlich ausgelieferten Familien gehören ihre Quellen: Klangcredits mit Original-MIT-Beilage für Firing Order, Nature-README mit Manifest, Modell-/Trimquellen sowie Katalog-/SVG-Credits. Quellcode, Nachweisbilder und Herstellungswerkzeuge müssen dafür nicht ins Spielpaket. Externe URLs werden offline nicht abgerufen; der Prüfer ist kein allgemeiner Linkchecker und kein Rechtsgutachten.
- Der Cargo-Index, seine deklarierte Anzahl und sämtliche zugehörigen `NOTICE.json` stimmen überein. Alle darin genannten Original-, Standard- und Auszugsdateien müssen existieren, vollständig inventarisiert und nicht leer sein. Im Rechner gespeicherte Abhängigkeitsquellen werden zum Prüfen des entpackten Pakets nicht benötigt.

## Tatsächlicher Vorher/Nachher-Nachweis

| | Historisches E190 | Isoliertes E234-Beilagen-Repack |
|---|---|---|
| Gameplay-Commit | `88899ed0297d3ba0757ad1ef0b2a217fa1bc5f9a` | identisch; **kein** aktueller Gameplay-Build |
| EXE SHA-256 | `8defdfafe0072e42c5335259ac25f475727b32ca97745e46d1efa8a2164e3c89` | identisch |
| ZIP SHA-256 | `f59a06727f3920a46c0ccfbae044d987566460f0a474bdc79f21d68b8fe310d7` | `25ba1b99773609437956ac8910cb5597583259459f81fc5d7f144c9225177090` |
| Manifest SHA-256 | `6677625ed616e3e886ef2451568bbcd3811c62f2257b0ae2811f61468ba5a7e8` | `f896625da97c40ee12ad6d0122b1907e2b3d68e8a36d622499d4859fd5f84621` |
| Payload / Assetplan / Komponenten | 2.022 / 815 / 415 | 2.041 / 834 / 415 |
| Archiv-Nachweis | neue unabhängige Anforderung schlägt erwartungsgemäß fehl | 83.875.808 Bytes; alle 2.042 ZIP-Einträge geprüft, separat frisch entpackt und vollständig durch den mitgelieferten Prüfer verifiziert |

19 neue **Originalbeilagen**, keine neuen Modelle, Texturen oder Klangdateien. Bestehende ZIPs und beide historischen `LATEST.json` unberührt (SHA-256 weiterhin `da92d439abe2c578de6d846c3a0788a80ed6d7dce6fa975759ad38c5d7d960f1` bzw. `56d6de685c535859fa41f632ff07198e3dad0b615c67f924bf75702b575642c7`). Das Repack hat ausdrücklich einen eigenen, temporären Pointer, ursprüngliche Herkunftsmetadaten und den Vermerk `gameplay_recompiled=false`. ZIP-SHA beziehen sich auf diesen Lauf; ZIP-Zeitstempel neuer Wiederholungen können abweichen.

**Regressionsbeleg:** Normale 18-Dateien-ZIP-Fixture frisch entpackt positiv; 9 absichtlich fehlerhafte neue Manifest-/Dateipaare jeweils am erwarteten Grund abgelehnt: fehlender Fira-Sans-Text, inhaltlich veränderter Fira-Mono-Text, falsche Fira-Zuordnung, fehlende Originalbeilage aus Cargo, widersprüchlicher Cargo-Einzelnachweis, falsche Indexanzahl, fehlende explizit verlinkte Firing-Order-Lizenz, fehlender referenzierter Standardtext, fehlender deklarierter Notice-Auszug. Im separaten `Test-PackageRules` bleiben die byteweisen und ZIP-Prüfungen bestehen.

### Wiederholung (PowerShell 7 auf Windows, offline)

```powershell
# In einer separaten, temporären PowerShell; nur der neue Prozessbaum erbt dies.
$rules = Join-Path $env:TEMP ('E234-rules-' + [guid]::NewGuid().ToString('N'))
& ./tools/studio/build/Test-PackageRules.ps1 -ProofDirectory $rules
& ./tools/studio/build/Test-E234NoticeClosure.ps1 -FixtureArchive (Join-Path $rules 'fixture.zip')

$proof = Join-Path $env:TEMP ('E234-repack-' + [guid]::NewGuid().ToString('N'))
# $oldZip: die oben gepinnte E190-Originaldatei; $oldCheckout: sauberer Checkout genau von 88899ed.
& ./tools/studio/build/Test-E234ReleaseRepack.ps1 -Archive $oldZip -SourceRepo $oldCheckout -ProofDirectory $proof


```

Die Abnahme von Review-/Demo-Modus, Wertungen und echten Spielstandgrenzen sowie der nach Integration frisch gebaute Release bleiben getrennt beim Kernteam; das hier ist kein Nachweis dafür.


## Native Startprobe (27.12.2026)

Zwei lokale Starts ohne Review-Flags/ohne Spielinteraktion meldeten nach 45 s kein ansprechbares Fenster; im zweiten Start war die SystemInfo, aber keine anschließende GPU-/Fensterquittung im Log. Diese unassistierten Tests waren **nicht** bestanden. Anschließend den etablierten E190-Smokepfad mit der dort bereits dokumentierten, nur prozessbezogenen Vulkan-Layer-Ausnahme benutzt:

```powershell
# In einer separaten, temporären PowerShell; nur der neue Prozessbaum erbt dies.
$env:VK_LOADER_LAYERS_DISABLE = '~implicit~'
$smoke = Join-Path $env:TEMP ('E234-smoke-' + [guid]::NewGuid().ToString('N'))
& ./tools/studio/build/Smoke-Playtest.ps1 -OutputDirectory $proof -ProofDirectory $smoke -Execute -DpiScale 1.5

```

Der E155-Testpfad nutzt den realen Paketstarter und ein neues synthetisches Profil außerhalb des entpackten Pakets. Dieses Mal: NVIDIA GeForce RTX 5080, Vulkan, Treiber 617.14; native Fenstererzeugung, regulärer Solo-Start, Kauf bei 41,256 s bestätigt, tatsächliches Fahrzeugmodell/Fine-Terrain, Fahrt 5,058 m mit 1,869 m/s, Route abgeschlossen in 53,038 s, **Spielprozess Exit 0** (keine Asset-/Shaderladefehler laut vorhandener Smoke-Prüfung).

**Nicht vollständig grüner Smoke-Validator:** Nach dem beendeten Spielprozess wies die bestehende Formatprüfung Zeile 88 auf drei Screenshots mit tatsächlich 1280×322 statt 1280×720 hin. Es wird keine künstliche Größenanpassung vorgenommen. Menü vollständig visuell geprüft bei regulären 1280×720 (Schrift/Umlaute lesbar, Heizroboter, Stationskulisse); die folgenden schmalen Originalbilder bestätigen Kaufquittung und Fahrt, zeigen allerdings überlappende HUD-Texte bei dieser unerwarteten Fensterhöhe. Die vollständige 720p-Sichtabnahme und Ursache der Fenstergrößenabweichung bleiben offen. Kein Gameplay-/UI-Reparaturversuch im Packagerticket.

- [Native Menüaufnahme](proof/01-menu.png) (1280×720).
- [Werkzeugkauf](proof/02-tool-purchase.png), [Fahrzeug-Eintritt](proof/03-car-entered.png), [Fahrt](proof/capture.png) (je 1280×322, unverändert; **kein** 720p-Audit).
- [Ausgewählte Logquittungen, ohne persönliche Pfade](proof/native-receipts.txt), [Bildchecksummen und Messwerte](proof/native-summary.json).

Kein Nutzersave gelesen, keine Änderung an Spielcode, keine Installation, kein Upload. Eine normale unassistierte Vulkan-Startprobe und vollständige Sichtprüfung im erwarteten Format dürfen daher nicht als bestanden behauptet werden.

Nach beiden Startvarianten wurde jeweils die tatsächlich gestartete Entpackung separat vollständig erneut geprüft: 2.041 / 2.041 Payload-Hashes unverändert, auch die historischen LATEST-Zeiger und das neue Test-ZIP unverändert. Der Smoke-Formatabbruch überspringt intern seine abschließende Paketprüfung, deshalb wurde Verify-Playtest ausdrücklich nachgeholt.
