# E171 — Lokale Windows-Playtestpakete

**Ziel:** Windows-x64-Release, vollständig geprüfter Export als ZIP und entpacktes Verzeichnis, ohne CI/Upload/Änderungen an Produktcode. Paketierung läuft im eigenen Worktree; nur der Hauptagent integriert das Ticket. Keine Veröffentlichung.

## Produktion

Aus dem Repository (PowerShell 7 auf Windows, installierter Rust/MSVC-Toolchain):

~~~powershell
pwsh -File tools/studio/build/Build-Playtest.ps1 `
  -OutputDirectory "C:\dev\Eisplanet Playtest Packages" `
  -TargetDirectory "C:\dev\eisplanet-studio-release-target" -Offline -Jobs 3
~~~

`-Offline` ist für den lokal verfügbaren gelockten Cache; ohne Schalter kann Cargo bei Bedarf den gelockten Stand beschaffen. Beide Varianten verwenden `cargo build --locked --release --bin eisplanet --target x86_64-pc-windows-msvc`, ohne Dev-Dynamic-Linking. Ausgaben und Cache müssen getrennt und außerhalb des Worktrees liegen. Die gelockte Versionsdatei und der aktuelle Commit werden erfasst; Änderungen an Buildquellen lassen den Vorgang abbrechen. Keine künstliche Laufzeitbegrenzung des Erstbuilds.

Jedes vollständige Paket bleibt unter einem eindeutigen Versions-/Commitnamen erhalten. Eine neue Ausgabe wird erst in einem GUID-Stagingordner erstellt, Hashinventar und vollständiges ZIP werden geprüft; danach folgen die beiden gleichvolumigen Umbenennungen. `LATEST.json` verweist auf ZIP und Verzeichnis samt SHA256 des ZIPs und des Manifests; es wird erst nach beiden erfolgreichen Publikationsschritten atomar ersetzt. Fehler entfernen ausschließlich das eigene Staging/temporäre Archiv, nie ein altes Paket oder einen gemeinsam verwendeten Cache. Ein Publikationsfehler kann ein vollständiges, aber nicht als latest ausgewiesenes neues Paket hinterlassen; die alte Ausgabe bleibt gültig.

Zum Spielen das ZIP in einen beliebigen Ordner entpacken und **Play-Eisplanet.cmd** starten. Das vorhandene Spiel erwartet `assets/` relativ zum aktuellen Arbeitsverzeichnis. Der Launcher setzt dieses zuverlässig auf seinen eigenen Ordner, auch bei Aufruf von woanders, und entfernt Cargo-/Bevy-Asset-Root-Overrides. Das echte Spiel schreibt normale Einstellungen/Saves nur in das jeweilige Benutzerprofil. Bestehende Saves, Zugangsdaten, Raumcodes, Proofs, Rohmodelle und Entwicklungsquellen sind nicht Paketbestandteil.

`pwsh -File Verify-Playtest.ps1 -Directory .` prüft alle Nutzdateien und lehnt zusätzliche Dateien ab. Als unabhängiger Vergleich dient die Manifest-/Archiv-SHA in `LATEST.json`; die Hashes sind keine digitale Signatur.

## Laufzeitassets und Drittanbieter

Die Whitelist beginnt mit getrackten Dateien des Commitstands. Sie enthält veröffentlichte GLBs, ihre explizit verfolgten lokalen Textur-/Buffer-Verweise, Fontdateien, Bevy-WESL/WGSL, materialisierte Texturen, UI-Raster, Laufzeit-Audio und die drei Spielkonfigurationsdateien. Unverbrauchte SVG-Quellen, Engine-Proben, Rohquellen, Screenshot-Atlas-/Reviewbilder, nicht produktiv registrierte Studio-Experimente und ungetrackte Dateien werden nicht kopiert. Ein GLB-Verweis auf eine fehlende, externe oder nicht freigegebene Ressource führt zum Fehler. Neue produktiv verwendete Dateifamilien müssen bei tatsächlicher Spielintegration in die Whitelist aufgenommen werden.

Die getrackten Asset-Credits (u. a. Fira SIL OFL, CC0-Naturbibliothek und Audioquellen), `LICENSES/INDEX.json` und die zugeordneten Originaltexte/NOTICE-Dateien dokumentieren die Windows-gefilterte gelockte Cargo-Auflösung einschließlich Build-Abhängigkeiten. Wo die geladene Crate keinen eigenen Lizenztext mitliefert, ist der Standardtext mit Referenzpaket, SPDX-Ausdruck, Autoren (wenn angegeben), exakter Upstream-Version/URL und VCS-Revision (wenn mitgeliefert) klar bezeichnet, nicht als Originaldatei fingiert. Fastnoise-Lites projektseitig aufbewahrter Originaltext wird verwendet. Vor einer tatsächlichen externen Veröffentlichung bleiben etwa MPL-2.0-Quellbereitstellungspflichten (colored) und fehlende übergeordnete Copyright-Hinweise nochmals zu prüfen; der lokale Build veröffentlicht nichts.

Die PE-Importtabelle des Release-EXE wird auf Windows x64 und systemisch auflösbare direkte DLLs geprüft. Der EXE benötigt weiterhin einen geeigneten Windows-GPU-Treiber und bei fehlender VCRUNTIME140.dll die offizielle aktuelle [Visual C++ v14 x64 Redistributable](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist/). Keine Windows-/MSVC-System-DLL wird heimlich kopiert. Der Test läuft auf dem vorhandenen Windows-Rechner; kein Installer oder zweiter sauberer Windows-Rechner wurde behauptet.

## Reproduzierbare Prüfungen

~~~powershell
pwsh -File tools/studio/build/Test-PackageRules.ps1 `
  -ProofDirectory "C:\dev\eisplanet-studio-release-target\rules-new"
pwsh -File tools/studio/build/Test-BuildFailure.ps1 `
  -OutputDirectory "C:\dev\Eisplanet Playtest Packages" `
  -TargetDirectory "C:\dev\eisplanet-studio-release-target" `
  -ProofDirectory "C:\dev\eisplanet-studio-release-target\fault-new"
pwsh -File tools/studio/build/Smoke-Playtest.ps1 `
  -OutputDirectory "C:\dev\Eisplanet Playtest Packages" `
  -ProofDirectory "C:\dev\eisplanet-studio-release-target\smoke-new" -Execute
~~~

Die CPU-Prüfungen benutzen ein kleines Byte-Fixture für Pfadflucht, gleich große Datei-Manipulation, nicht inventarisierte Dateien und ZIP-Prüfung. Der Fehlererhalt-Test verwendet dagegen das echte vorherige Paket; er lässt den echten Cargo-Metadatenabruf passieren und erzwingt bewusst Exit 73 genau beim Build-Unterprozess. Das prüft den Paketierer-Fehlerpfad, nicht die Rust-Syntax. Bei der nativen Probe wird das echte ZIP frisch entpackt, der Launcher von einem anderen CWD mit beiden Root-Overrides entfernt aufgerufen, ein separates Windows-Profil für die native Solo-Runde verwendet und erneut das unveränderte Paket gehasht. Keine Testdaten gelangen in den ZIP.

## Technische Belege vor Sichtprüfung

- [Paketregeln](rules-summary.json): 5 unsichere Pfade abgelehnt, 815 Runtime-Assetdateien, 183 lokale GLB-Ressourcenverweise (73 GLBs insgesamt), unerwartete und gleich große manipulierte Datei abgewiesen, ZIP geprüft.
- [Buildfehler](fault-summary.json): beide vollständigen SHA-Prüfungen des echten Pakets erfolgreich, LATEST, altes ZIP, EXE und Manifest unverändert.
- Gelockter Clean-Releasebuild aus d9bbde3d41142d617a99f5d9fe2642809d1f70bd, native Toolchain cargo 1.99.0/rustc 1.99.0, 3 Jobs, Dauer 14m10s; fünf vorhandene Kerncode-Warnungen, kein Fehler.
- Erfolgreiche zweite Paketierung mit warmem Build-Cache: 2022 von 2022 Nutzdateien (EXE, Assets, Lizenztexte, Starter, Verifier) byte-identisch zur ersten Ausgabe, LATEST atomar gewechselt, vorheriges Paket erhalten. Build-/Archivzeit und ZIP-Metadaten unterscheiden sich absichtlich; dies ist keine Behauptung identischer EXEs zweier unabhängiger Clean-Builds.
- Lokales Ziel: `C:\dev\Eisplanet Playtest Packages\LATEST.json`. Release-ZIP und vollständige Auspackung liegen außerhalb von Git.

## Native Abnahme — PASS

Zweite archivierte Ausgabe (`...20261227T100338Z-afc78a2b.zip`, 83.437.190 Byte) ist die tatsächlich getestete. [Paketidentität/Hashvergleich](package-summary.json) · [Native Quittungen, Frame-SHA256 und Zeiten](native-summary.json) · [Auszug echte Bevy-Material- und Routenlogmeldungen](native-log.txt).

Das Spiel wurde mit dem echten Paketstarter in einer frischen Entpackung `Fresh Extracted Eisplanet Release` aus dem anderen leeren Ordner `Different Starting Folder` gestartet. Beide Ordner liegen unter `C:\dev\eisplanet-studio-release-target\E171 Native Smoke R2`. `BEVY_ASSET_ROOT` und `CARGO_MANIFEST_DIR` wurden vor Prozessstart entfernt. Das getrennte native Testprofil `userdata` mit der vorhandenen E155-Isolationsmarke ist außerhalb des Paketordners. Das Startskript musste weder Cargo noch eine Entwicklungsumgebung aufrufen.

| Unbeschnittene native Spielaufnahme, 1280 × 720 | Sichturteil |
| --- | --- |
| [Menü](native-menu.webp) | Vollständiger echter Startbildschirm, Heizroboter/Iconstufen und Fira-Schrift; „Einladung einlösen“ und „WÄHLEN“ mit korrekten Umlauten. Stationsboden und Materialdetails sichtbar. |
| [Werkzeugkauf](native-purchase.webp) | Reale native Solo-Runde, Schriften/Iconraster scharf, erster aus erspieltem Guthaben finanzierter Werkzeugkauf einschließlich Bestätigung. |
| [Fahrzeug-Eintritt](native-vehicle-entry.webp) | Original importierte G-Klasse, Dach-/Frostmaterial, geschlossene Karosserie, Bodenkontakt, freier HUD-Korridor. Start 000 km/h. |
| [Reale Fahrt am Hangartor](native-drive.webp) | Dasselbe importierte Fahrzeug, HUD 007 km/h, Homebase 30 m; Eisoberfläche und PBR-Trims ohne sichtbaren Asset-Fallback. |

In der nativen Ausgabe sind die sechs tatsächlich geladenen PBR-Textur-Mipketten der Station (Basisfarbe/Normal/ORM und Decals) explizit bestätigt. Die G-Klasse ist ein reales importiertes E152/E154-GLB (native Quittung `real_model=true`, kein Blockout). Ihre externen Trim-Ressourcen sind im Paketmanifest mit den unveränderten SHA256 erfasst. Der PBR-/Eis-/Wear-Shader ist sichtbar im echten Render; keine Asset-/Shaderladefehler oder ERROR/Panic-Meldungen. Tatsächlicher Fahrweg 5,058 m, 1,869 m/s am Ende. Spielprozess Exit 0; native Runde 47,119 s laut Spiel, Smokeprüfung inklusive Nachverifikation 58,617 s. Alle 2.022 Dateien sind auch nach dem Spielstart unverändert SHA256-verifiziert.

Der erste native Versuch wurde vom bestehenden E155-Profilwächter vor der Partie korrekt abgelehnt: Die isolierte Profildatei hatte noch nicht den konkreten E155-Namen/Marker. Der Smoke-Runner wurde daraufhin angepasst und R2 aus einer neuen Entpackung erfolgreich wiederholt. Dasselbe Release-ZIP und EXE blieben unverändert. Kein Eingriff in Spiel, Save-System, Balancing oder Netzwerk.

**Übergabe an E191/Kernteam:** Toolvertrag `tools/studio/build/`, JSON-Schemata `eisplanet.local-playtest/v1` / `eisplanet.latest/v1`. Das Kernteam bindet bei Bedarf Commit/Version aus dem Manifest in seine Laufzeit-UI und Berichtsanbindung ein, ergänzt neue produktive Assetfamilien in der Whitelist und hält Installations-/Treiberanforderungen separat fest. Die E167-Studio-Exportbeispiele sind noch keine produktiv registrierten Spielassets und gehören nicht ungefragt in dieses Paket. Kein Code außerhalb des erlaubten Studio-Bereichs, keine Cargo-/CI-Änderung und kein Upload. Subjektives Playtest-Feedback ausstehend.
