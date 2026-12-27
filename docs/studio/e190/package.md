# E190 — Übergabe Windows-Playtestpaket und lokaler Rückweg

**PASS, 27.12.2026.** Reale Release-Paketprüfung des exakten, sauber ausgecheckten Detached-Stands `88899ed0297d3ba0757ad1ef0b2a217fa1bc5f9a`. E190 erzeugt ein lokales Windows-x64-**Gameplay**-Paket plus Transport-/Rollback-Beleg. Die abgenommene E189-Studioansicht ist separat ein natives Bevy-Example; dieses ZIP belegt ausdrücklich **nicht**, dass `StudioPlugin` in `main.rs` oder in der bestehenden Spiellogik produktiv registriert wäre. Die produktive Registrierung und echte gemeinsame Host-/Gast-Spielabnahme bleiben E191/Kernteam.

## Exakter Paketstand

| Merkmal | Tatsächlicher Wert |
|---|---|
| Quelle | sauberer Detached-Checkout `88899ed0297d3ba0757ad1ef0b2a217fa1bc5f9a`, keine nachträglichen Source-Änderungen |
| Build | `cargo build --locked --offline --release --bin eisplanet --target x86_64-pc-windows-msvc`, 3 Jobs, installierte Rust/Cargo 1.99.0 |
| Kompilierung | 3 min 55 s, 5 vorhandene Warnungen im Kerncode, keine Fehler |
| SemVer | 0.1.0; anderer Commit, nicht aus Versionsnummer als zeitliche Neuheit ableitbar |
| ZIP | `Eisplanet-0.1.0-88899ed0297d-win-x64-20261227T115130Z-c31629a9.zip`, 83.834.529 Bytes |
| SHA-256 ZIP | `f59a06727f3920a46c0ccfbae044d987566460f0a474bdc79f21d68b8fe310d7` |
| SHA-256 Manifest | `6677625ed616e3e886ef2451568bbcd3811c62f2257b0ae2811f61468ba5a7e8` |
| SHA-256 EXE | `8defdfafe0072e42c5335259ac25f475727b32ca97745e46d1efa8a2164e3c89` |
| Inhalt | 2.022 SHA-inventarisierte Nutzdateien + Manifest (2.023 ZIP-Einträge); 815 Runtime-Assets, 183 lokale GLB-Ressourcenverweise, 415 Dependency-Notices, 31 PE-Importe |
| Lock | `b70e12d3b7417ca7a9c351aa70633625b0543367935783e1ad1f2b80be16d80c` |

**Lokales Ergebnis:** `C:\dev\Eisplanet Playtest Packages\E190-88899ed\LATEST.json` (neuer Unterordner, kein Austausch des bisherigen Installations-/Paketpfads). Die eigene neue LATEST-SHA ist `da92d439abe2c578de6d846c3a0788a80ed6d7dce6fa975759ad38c5d7d960f1`. Der bereits akzeptierte E171-Parent-LATEST bleibt vor/nach Build, Smoke und Update SHA-identisch `56d6de685c535859fa41f632ff07198e3dad0b615c67f924bf75702b575642c7`. Das alte E171-ZIP bleibt SHA-identisch `28cf84aae8de4369d1bcee9edf9e79a8bf403dd63275d1cb98fddcd5c9684a64`. Die neue ZIP- und Manifest-SHA stimmen unabhängig mit LATEST überein; ZIP-Inhaltsliste/Manifestbytes geprüft, alle Nutzdateien verifiziert. ZIP und vollständige Auspackungen verbleiben lokal außerhalb von Git.

Die gegenüber dem alten E171-Paket gemessen acht SHA-geänderten Pfade (keine hinzugefügten/entfernten Nutzpfade) sind EXE, drei Starter-/Verifier-/Hinweisdateien, LICENSES-README, `assets/audio/ice_layers/README.md` sowie `assets/shaders/{coast_water,ice_layers}.wesl`. Der exakte Pfadvergleich und die SHA-Werte ausgewählter aktueller Runtime-GLBs/Trimtexturen/Shaders stehen im [Paket-Readback](proof-package/package-summary.json). Keine Rohquellen/Spielstände/Review-Belege im Release; ausdrücklich **0** `assets/studio/`-Dateien, da deren produktive Nutzung erst E191 anbindet. Die bestehenden Lizenztexte und Abhängigkeitsnotices werden mitgeführt; vor einer späteren externen Veröffentlichung bleiben E171s Lizenz-/Treiberhinweise verbindlich, kein Upload erfolgt.

## Native Prüfung aus frisch entpacktem ZIP — PASS

Der echte Spielstarter `Play-Eisplanet.cmd` lief aus einem anderen leeren Arbeitsordner `Different Starting Folder`, die frische Entpackung `Fresh Extracted Eisplanet Release` hat Leerzeichen im Pfad. `BEVY_ASSET_ROOT` und `CARGO_MANIFEST_DIR` wurden entfernt; kein Cargo-Start, kein Spielstand aus dem normalen Benutzerprofil. Die vorhandene E155-Isolationsmarke beschränkt die Solo-Prüfrunde auf neu erzeugtes `userdata` außerhalb des entpackten Pakets. Der maschinenweite frühere fehlende Epic-Vulkan-Overlay-JSON-Hinweis wurde für diesen Prozess mit `VK_LOADER_LAYERS_DISABLE=~implicit~` unterdrückt (keine Änderung an System oder Renderer-Code). Die echten Paketdateien wurden vor und nach dem Lauf komplett erneut SHA-geprüft. Prozess Exit 0, kein Asset-/Shaderladefehler. Native Route: 49,911 s, kompletter Start+Nachverifikation 60,619 s.

| Echte 1280×720-Aufnahme (verlustfreie WebP-Kopie) | Sicht-/Funktionsbeleg |
|---|---|
| [Startmenü](proof-package/native-menu.webp) | Native Menüschrift inkl. Umlauten, vorhandene SVG-Heizroboter-/Icon-Umsetzung, Stationsumgebung im Hintergrund. |
| [Bestätigter Werkzeugkauf](proof-package/native-purchase.webp) | Reales Solo, erstes Werkzeug aus normal erspieltem Einkommen; lesbare Fira/Material-Icons und Bestätigung. |
| [Fahrzeug-Eintritt](proof-package/native-vehicle-entry.webp) | Tatsächlicher importierter G-Klasse-GLB statt Blockout, Frost-/Trimflächen, native Eisoberfläche und freier HUD-Blick Richtung Homebase. 000 km/h. |
| [Fahrt zum Hangartor](proof-package/native-drive.webp) | Durch echte Eingabe 5,058 m, Endgeschwindigkeit 1,869 m/s (HUD 007 km/h), Abstand 35 → 30 m. `native_chase=true`, `gate_in_view=true`, `complete=true`. |

Neun echte [Material-/Mip- und Route-Log-Quittungen](proof-package/native-log.txt) bestätigen sechs geladene PBR-Kanäle der Station/Decals und drei des Fahrzeugs (je 5 Mipstufen), echten GLB und Terrain (`real_model=true fine_terrain=true`), Kauf und Fahrweg. Die vier Bildbelege sind native Originale ohne Retusche, deren RGB-Pixel beim Archivieren erneut identisch kontrolliert wurden: [Native SHA-/Bildbelege](proof-package/native-summary.json).

**Einordnung der Spielroutine:** älterer E171 derselbe geprüfte Gate-Fahrweg 5,058 m / 1,869 m/s, damals 47,119 s Route, Frame p50 4,215 ms / p95 16,105 ms; jetzt 49,911 s / p50 4,925 ms / p95 17,252 ms. Das sind reale, aber nicht last-/seed-kontrolliert gepaarte Einzel-Smokeläufe; keine Aussage über alleinige Wirkung des Studio-Kits oder kontrollierten Performancegewinn. E172 und E189 liefern die getrennten Diagnostik-/Studiolastbelege. Der E190-Spielweg ist keine vollständige Grafik-/Audio-Neuabnahme oder Koop-Runde.

## Lokaler E186-Updateweg und Rückkehr — PASS

[Unveränderte native Rollback-Zusammenfassung](proof-package/update-summary.json). In einem **neuen**, ausdrücklich verwalteten isolierten Teststamm mit Leerzeichen, `Synthetic Userdata` und zwei selbst erzeugten Sentinels statt tatsächlicher Spielstände. Bereits vertrauenswürdiges früheres ZIP aus dem E171-Beleg installiert; neue E190-ZIP-SHA getrennt aus dem erfolgreich veröffentlichten lokalen Paketreadback verankert. Wegen gleicher SemVer explizites `-AllowSameVersion` (nicht blind neuer/älter behauptet). Vorschauen der alten/neuen Version sowie Rollback schrieben keinen Versionszeiger; erst bestätigte `-Apply`-Aktionen änderten ihn.

| Generation | Tatsächlich aktiver Commit | Vorheriger Commit |
|---|---|---|
| 1 — E171 installieren | `d9bbde3d4114…` | — |
| 2 — E190 installieren | `88899ed0297d…` | `d9bbde3d4114…` |
| 3 — expliziter Rollback | `d9bbde3d4114…` | `88899ed0297d…` |

Beide vollständig verifizierten SHA-adressierten Paketverzeichnisse erhalten, beide **2022/2022** Dateien erneut geprüft; kein Staging-Rest, keine unbekannte/alte Version gelöscht. Altes/neues ZIP und beide LATEST-Zeiger bytegleich zum Anfang. Synthetischer Save SHA `1f9c49ea…` und Settings SHA `00bfc8e3…` vor/nach identisch, keine weiteren Dateien im synthetischen Profil. Kein Spielstart durch den Updater, keine echten Save-/Settings-Zugriffe, kein Netzwerk oder Upload. Die umfassende, bereits akzeptierte adversarielle E186-Fehler-/Recovery-Prüfung wurde hier nicht unnötig wiederholt. Save-Format-Kompatibilität zwischen realen Spielversionen ist hier nicht behauptet und bleibt Kernteam-Aufgabe.

## Repro und E191-Anschluss

Reproduktion auf einem separaten, sauberen detached Worktree des exakten Quellcommits, mit **neuen** Ausgabe-/Proof-Ordnern; nie allgemeines altes LATEST überschreiben. PowerShell 7/Windows, lokale gelockte Cargo-Abhängigkeiten vorhanden:

```powershell
pwsh -File tools/studio/build/Build-Playtest.ps1 `
  -OutputDirectory 'C:\dev\Eisplanet Playtest Packages\E190-neue-Probe' `
  -TargetDirectory 'C:\dev\eisplanet-studio-release-target' -Offline -Jobs 3
# Nur bei freier GPU, bewusstes -Execute, kein anderer Spielprozess:
$env:VK_LOADER_LAYERS_DISABLE='~implicit~'
pwsh -File tools/studio/build/Smoke-Playtest.ps1 `
  -OutputDirectory 'C:\dev\Eisplanet Playtest Packages\E190-neue-Probe' `
  -ProofDirectory 'C:\dev\eisplanet-studio-release-target\E190 Native neue Probe' -Execute
```

Für die Updateprobe `tools/studio/update/Update-Playtest.ps1` mit neuem lokalen verwalteten Installationsordner und getrenntem synthetischen Profil verwenden (Detailvertrag [E186](../e186/README.md)). `-Action Preview` + verifizierter separat vorliegender SHA; `-Action Install -Apply` auf altes E171, dann E190 mit `-AllowSameVersion`, bewusst `-Action Rollback` zunächst nur Vorschau, danach `-Apply`. In manuellem Ablauf Bestätigungsdialog lesen. Nur nach bewusstem Test-Freigabesignal `-Confirm:$false` in Automation. Beide Pakete mit `tools/studio/build/Verify-Playtest.ps1 -Directory <SHA-Paketordner>` erneut prüfen, Generationen und synthetische Profilhashes vergleichen. Die vollständige reproduzierte lokale Testprozedur samt Logdateien liegt außerhalb des Repo unter `C:\dev\eisplanet-studio-update-proof\E190 Update 88899ed`; der Paket-Smokebeleg unter `C:\dev\eisplanet-studio-release-target\E190 Native Smoke 88899ed`.

**E191 noch offen:** echte Integration der Studio-Module und des gemeinsamen Input-/Foto-/Audio-/Report-Vertrags in den produktiven Game-Adapter (kein zweiter Kamera-/Audio-/Effekt-Owner); Runtime-Whitelist/Asset-Credits für tatsächlich neu verwendete `assets/studio/`-Familien ergänzen. Anschließend auf identischem integriertem Main-Commit mit beiden Rechnern neu gelockt paketieren, beide Archive/EXE-Hashes/Build-ID/Zielplattformen prüfen, frisch entpacken und native Host-/Gast-/Wiederverbindungsrunde einschließlich neu verdrahteter Studio-Assets, Eingaben, Kontakt-/Wetter-/Audioeffekte, tatsächlichem E187-Consent/Report sowie versionsbezogener Save-Kompatibilität prüfen. E190 beendet die Grafikteam-Aufgabe, kein Zugriff auf E191 oder weitere Gameplay-Aufträge. Keine Veröffentlichung oder tatsächliche Benutzerinstallation durchgeführt.
