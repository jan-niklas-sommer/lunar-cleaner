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
$runParent = Join-Path $env:USERPROFILE '.eisplanet-waldleben' # bereits vorhandener privater Ordner
if (!(Test-Path -LiteralPath $runParent -PathType Container)) { throw 'Privater Run-Elternordner fehlt' }
$run = Join-Path $runParent ('fleet-solo-7613b688-' + (Get-Date -Format yyyyMMdd-HHmmssfff))
python -B $launch --repo $repo --exe $exe --assets $hd --run-dir $run --size small
```

Nur wenn Exit 0, dieselbe Zeile mit `--launch --wait` ausfuehren. Der Launcher erzeugt genau den neuen privaten Run-Ordner (muss fehlen), `native.log` / `native-err.log` und verwendet ausschliesslich den separaten neuen `fleet.forest-globe-paged-extended-solo-checkpoint`. Der kanonische Elternordner muss bereits existieren und innerhalb `USERPROFILE` unter Windows (`HOME` sonst) liegen. Native `private_join_path` laesst keinen externen E:-Savepfad zu; Asset- und Binary-Pfade duerfen dagegen weiterhin auf E: liegen. `launch.json` belegt nur den gestarteten Prozess und PID, nicht etwa ein Fenster; `exit.json` und der exakte Exitcode werden beim realen Prozessende geschrieben. Standard ist `--wait`; explizites `--detach` beobachtet keinen Exit und behauptet weder Fenster noch Spielstartbereitschaft. Der Launcher startet genau einen Prozess, ohne vorhandene Spiele zu beenden oder vorhandene Saves zu ueberschreiben. Erst wenn das echte Fenster sichtbar ist kann der Nutzer Fresh Solo im Fieldbook waehlen. Die 19 Environment-Keys sind exakt explizit gesetzt, alle geerbten `FOREST_*` (auch case-insensitive) werden nur aus der neuen Prozessumgebung entfernt. Keine alten Compact-Solo-, Host-, Proof-, Benchmark-, Testgeld- und ebenso keine V16-Optik-Flags. Der Launcher erzwingt die gemessene Binary-Identitaet und aktuelle Stage-Manifest-Identitaet. Kein automatischer `--launch` in diesem Auftrag.

### Separater genehmigter 500.000-Teststand

Nicht an der Standard-Stage aendern! Obiges Stage-Rezept mit einem **anderen neuen** Zielordner, dessen Name `500k` enthaelt, wiederholen (z.B. `assets-hd-7613b688-fleet-500k`). Fuer minimale Disknutzung kann gleich nur dieser genehmigte separate HD-Teststage erzeugt werden; dann bleibt die vorhandene unveraenderte Standardquelle weiter unangetastet und es entstehen nicht zwei neue Kopien. Die zwei verifizierenden Befehle muessen vor der genehmigten Abweichung gruen sein. Nicht mit vorherigen einfachen Compact-500k-Saves verwechseln.

```powershell
$test = Join-Path $base 'assets-hd-7613b688-fleet-500k'
# Nach frischer unveraenderter Stage-Erstellung mit $test und beiden positiven Verifiern:
$runParent = Join-Path $env:USERPROFILE '.eisplanet-waldleben' # bereits vorhandener privater Ordner
$run = Join-Path $runParent ('fleet-solo-500k-' + (Get-Date -Format yyyyMMdd-HHmmssfff))
python -B $launch --repo $repo --exe $exe --assets $test --run-dir $run --size small --budget500k --prepare-budget
# Erst nach Exit 0: aktuell tatsaechlich spielbare Instanz starten
python -B $launch --repo $repo --exe $exe --assets $test --run-dir $run --size small --budget500k --launch --wait
```

`--prepare-budget` ist expliziter Einmal-Schritt, verweigert bereits vorbereitete/anders benannte Stages, verlangt unveraendertes originales `balancing.toml` mit genau einem Dateilink (keine Baseline-Hardlinks), ruft den kanonischen Verifier auf und ersetzt atomar nur `startgeld = 0.01` durch `500000.0` im isolierten Testfile (34506 → 34510 Bytes); die TOML-Strukturen muessen ansonsten exakt gleich sein. Der Manifest bleibt absichtlich der unveraenderte kanonische Referenzbeleg und die separate `.fleet-500k-preflight.json` protokolliert dessen Hash sowie Balancing vor/nach der erlaubten Abweichung. Jeder spaetere Testlauf prueft alle Manifestdateien gegen SHA256 und die exakte eine Geldabweichung. Keine Release- oder Original-Asset-Freigabe fuer den modifizierten Root behaupten. Keine Testwelt oder Produktwallet wird nachtraeglich editiert; die 500k sind echter eingefrorener Startwert der *neuen privaten* Welt.

## Optisches Remote-Feature separat blockiert, nicht lokaler Fleet Solo

Aus **exakt dem eingesetzten Binary-Quellstand 7613b688**: 11 von 19 mit dem nativen CRLF-normalisierten FNV-1a berechneten Quellfingerprints sind gegen die erwarteten review-Pins unterschiedlich (der spaetere Branch darf dabei eine andere Zahl haben). Der Launcher meldet alle elf einzeln: `cap-geometry`, `cap-native`, `ice-native`, `living-motion`, `building-frost`, `original-support`, `normal-base`, `original-decor`, `native-ice-skin`, `native-ice-skin-geometry`, `native-ice-contact`. Nicht blind Pins aktualisieren und keine falsche Optik-Abnahme behaupten. Die reale erneute optische Huelle-/SourceGraph- und Kontaktpruefung muss die Original-Baum-/Gebaeude-Assetpins, tatsaechliche aktuelle Motion-/Skin-/Footprint-Grenzen, GPU/Scene-Import, Near/Far-Ray-Limits und aktuelle Netzwerkwelt erneut nachweisen, bevor diese optionalen Host-Fernquellen zugelassen werden.

Dieser Guard ist **kein Solo-Startblocker**: `forest_session_peer_optical_sources.rs::selected` verlangt den HD-Netzwerk-Host, explizite `hd_remote_movement_enabled` und ausdruecklich *keine* Fleet-/Industrie-/Station-/Storage-/Jetpack-Capability. `global_peer_open_ground_patch.rs::selected_original_world` wiederholt genau den Host-/No-Paid-Topology-Vertrag. Deshalb darf das lokale Originalstations-/Generator-Solo nicht den V16-Fernlese-Pin verwenden; die entsprechende optische Remote-Capability bleibt gesperrt. Die eigentliche lokale Originalstation, Fleet-GLBs/HD-Bank und Kollision muessen unabhaengig vom Launcher in der echten Instanz belegt werden.

## Nachweise / Abnahme

- 9/9 Unit-Tests (`python -B -m unittest discover -s tools/world_design/fleet -v`, 1,18 Sekunden) gruen: exakt isolierte native Umgebung, originale Byte-only 500k-Abweichung, altes Manifest verweigert, 11/19 reale Quell-Pinabweichungen, falsche Binary startet keinen Prozess/Run-Ordner, privater absoluter Savepfad/fehlender Elternordner/externer E:-Pfad, simuliertes Prozessende Exit101 mit echten separaten Logdateien und kein erfundener Fenster-/Exitbeleg beim Detach.
- Reale Launcher-Preflight mit gemessenem 7613b688 Binary und altem Stage lief bis zum erwarteten Stage-Quellblocker (Exit 1). Danach wurde genau ein neuer privater 500k-HD-Stage tatsaechlich bereitgestellt: `assets-hd-7613b688-fleet-500k`, 821 Dateien, 508.163.300 Bytes, 44/132 Naturfamilien/LOD; kanonischer Verify-Only und unabhaengiger Originalstations-/Generator-Vertrag jeweils Exit 0. Manifest-SHA256 `67e1fa3d75fc1575ddc6f33c44f89966fc7a62037f2ba747739afd934256a2ae`, 15 Original-Fleet-GLBs. Isolierter Budget-Vorbereitungs- und danach separater Check-Only-Pass Exit 0, einzig genehmigter Startwert 500000.0. Kein Baseline-Asset oder Save ueberschrieben.
- Reale native Versuche (Kernteam, nicht dieser Launcher-Fix): Externer E:-Run-Ordner wurde durch `private_join_path` abgelehnt. Zweiter Versuch mit gueltigem privatem C:-Ordner `C:\Users\lasse\.eisplanet-waldleben\fleet-solo-500k-7613b688-20261231-195516070`, PID21488, Prozessende Exit101 vor Fenster. `native-err.log` meldet `no actual deterministic dry normal Homebase/yard on this frozen world` (`witnesses=7732, vegetation=0, ground=6315, access=973, wings=444`) in den original/Stable-access/Curved-rescue-Versuchen. Das ist der echte aktuelle physische Homebase-Planungsblocker vor Fleet-Start, **kein** Asset-/Wallet-/optischer Remote-Fingerprint-Fehler. Bis zur korrigierten und neu gebauten Fundament-/Zugangs-/Seitenfluegelplanung bleibt der bisherige Binary kein spielbarer Fleet-Produktbeleg. Das Assetpreflight bleibt sachlich gruen. Keine abgesenkte Physik oder gefaelschte Plan-Freigabe.
- Nach Launcher-Fix: echte read-only Preflight auf E:-Runpfad Exit1 `must remain inside current user home`; kein Ordner erstellt. Echte read-only Preflight mit gleichem HD-500k-Stage und gueltigem neuen `USERPROFILE/.eisplanet-waldleben/fleet-preflight-private-path-corrected` Exit0; ebenfalls kein Ordner erstellt. In diesem Fix kein realer Prozess gestartet/geschlossen, keine GPU, kein Cargo, keine Save-Aenderung. Ein zukuenftiger neuer korrigierter Build muss mit neuem konkreten Quellcommit und tatsaechlich gemessenem EXE-Hash bewusst gepinnt werden; nicht den bisherigen 7613b688-Erfolg behaupten.
- Nach erfolgreichem Preflight: echtes Homebase-Startmenue und Feldservice G, 1–5 sequentiell, Enter. Ohne Neudebit vorhandene Fahrzeuge erneut betreten; insgesamt 347.600 EUR nach Originalbalancing. F nach Landung/Stillstand aus-/einsteigen. G-Klasse/Cessna Transport; Unimog/Hovercraft/UFO auf echten Frostkontakt. Beobachtung der realen sichtbaren Original-Fleet-Szene und Bewegung, tatsaechliche Wallet-/Receipt-Delta, Speicher-/Wiederaufnahme an separatem Slot. `WALDFLOTTE Bodenmaterial gezeichnet` allein ist kein Kaufbeleg. Kein vollstaendiges Native-/Koop-/Audio-/Performance-PASS in diesem Paket.


## Explizite kuratierte V2-Originalstations-Solo-Probe (kein V1-Fallback)

Der alte gemessene `7613b688`-Executable bleibt der **unveraenderte V1-Default** fuer `--size small|medium|large`; dessen 19 exakte Native-Flags und V1-Slotname aendern sich nicht. Der kuratierte Plan ist ein separater QA-Kandidat, noch keine Produktfreigabe. Der V1-Exe enthaelt den neuen V2-Opt-in nicht und wird fuer V2 ausdruecklich abgelehnt. Kein automatischer Wechsel aus dem Homebase-Fehler, kein Lesen alter Saves als neue Welten.

V2 braucht bewusst den **vollen, tatsaechlich integrierten und geprueften Source-Commit** sowie die **gemessene SHA256 des dazu neu gebauten EXE**. Nicht die alten Pins, keine geratenen Werte und keine Auswahl nur nach Dateinamen. Der Launcher prueft die Git-Identitaet/Abstammung, die vorhandene aktuelle Source-Opt-in- und V2-Private-Slot-Bindung sowie tatsaechlichen Exe-Hash. Der bestehende echte, bereits zuvor unabhaengig verifizierte HD-Stage `assets-hd-7613b688-fleet-500k` behaelt sein **originales** Manifest und den genehmigten separaten 500k-Wert; es wird nicht auf den neuen Build umetikettiert. Alle nicht explizit historisch gepinnten Manifest-Quellrows muessen im geprueften neuen V2 Git-Baum dasselbe Blob behalten (reale Vorpruefung gegen c62a252d: 767/767 nicht gepinnte, weitere 54 Original-HD-Aliase explizit im genehmigten historischen Source-Pin). Eine abweichende Row blockiert. Das ist die verifizierte bestehende Originalasset-Basis, **keine vorgetaeuschte neue Release-Assetmanifestfreigabe** fuer ein spaeteres Binary; fehlende neue Laufzeitassets bleiben ein echter nativer Load-Gate.

```powershell
$repo = 'C:\dev\lunar-cleaner'
$base = 'E:\lunar-cleaner-playtests\E339-core-takeover-20261230'
$assets = Join-Path $base 'assets-hd-7613b688-fleet-500k'
$launch = 'E:\lc-world-fleet-product-20261231\tools\world_design\fleet\launch.py'
# Nach dem tatsaechlichen neuen integrierten Build vom Kernteam setzen:
$exe = '<neuer gemessener V2-exe-Pfad>'
$rev = '<voller gepruefter integrierter 40-Zeichen-Commit>'
$hash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
$runParent = Join-Path $env:USERPROFILE '.eisplanet-waldleben'
$run = Join-Path $runParent ('fleet-v2-medium-' + (Get-Date -Format yyyyMMdd-HHmmssfff))
python -B $launch --repo $repo --exe $exe --assets $assets --run-dir $run --size medium --budget500k --generation-v2 --v2-build-rev $rev --v2-exe-sha256 $hash
# Nur nach tatsaechlich positiver Preflight, und nur fuer echten Native-Test:
# python -B $launch --repo $repo --exe $exe --assets $assets --run-dir $run --size medium --budget500k --generation-v2 --v2-build-rev $rev --v2-exe-sha256 $hash --launch --wait
```

Klein/Mittel/Gross sind explizite `--size small|medium|large` Werte (keine stille Groessen- oder Versionsmigration); Medium ist bisher der physisch gemessene V2-Originalstations-Pruefkandidat. V2-Kandidat setzt in seinem neuen Prozess **20** genaue `FOREST_*`-Keys: gleiches Originalstations-/Robot-/Generator-/Paged-Solo-Profil wie bisher, plus `FOREST_PLANET_GENERATION_V2=1`, **anstelle** des V1-Slotkeys `FOREST_BOOK_PAGED_SOLO_SLOT` ausschliesslich `FOREST_BOOK_PAGED_V2_SOLO_SLOT` im neuen privaten Run-Ordner mit separatem `fleet-v2.forest-globe-paged-extended-solo-checkpoint`. Die Dateiendung bleibt der echte paged Formatvertrag, die V2-Identitaet steckt in der bestaetigten Welt-Recipe des echten Owners. Geerbte fremde V1-/V2-/Host-/Guest-/Resume-/Join-/Proof-/Network-Slotwerte oder inkompatible aktive Rollen werden fuer V2 abgewiesen, nicht stillschweigend entfernt. Der V1-Launcher behaelt unveraendert die bisherige isolierte Umgebungsbereinigung. Beide erfordern den absoluten existierenden kanonischen USERPROFILE-Elternordner und komplett neuen Kind-Run-Ordner. Kein Overwrite/kein Fallback/kein Host-/Guest-Opt-in.

Vor Popen verifiziert der Launcher die exakten gewaehlten Child-Flags/Slot, Manifest- und Executable-Pins erneut. `launch.json` und `exit.json` enthalten die reale Generation/Groesse/Source-Revision/Exe-SHA/Asset-Stage-Revision/Manifest-SHA/Testbudget/Slot-Auswahl und PID/echten Prozess-Exit; diese Belege behaupten niemals ein sichtbares Fenster oder Gameplay-Ready. `--wait` ist Standard, `--detach` opt-in ohne Exit-Freigabe. Optionaler Fern-Optik-Audit liest bei V2 exakt den geprueften neuen Build-Source und bleibt lokaler Solo-unabhaengiger Diagnoseblock, kein stilles Hash-Re-Pinning.

**Pruefstand des V2-Launcher-Adapters:** 14/14 Python-Unit-Tests, 1,32s, einschliesslich aller drei Groessen/20 Keys, V1 19 Keys, V2 nur reviewed-new pins, geerbte fremde Rollen, vorhandene private Slots und geaenderte Asset-Quellrows abgewiesen, simuliertes exaktes Exit101 mit Generation/SHA/Slot-Diagnose und kein Ueberschreiben bestehender Run-Ordner. Reale read-only CLI mit tatsaechlichem alten 7613b688-EXE+SHA und `--generation-v2` verweigerte Exit1 (`old measured V1 executable cannot launch V2`), kein Run-Ordner. Derselbe tatsaechliche V1-EXE + original verifizierter HD500k-Stage ohne V2-Opt-in Preflight Exit0, exakt dieselben 19 Keys und alter V1-Slotname, kein Run-Ordner. Die aktuelle echte V2-Neubuild-ID/EXE-SHA stehen noch nicht fest; kein Native-Prozess in diesem Auftrag gestartet, keine GUI/GPU/Cargo/Save-Aenderung. Ein positives spaeteres V2-Preflight ist daher erst mit dem echten neuen Root-Build moeglich und ersetzt niemals die native Station-/Fahrzeug-/Spielabnahme.
