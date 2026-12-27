# E234 · isolierter Paket-Smoke und unverfälschte 720p-Belege

**Teilpaket Doti – CPU-/Datei-Nachweis, kein neuer Release oder nativer Spielstart.** Basis `33e173c`. Der bisherige Launcher markierte nur das E155-Profil. Der aktuelle Core verlangt für jede Review-/Demo-Aktivierung zusätzlich die frische zentrale Testwelt. Die historische E234-Sichtprobe endete zwar technisch erfolgreich, aber drei Bilder hatten nur 1280×322. Beides ist jetzt Teil eines verbindlichen, wiederholbaren Launch-/Capture-Gates.

## Änderungen und Schnittstelle

- [Smoke-Playtest.ps1](../../../tools/studio/build/Smoke-Playtest.ps1) ruft direkt nach Anlage des neuen, leeren Proof-Roots das **bestehende** `New-EisplanetTestWorld -Kind review` aus `tools/test_world.ps1` auf. Der Root hat dessen UTF-8-Markierung und eindeutige ID, die getrennten Ordner für frische Paketentpackung, leeres Start-CWD und `userdata` liegen darunter. Die zusätzliche E155-Kennung bleibt im leeren Profil erhalten. Bestehende Proof-Roots, Links/Reparse Points, UNC-Pfade, geschützte normale/historische Profildaten und Überschneidungen zwischen Paketquelle und Proof-Root werden abgelehnt. Keine neue zentrale Schutzimplementierung; der native Core prüft die Grenzen nochmals selbst.
- Im **Child**-`ProcessStartInfo.Environment` setzen wir LOCALAPPDATA, APPDATA und XDG_DATA_HOME auf genau dieses `userdata`, EISPLANET_TEST_WORLD auf den markierten Root und ausschließlich die nötigen E155-Review-Variablen. Fremde geerbte EISPLANET_*/LUNEX_*-Einträge und Asset-/Cargo-Startpfade werden entfernt; dies schließt fremde Invites, Outputpfade, Demo-/Volume- und Fixture-Schalter ein. Normale GPU-Umgebung bleibt unverändert. Kein Eingriff in Benutzerumgebung, System-DPI, Ton, Save, Installation, andere Prozess-Handles oder Produktivcode. Nur der selbst gestartete Prozessbaum wird im Timeout-Fall beendet.
- Monitormaßstab: Der Runner liest bei fehlendem `-DpiScale` den primären Monitor mit der Windows-Funktion `GetScaleFactorForMonitor` ab. Beim anderen Monitor ist der **gemessene** dortige Faktor explizit mitzugeben. Bevy 0.20.1 verwendet in `bevy_winit/winit_windows.rs` beim neuen Fenster ohne Scale-Override eine logische Größe; `src/review_ui.rs::size()` erlaubt mindestens 640×480. Für 100 / 125 / 150 % sind logische Anforderungen 1280×720 / 1024×576 / 853×480. Höhere Faktoren, bei denen der Core sonst unbemerkt auf seinen Default 1600×900 zurückfiele, werden vor dem Start abgewiesen. Das ist eine Startanforderung, **keine Garantie**, dass der OS-/Renderer-Pfad diese physischen Maße beim nächsten Capture tatsächlich liefert. Keine künstliche Auflösungsanpassung und keine globalen Einstellungen verändert.
- Nach dem Start vollständige Paketverifikation erneut durchführen, auch vor der Bewertung der Native-Quittungen. Jede der vier erwarteten Originalaufnahmen muss exakt 1280×720 **physische** Bildpixel aufweisen, korrekten PNG-Header und dekodierbaren Bildinhalt haben. Ein grobes RGBA-Raster verwirft mindestens 95 % schwarze bzw. fast einfarbige Aufnahmen; es ersetzt keine Sichtprüfung. Keine 1-Pixel-Toleranz, keine Hochrechnung, kein Teil-PASS, keine erzeugten Ersatzbilder. Alle Capture-Fehler werden gemeinsam aufgeführt. `smoke-summary.json` entsteht erst bei vollständigem maschinellem Erfolg und enthält gemessene/angegebene DPI, angeforderte logische Größe, Marker-/Asset-/EXE-Hashes, tatsächliche PNG-Größen/Hashes und RGB-Abdeckung. Danach menschliche Sichtabnahme weiterhin Pflicht.

## Tatsächlicher CPU-Nachweis

`Test-E234SmokeIsolation.ps1` lädt die **wirklich verwendeten** Produktionsfunktionen mit `-LibraryOnly` und erzeugt ausschließlich kleine synthetische Fixtures in einem neuen Ordner. **48 Checks bestanden, 0 gestartete Spiele.** Testet zentrale und spezialisierte Marker, Neuverwendungsverbot, getrennte/enthaltene Testpfade, fehlerhaften UNC-Pfad, unveränderte synthetische Save-Bytes, vollständige Child-Umgebungsbereinigung bei absichtlich falschen und case-variierten Overrides, 7 unveränderte Parent-Environment-Werte, DPI-Arithmetik und frühe Ablehnung unmöglicher/nicht endlicher Werte, `-Execute`-Pflicht, echte PNG-Dekodierung und Fehlerfälle. Synthetischer Save-SHA256 unverändert:
`4539c2670aadced149058aa074c03b5e9e91307fe28f3a9e5b85101bd7c32d1f`.

Der CPU-Prüfbericht `cpu-smoke-isolation-summary.json` liegt im separaten, neu erstellten Proof-Root `C:\dev\eisplanet-e234-smoke-proof-1427e9250ae0461195cc2f32f20e931f`. Die synthetische korrekte 720p-PNG wurde vollständig dekodiert (RGB-Abdeckung 1,0; vier Farben). Ein-Pixel-Abweichung, 1280×322, schwarz, gültiger Header ohne Bildinhalt, falscher Header und fehlende Datei wurden abgewiesen. Primärer Monitor auf dem Windows-Arbeitsrechner tatsächlich per API abgefragt: 150 %.

**Zusätzlich tatsächliche, bereits vorhandene E234-Aufnahmen unverändert erneut durch genau dieselbe PNG-Funktion geprüft:**

| Original aus vorheriger Paketprobe | Gate |
|---|---|
| [01-menu.png](proof/01-menu.png) | 1280×720, 345 verschiedene abgetastete RGB-Werte, nonblack 0,99792: angenommen |
| [02-tool-purchase.png](proof/02-tool-purchase.png) | 1280×322: verworfen |
| [03-car-entered.png](proof/03-car-entered.png) | 1280×322: verworfen |
| [capture.png](proof/capture.png) | 1280×322: verworfen |

Damit wird der alte Teilbeleg **nicht** zum vollständigen Nachweis umgedeutet.

## Reproduktion / offenes gemeinsames Gate

```powershell
$fixture = Join-Path $env:TEMP ('e234-smoke-cpu-' + [guid]::NewGuid().ToString('N'))
& ./tools/studio/build/Test-E234SmokeIsolation.ps1 -ProofDirectory $fixture

# Erst im abgestimmten GPU-Slot aus einem neuen, vollständigen, geprüften Release-Paket:
$proof = Join-Path $env:TEMP ('e234-native-' + [guid]::NewGuid().ToString('N'))
& ./tools/studio/build/Smoke-Playtest.ps1 -OutputDirectory $newPackageOutput -ProofDirectory $proof -Execute
# Falls tatsächlich ein anderer Monitor als der primäre verwendet wird:
# Zusatz -DpiScale <gemessener Faktor>; 100 bis 150 Prozent.
```

Der dokumentierte frühere Vulkan-Overlay-Workaround bleibt separat eine explizite, prozessbezogene Diagnose; der Runner schaltet ihn nicht stillschweigend ein.

**Offen:** Aktueller gelockter Release-Build und neue vollständige native Paketprobe inklusive Save-/Testweltwirkung und tatsächlicher Sichtprüfung. Der exakte Grund für die historische Auflösungsänderung beim Ingame-Wechsel ist ohne neuen echten Lauf nicht bewiesen. Sollte die Route erneut nur 322 Pixel Höhe liefern, Screen-/UI-Target-/DPI-/Capture-Verhalten im produktiven Core prüfen und korrekt wiederholen; der Runner darf den Fehler nicht kaschieren. Keine Änderung an `src/main.rs`, `src/test_world.rs`, normalem Launcher, Save-System oder `tools/test_world.ps1`. Das Kernteam behält die produktive Abnahme von E191/E234 und den Nachweis, dass echte normale Saves/Fortschritte vom Testmodus unberührt bleiben.
