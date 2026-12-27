# E180 · Räumliche Natur- und Wettergeräusche

## Umfang / Entscheidung

Vier eigenständige, zyklische akustische Ebenen: Wind über freiem Eis, gedämpfte
Hallenluft, Wind/Rascheln freigegebener Bäume und stärkerer Eissturm. Die
Klanggestaltung ist bewusst nichtmusikalisch. Zwei bereits lizenzierte
Projekttexturen werden in lange, organisch modulierte Fassungen eingearbeitet;
die E110-Naturrufe, der vorhandene Firing-Order-Motor und die echte
Reservewarnung bleiben unverändert. Keine Downloads oder fremden Samples.

- `assets/studio/ambience/`: vier Mono-PCM16-WAV (48 kHz), Manifest mit
  Quellhashes, Loopgrenzen und Generator; Probedateien getrennt.
- `src/studio/ambience/mod.rs`: reiner Präsentationsplaner, keine Spiellogik,
  Audio-Ausgabe, zusätzliche Engine, ECS-Registrierung oder Wetteruhr.
- `examples/studio_e180.rs`: nativer eigenständiger Akustik-Prüfstand mit
  vorhandenen GLBs und tatsächlich laufenden Bevy-Sinks; Geometrie der Halle
  dient nur der räumlichen Referenz, kein neues Homebase-Modell.
- `tools/studio/ambience/`: Generator, unabhängiger Prüfer, Windows-Capture.
- `proof/`: vollständige Aufnahme und Logs, nicht nur offline nachgebaute WAV.

## Klangcharakter und Assets

| Ebene | Dauer / Frames | RMS / Peak (dBFS) | Klangform |
| --- | ---: | ---: | --- |
| ice_wind | 18 s / 864000 | -18.25 / -5.22 | tiefer, nichtstationärer Luftzug, einzelne feine Windstöße |
| hangar_air | 16 s / 768000 | -20.53 / -8.07 | breitbandige tiefe Lüftung, kaum Hochton, kein Dauerton |
| released_forest | 19.115 s / 917504 | -17.50 / -4.36 | diffuse Kronen und bewegte feine Zweige, E110-Wind als strukturierter Anteil |
| ice_storm | 22 s / 1056000 | -15.10 / -3.10 | breitere Druckwellen, Scherung und unregelmäßige Schneekörner |

Statt starrer periodischer Lautstärkeformeln: unabhängige Fourier-geformte
Rauschbänder mit zufälliger Phase, langsam modulierten Wirbeln und wenigen
zirkulär erstreckten Mikroimpulsen. Hangar und Wald klingen spektral
unterschiedlich (Energie >2kHz: Hangar nahe 0 %, Wald 21,1 %;
Eis 5,52 %, Sturm 12,63 %). Das sind **messbare Gestaltungsmerkmale**,
keine Behauptung, dass ein Mensch alle vier subjektiv so gehört hat.

Der Generator nutzt Python 3.14 / NumPy 2.5.2, der unabhängige Prüfer
SciPy 1.18.1 und Pillow. `manifest.json` enthält exakte Framezahl,
PCM-Parameter, Ausgabe- und Quellhashes. Kein Download zur Laufzeit.
Die Schleifen nutzen jeweils die gesamte Datei, Ende exklusiv.
Bei vier Quellen liegen die tatsächlichen Sample-Sprünge über die
Loopnaht in den Perzentilen 0,58–2,19 aller inneren Sample-Differenzen,
Nahtkrümmung 2,87–23,15 %. Die um die Naht zentrierte 20-ms-Energie
liegt jeweils innerhalb der 0,1–99,9%-Spanne der inneren 20-ms-Pegel;
es wurde keine stille Naht eingefügt und kein abruptes Gate verdeckt.

## Übergabe der Schnittstelle (Kernteam E118 / E126 / E127)

Das Spiel übergibt tatsächliche bestätigte Raumabdeckung, freigegebene lokale
Waldmenge/Entfernung und die externe Wetterlage. Das Beispiel benutzt eine
vordefinierte lokale Prüfroute; sie **ist keine produktive Physiksimulation**.

```rust
let cues = planner.update(AmbienceInput {
    epoch: snapshot_epoch,
    since_epoch_s: already_existing_epoch_seconds,
    enabled: ambience_enabled,
    shelter: enclosure_fraction,
    wind: confirmed_wind_01,
    storm: confirmed_storm_01,
    released_forest: actual_released_tree_density,
    forest_distance_m: distance_m,
    forest_anchor_abs_m: confirmed_tree_group_abs,
    hangar_anchor_abs_m: confirmed_vent_abs,
    warning_active: confirmed_local_warning,
}, delta_seconds);
```

Jeder `AmbienceCue` liefert Schlüssel, relative Assetpfade, Priority,
Gain **vor** der vorhandenen Bus-/Preference-Verrechnung, optionalen
absoluten f64-Raumpunkt und `resume_frame`. Außenwind/Sturm sind diffus,
Wald und Lüftung räumlich. Keine Alarm-/Motorquelle aus dem Planer selbst.
Wald ohne freigegebene Bäume oder >90 m wird ausgeblendet; bei verschwindendem
Anker klingt der bisherige Raumpunkt aus, statt den Sound ans Ohr zu setzen.
0–1 Werte werden begrenzt; invalides Input erzeugt keine NaN-Ausgabe.
Die Summe der vier Gains ist höchstens 1, damit vorhandenes
Ambience-Budget (0,12) nicht doppelt umgangen wird. Bei Warnung Duck-Ziel
35 %, Zeitkonstante 55 ms; normale Übergänge 380/570 ms und langsame Erholung.
Warnung bleibt bereits bestehender geschützter UI-Bus (0,29), eigener
Motor bleibt im Maschinen-Bus (0,25). Keine Änderung am echten Game-Mixer.

**Virtuelle Stimmen:** Priorität innerhalb Ambience: Ice10, Storm16,
Hangar20, Forest22. Nie über bestätigte UI-Warnung, eigene/Partner-Maschine
priorisieren. E118 verwaltet echte Stimme und Entfernung; bei fehlendem
Slot oder unhörbarer Lautstärke logisch weiterlaufen lassen, nicht
pro Frame stoppen/starten. Resume-Index:
`floor((max(epoch_seconds,0) % (frames/48000)) * 48000)`.
Nur dann anwenden, wenn Stimme tatsächlich neu alloziert wird;
nicht jedes Update seeken. Ein Bevy-LOOP-`start_position` wäre falsch:
0.20.1 wiederholt laut gepinntem `audio_output.rs` den abgeschnittenen
Rest der Datei endlos. E118 braucht stattdessen eine vollständig zyklische
rotierte Decoderfolge (Offset bis Ende, danach 0 bis Offset, gesamte
Länge wiederholen) oder gleichwertige Cursor-Fortsetzung. Kein neuer
Decoder oder zweite Audio-Engine in E180.

**Anschluss:** E180 liefert Assets bewusst im erlaubten
`assets/studio/ambience`. Der bestehende `ClipBank::get` in
`src/audio/mixer.rs` begrenzt Pfade aktuell auf `audio/`; die produktive
Anbindung darf nur kontrollierte vier Studio-WAV-Pfade freigeben, oder
eine explizite Mapping-Schicht des Kernteams benutzen. Alte
`ice_layer/forest_wind`-Schleife nicht parallel zusätzlich abspielen;
E110 sporadische bestätigte Naturrufe wiederverwenden. Luft-/Wettermischung
dürfte nicht in die bestehende Geschwindigkeits-`motion_wind`-Quelle
hineinmultipliziert werden (unterschiedliche Ursachen). E191 überprüft
später echte Sitzung, Koop, aktive Preferences, Voice-Pool und Stream-Phase.
Nichts in `src/audio/`, `main.rs`, Cargo, Balancing oder Spiellogik verändert.

### Technischer Hinweis: echte Stereo-Richtung in gepinntem Rodio

Das ist ein konkreter **gefundener Anschlussfehler**, nicht Spekulation
und nicht eine Behauptung über behobene Produktions-Stereowiedergabe.
Die native E180-Probe verwendet genau Bevy 0.20.1 / Rodio 0.22.2 mit
vorhandener Ohrbreite 0,3 m und Ambience-SpatialScale 0,08. Zwei tatsächliche
E110-Rufe bei Kamera (40, 1,7, 8) wurden separat gematcht. Blick -Z,
Kamera-rechts +X. Gemessene und unabhängig berechnete Kanäle:

| Quelle | Distanz | Korrekte Equal-Power Referenz R/L | Rodio-Formel R/L | Capture R/L |
| --- | ---: | ---: | ---: | ---: |
| Baum links (35, 1,4, -3) | 12,087 m | -3,822 dB | +2,411 dB | +2,404 dB |
| Baum rechts (46, 1,6, -4) | 13,417 m | +4,180 dB | -2,435 dB | -2,522 dB |

Der gepinnte Bibliotheksquelltext
`rodio-0.22.2/src/source/spatial.rs::set_positions` erhöht den
linken Pan-Faktor mit `left_dist - right_dist`; bei nahen Quellen,
wo Distanzgain saturiert, wird dadurch das fernere Ohr lauter.
Am rechten Ohr symmetrisch. Die native Abweichung zur Bibliotheksformel
ist nur 0,007 bzw. 0,087 dB. Keine pauschale Kanalvertauschung, weil
unterschiedliche Distanzfaktoren richtungsabhängig ebenfalls einwirken.
Der unabhängige E180-Messreport enthält korrekte Vergleichsreferenz:
`p = dot(normalize(source-listener), normalize(camera_right))`,
`A = 1/(1+(distance*0.08)^2)`,
`L = A*sqrt((1-p)/2), R = A*sqrt((1+p)/2)`.
Zentrierung pari bei Distanz Null; `L²+R²=A²`, weitere Entfernung
reduziert A. Das ist eine Prüfrechnung, **kein zweiter Mixer**.
Native Aufnahme bleibt unverändert. E118 kann mit dieser unabhängigen
Vergleichsprobe den korrigierten Stereo-Pfad auswählen und im vorhandenen
Mixer anwenden (keine doppelte Dämpfung). E180 registriert keinen Fix am Core.

## Nativer Prüfablauf und Belege

Buildstand Worktree `feature/e180` ab `5bdc0f1`, Bevy 0.20.1,
Windows/RTX 5080, Vulkan. R1 SHA-256
`5906b4b9fb32c7cb258459c3ceb84422656555f2bf5abe764134c6d6ccadb2de`.
Nativer Build 11,17 s, 10/10 fokussierte Rust-Tests (5 eigene
Planer-Tests, 4 Sky- und 1 PCM-Regression). Szenen 30/30 geladen,
6/6 fortlaufende, pausiert vorgeladene und gemeinsam gestartete native
Loops, am Ende alle Cursor 36,995 s, keine Rücksprünge in 805 CSV-Zeilen,
Phasenabweichung aus zeitgerundetem CSV höchstens zwei Samples.
Die zwei Motorloops sind nur Teil dieses isolierten Last-Prüfstands;
produktiver E118-Pool kümmert sich um echte Betriebszustände und Stimmen.
37,002 s kontinuierliche Route: Eis ruhig → Halle ruhig → Halle Last
→ freigegebener Wald ruhig → Wald Last → Sturm ruhig → Sturm Last →
Rückkehr in geschützte Halle unter Sturm/Last. Keine Hintergrundmusik.

- **[Native Aufnahme](proof/native/process.wav)**, tatsächlich aus dem
  E180-Prozess erfasst per WASAPI (nicht Mikrofon, kein globaler Mix).
  37,000 s PCM16 44,1 kHz Stereo; 3.700 Pakete, 0 Discontinuities,
  0 fehlende Quellen. Kein Volume-/Mute-Eingriff am System.
  Native Gesamtpegel **-33,340 dBFS RMS, -12,483 dBFS Sample-Peak,
  Crest 20,857 dB, 0 geclippte Samples**. Keine Normalisierung.
  SHA256 `cad7946fa7435524205d32099df5354914e333cb6e4262051ca5eaf3650b6bb9`.
- **[Unabhängige Offline-Referenz](proof/offline-reference.wav)** aus den
  tatsächlichen deterministischen Rust-CSV-Gainkurven,
  vereinfachter räumlicher Prüfrechnung und Originalquellen gerendert;
  nicht native Bevy-Wiedergabe. 37 s PCM48k Stereo, -33,502 RMS /
  -12,471 Peak, 0 Clip. Keine Lautheitsanpassung zwischen den beiden Masterfiles.
- [Messreport](proof/native-report.json) mit PCM-Hashes, Rohwerten,
  Naht/Spektren, Stufen, Positionsvergleich und Warnsignal-Matching.
  [Grafik](proof/native/native-analysis.png),
  [native Zielkurven](proof/native/native-route.csv) und
  [tatsächliche Trigger](proof/native/events.csv).
- Vor-Ort-Belegbilder 1280×720 aus demselben Prozess:
  [Eis](proof/native/ice.png), [Halle](proof/native/hangar.png),
  [Halle Motor](proof/native/hangar_engine.png), [Wald](proof/native/forest.png),
  [Wald Motor](proof/native/forest_engine.png), [Sturm](proof/native/storm.png),
  [Sturm Motor](proof/native/storm_engine.png),
  [Sturmschutz](proof/native/sheltered_storm.png).
  Visual review: eindeutig Außen/Innen, Wald und Wetterwechsel am
  isolierten Akustik-Prüfstand erkennbar. Kein Anspruch auf fertige Welt.

**Warnung:** vier bestätigte, im echten Native-Audio detektierte
Reservewarnungen bei 11,65 / 20,95 / 28,80 / 34,75 s. Abgleich gegen
das unveränderte Quell-PCM im mechanischen Attackband 1–6,5 kHz.
Normalisierte Korrelation 0,8521–0,9869; geschätztes
Template/Rest +4,235 bis +15,720 dB, Ereignis→aufgenommener Einsatz
68–70 ms. Die Warnsignale sind messbar weiterhin vorhanden, selbst beim
stärksten Außenmotor. Keine Behauptung, dass Hörer sie subjektiv
in jeder zukünftigen Mischung erkennen. Kein starkes Nachnormalisieren.
Der echte native Ambience-Zielgain summiert maximal 0,999961; mediane
Stufenwerte und Ausgangspegel sind im JSON. Die Roh-Warnungen bleiben
im selben Fenster auf dem separaten UI-Bus; die Hüllkurve der
Ambience duckt schnell und erholt sich ohne Loop-Neustart.

**Hörurteil (ehrliche Grenze):** tatsächliche process-only
Höraufnahme und objektive technische Kontrolle vorhanden. Audioausgabe
an Agent und Hauptagent für eine echte Eigenhörprüfung versucht;
die Laufzeit meldet ausdrücklich „audio content omitted because you
do not support audio input“. Daher **kein subjektives Hörurteil** und
keine vorgetäuschte Wahrnehmung. Die tatsächliche WAV liegt für Hörtest
bei native/ und die objektive Warn-/Nahtanalyse separat vor.
Das verpflichtende Hörerlebnis bleibt unbestätigt; Kernteam/Abnahme
muss diese konkrete Prüflücke offen vermerken, sofern kein
tatsächlich hörfähiger Prüfer verfügbar ist. Spätere produktive
Mixer-Integration und Stereo-Fix nur beim Kernteam, nicht hier.

## Reproduktion

Vom Repository-Root (neue temporäre Evidence-Pfade wählen):

```powershell
python -B tools/studio/ambience/generate.py --out <fresh-assets-dir>
$env:CARGO_TARGET_DIR='<dev-target>'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
cargo rustc --locked --offline --example studio_e180 -j4 -- --cfg eisplanet_e180_audit_r1
cargo test --locked --offline --example studio_e180 -j4
<target>/debug/examples/studio_e180.exe --trace <fresh-route.csv>
<target>/debug/examples/studio_e180.exe <fresh-native-folder>
```

Für tatsächliche Windows-WASAPI-Aufnahme den nativen EXE unverändert
in einen gesonderten neuen Reviewordner als `eisplanet.exe` kopieren,
`tools/review_process_audio.cpp` (E148 vorhandener prozessspezifischer
Recorder, Windows SDK >=20348 mit MSVC) bauen bzw. den vorhandenen geprüften
Recorder verwenden, dann:

```powershell
& tools/studio/ambience/capture.ps1 -Exe <private-review>/eisplanet.exe -Recorder <review_process_audio.exe> -Output <fresh-native-folder>
python -B tools/studio/ambience/verify.py --offline-trace <route.csv> --offline-wav <fresh-reference.wav> --native <native-folder> --report <report.json>
```

Für enthaltene Belege `--offline-trace docs/studio/e180/proof/offline-route.csv`
und `--native docs/studio/e180/proof/native` einsetzen; Output-WAV/Report
in neuen temporären Pfad schreiben. Die Grafik wird bei Wiederholung
deterministisch aus dem Capture abgeleitet. Quellen: siehe
[Credits](../../../assets/studio/ambience/CREDITS.md).
