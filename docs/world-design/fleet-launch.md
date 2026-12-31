# Wiederholbare echte Waldflotten-Solo-Instanz (E288)

**Stand:** `7613b6887508090f331dd7af23ef67dfa8e34c07`, bereits gebauter opt2-Executable `forest_planet_perf_wave2_7613b688.exe`; Build-Log `perf-wave2-opt2-7613b688-build.log`: Exit 0, 468,47 s. Dateigroesse 314.896.573 Byte; SHA256 `44aa75b221d7e5c43a52ac5a9838da155e5a2fe96d235f46e68d3b50120b3187` am vorhandenen Binary tatsaechlich nachgemessen. Neuer Launcher `tools/world_design/fleet/launch.py` ist kein neues Spiel, keine Sandbox und keine Produktfreigabe. Er nutzt die tatsaechliche bestehende E288 Originalstations-/Generator-Solo-Auswahl mit Paged Ground, standardmaessig Klein.

## Realer Asset-Gate und naechster reversibler Schritt

Bestehender HD-Stage `E:\lunar-cleaner-playtests\E339-core-takeover-20261230\assets-hd-a962d0b5` war zuvor nachgewiesen (826 Files, 508.858.560 Bytes, alle 132 Natur-LOD, 54 genehmigte Originalalias-Zeilen, 772 sonstige deklarierte Git-Blobs auch in 7613b688 identisch). Trotzdem ist er **kein** aktueller Stage: tatsaechlicher Packager-Aufruf mit `--rev 7613b688 --fieldbook --weather --owner-trees --gas-generator --verify-only` lieferte Exit 1 `Staged source manifest does not prove exact selected vegetation and requested asset bytes`. Das Manifest bezeichnet a962d0b5, und die aktuelle Closure enthaelt zwischenzeitlich neue Daten. Nicht einfach das Manifest umbenennen oder einzelne alte Dateien in einen neu behaupteten Root kopieren.

Die minimale echte isolierte Stage-Rezeptur ist der existierende Packager auf dem **vollen** Git-Checkout (hier `C:\dev\lunar-cleaner`), keine weitere Cargo-Kompilierung. Der Zielordner muss neu sein; kein fremden Root wiederverwenden. Vor Stage-Erstellung sicherstellen, dass etwa 510 MB plus Reserve frei sind; zuletzt auf E: ca. 2,4 GB frei. Waehrend Nutzer-Playtest keine schwere Kopie in diesem Paket gestartet.

```powershell
$repo = 'C:\dev\lunar-cleaner'
$base = 'E:\lunar-cleaner-playtests\E339-core-takeover-20261230'
$exe = Join-Path $base 'forest_planet_perf_wave2_7613b688.exe'
$hd = Join-Path $base 'assets-hd-7613b688-fleet'
$rev = '7613b6887508090f331dd7af23ef67dfa8e34c07'
Set-Location $repo
if (Test-Path -LiteralPath $hd) { throw 'Stage bereits vorhanden; nicht ueberschreiben' }
python -B tools/forest_fleet_assets.py --rev $rev --out $hd --fieldbook --weather --owner-trees --gas-generator
if ($LASTEXITCODE) { throw 'Stage fehlgeschlagen' }
python -B tools/forest_fleet_assets.py --rev $rev --out $hd --fieldbook --weather --owner-trees --gas-generator --verify-only
if ($LASTEXITCODE) { throw 'Stage-Verifikation fehlgeschlagen' }
python -B tools/forest_candidate_assets.py --repo $repo --source-commit $rev --manifest "$hd\forest\asset-manifest.json" --owner-trees --release-contract normal-station-hd-tracks-gas-generator
if ($LASTEXITCODE) { throw 'Originalstation-/Generator-Verifikation fehlgeschlagen' }
```

Die unabhängige Verifikation muss die exakte Assetclosure inklusive originale Station- und 15 Fahrzeugmodelle, Baumquellen, Generator (GLB und Terms), Tracks und Belege tatsaechlich pruefen. Kein erweiterter Modus mit falscher einfacher Stage; `energy_free_players=true` bindet das aktuelle E288-Profil. Der Launcher selbst ruft den unabhaengigen kanonischen Verifier nochmals auf; einfacher Probe-Aufruf startet kein Fenster, schreibt keinen Spielstand:

```powershell
$launch = 'E:\lc-world-fleet-product-20261231\tools\world_design\fleet\launch.py' # bis Integration; danach $repo\tools\world_design\fleet\launch.py
$run = Join-Path $base ('fleet-solo-7613b688-' + (Get-Date -Format yyyyMMdd-HHmmssfff))
python -B $launch --repo $repo --exe $exe --assets $hd --run-dir $run --size small
```

Nur wenn Exit 0, dieselbe Zeile mit `--launch` ausfuehren. Der Launcher erzeugt dann den neuen Run-Ordner (muss fehlen), `native.log` und verwendet ausschliesslich den separaten neuen `fleet.forest-globe-paged-extended-solo-checkpoint`. Er startet genau einen Prozess, ohne vorhandene Spiele zu beenden oder vorhandene Saves zu ueberschreiben; Nutzer waehlt Fresh Solo im Fieldbook. Die 19 Environment-Keys sind exakt explizit gesetzt, alle geerbten `FOREST_*` (auch case-insensitive) werden nur aus der neuen Prozessumgebung entfernt. Keine alten Compact-Solo-, Host-, Proof-, Benchmark-, Testgeld- und ebenso keine V16-Optik-Flags. Der Launcher erzwingt die gemessene Binary-Identitaet und aktuelle Stage-Manifest-Identitaet. Kein automatischer `--launch` in diesem Auftrag.

### Separater genehmigter 500.000-Teststand

Nicht an der Standard-Stage aendern! Obiges Stage-Rezept mit einem **anderen neuen** Zielordner, dessen Name `500k` enthaelt, wiederholen (z.B. `assets-hd-7613b688-fleet-500k`). Fuer minimale Disknutzung kann gleich nur dieser genehmigte separate HD-Teststage erzeugt werden; dann bleibt die vorhandene unveraenderte Standardquelle weiter unangetastet und es entstehen nicht zwei neue Kopien. Die zwei verifizierenden Befehle muessen vor der genehmigten Abweichung gruen sein. Nicht mit vorherigen einfachen Compact-500k-Saves verwechseln.

```powershell
$test = Join-Path $base 'assets-hd-7613b688-fleet-500k'
# Nach frischer unveraenderter Stage-Erstellung mit $test und beiden positiven Verifiern:
$run = Join-Path $base ('fleet-solo-500k-' + (Get-Date -Format yyyyMMdd-HHmmssfff))
python -B $launch --repo $repo --exe $exe --assets $test --run-dir $run --size small --budget500k --prepare-budget
# Erst nach Exit 0: aktuell tatsaechlich spielbare Instanz starten
python -B $launch --repo $repo --exe $exe --assets $test --run-dir $run --size small --budget500k --launch
```

`--prepare-budget` ist expliziter Einmal-Schritt, verweigert bereits vorbereitete/anders benannte Stages, verlangt unveraendertes originales `balancing.toml` mit genau einem Dateilink (keine Baseline-Hardlinks), ruft den kanonischen Verifier auf und ersetzt atomar nur `startgeld = 0.01` durch `500000.0` im isolierten Testfile (34506 → 34510 Bytes); die TOML-Strukturen muessen ansonsten exakt gleich sein. Der Manifest bleibt absichtlich der unveraenderte kanonische Referenzbeleg und die separate `.fleet-500k-preflight.json` protokolliert dessen Hash sowie Balancing vor/nach der erlaubten Abweichung. Jeder spaetere Testlauf prueft alle Manifestdateien gegen SHA256 und die exakte eine Geldabweichung. Keine Release- oder Original-Asset-Freigabe fuer den modifizierten Root behaupten. Keine Testwelt oder Produktwallet wird nachtraeglich editiert; die 500k sind echter eingefrorener Startwert der *neuen privaten* Welt.

## Optisches Remote-Feature separat blockiert, nicht lokaler Fleet Solo

Aus **exakt dem eingesetzten Binary-Quellstand 7613b688**: 11 von 19 mit dem nativen CRLF-normalisierten FNV-1a berechneten Quellfingerprints sind gegen die erwarteten review-Pins unterschiedlich (der spaetere Branch darf dabei eine andere Zahl haben). Der Launcher meldet alle elf einzeln: `cap-geometry`, `cap-native`, `ice-native`, `living-motion`, `building-frost`, `original-support`, `normal-base`, `original-decor`, `native-ice-skin`, `native-ice-skin-geometry`, `native-ice-contact`. Nicht blind Pins aktualisieren und keine falsche Optik-Abnahme behaupten. Die reale erneute optische Huelle-/SourceGraph- und Kontaktpruefung muss die Original-Baum-/Gebaeude-Assetpins, tatsaechliche aktuelle Motion-/Skin-/Footprint-Grenzen, GPU/Scene-Import, Near/Far-Ray-Limits und aktuelle Netzwerkwelt erneut nachweisen, bevor diese optionalen Host-Fernquellen zugelassen werden.

Dieser Guard ist **kein Solo-Startblocker**: `forest_session_peer_optical_sources.rs::selected` verlangt den HD-Netzwerk-Host, explizite `hd_remote_movement_enabled` und ausdruecklich *keine* Fleet-/Industrie-/Station-/Storage-/Jetpack-Capability. `global_peer_open_ground_patch.rs::selected_original_world` wiederholt genau den Host-/No-Paid-Topology-Vertrag. Deshalb darf das lokale Originalstations-/Generator-Solo nicht den V16-Fernlese-Pin verwenden; die entsprechende optische Remote-Capability bleibt gesperrt. Die eigentliche lokale Originalstation, Fleet-GLBs/HD-Bank und Kollision muessen unabhaengig vom Launcher in der echten Instanz belegt werden.

## Nachweise / Abnahme

- 5/5 Unit-Tests (`python -B -m unittest discover -s tools/world_design/fleet -v`, 1,37 Sekunden) gruen: exakt isolierte native Umgebung, originale Byte-only 500k-Abweichung, altes Manifest verweigert, 11/19 reale Quell-Pinabweichungen, falsche Binary startet keinen Prozess/Run-Ordner.
- Reale Launcher-Preflight mit gemessenem 7613b688 Binary und altem Stage lief bis zum erwarteten Stage-Quellblocker, Exit 1. Keine GPU, kein Cargo, keine GUI und keine Aenderung des vorhandenen Saves. Aktueller HD-Stage muss wie oben wirklich bereitgestellt werden.
- Nach erfolgreichem Preflight: echtes Homebase-Startmenue und Feldservice G, 1–5 sequentiell, Enter. Ohne Neudebit vorhandene Fahrzeuge erneut betreten; insgesamt 347.600 EUR nach Originalbalancing. F nach Landung/Stillstand aus-/einsteigen. G-Klasse/Cessna Transport; Unimog/Hovercraft/UFO auf echten Frostkontakt. Beobachtung der realen sichtbaren Original-Fleet-Szene und Bewegung, tatsaechliche Wallet-/Receipt-Delta, Speicher-/Wiederaufnahme an separatem Slot. `WALDFLOTTE Bodenmaterial gezeichnet` allein ist kein Kaufbeleg. Kein vollstaendiges Native-/Koop-/Audio-/Performance-PASS in diesem Paket.
