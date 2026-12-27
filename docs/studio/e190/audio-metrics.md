# E190 · Übergabe Audio, Visier und Diagnostik (E172 / E177 / E180 / E189)

**Geprüfter Checkout:** `88899ed` (E189-Merge; HEAD und geprüftes
origin/main vor Beginn gleich). Die folgenden Befunde stammen aus den
versionierten **nativen** Rohbelegen; E190 hat sie auf diesem Checkout
erneut ausgewertet, nicht eine neue Spielfahrt oder Koop-Runde behauptet.
Keine zusätzliche Audio-Engine, kein neuer Renderer, keine Änderungen
an Core-Mixer, Spielphysik, Netz, Save oder Balancing. Autorisierte
Produktionsintegration und echter Koop gehören E191.

## Anschlussmatrix

| Modul / Pfad | Aktivierung und benötigtes Spielinput | Rückgabe / sichtbare Wirkung | Konflikte und offene E191-Integration |
| --- | --- | --- | --- |
| [E172](../e172/README.md), `src/studio/metrics/` | Einmalig `MetricsPlugin` hinter DefaultPlugins + Lunex, optional `MetricsGpuTimer` hinter DefaultPlugins; im gemeinsamen `StudioPlugin{gpu_diagnostics:…}` bereits enthalten. `StudioInputs.diagnostics: Option<DiagnosticsRequest{visible,scale}>` setzt die Anzeige. CPU/Frame aus echter Realzeit/sysinfo; nur tatsächlicher Netzadapter liefert `MetricsNetwork::set(NetworkSample{source:Measured,…}, now)`, bei Verlust `clear()`. Demonstration ausdrücklich als SIMULATION. | `MetricsSnapshot` optionale lokale Zahlen, `MetricsFrame` rohe reale ms + Sequenz, `MetricsSystems::Sample` für Verbraucher; nearest-rank `summarize(&raw_ms)`. HUD 720p/UW. GPU-Graph-Zeit nur echte Timestamp Queries, niemals „GPU-Auslastung“. | Kein zweites Frame-, GPU- oder Sysinfo-Plugin, keine zweite Metrikansicht; kein Hosttraffic aus Standalone. `None`/Stale explizit „nicht verfügbar“, Netz im echten Host/Gast messen; E187 opt-in passende Felder auswählen, keine Telemetrie/Adresse/Token. Display-Aufwand auf ruhiger echter Spielszene erneut ABBA profilieren. |
| [E177](../e177/README.md), `src/studio/visor/` + eigene PNGs `assets/studio/e177/` | `VisorPlugin` einmalig, im `StudioPlugin` bereits registriert. `StudioInputs.visor: Option<VisorFeed>`, tatsächlicher `CameraFeed` (autoritative Transform, absolute Position, Render-Origin). Adapter gibt bestätigte Sequenz/Epoch und tatsächlichen Kontaktpunkt, Mund-/Betrachterposition, radial Up, Ereignistyp/Stärke und `ViewContext` an `VisorInput.reset_epoch/context/viewer/submit`; unabhängige `VisorSettings` für Frost, Restdampf, optische Rollreaktion, Reduced Motion. | `VisorFrame` liefert Alpha, Roll, Restwolken/Queue und `render_copy(authoritative)` rein visuelle Transform; vorhandene Kamera ist Eigentümer. Frost/Restdampf nach bestätigtem Hit, bounded Pool und Menü-/Fahrzeugfades. | Kein zweiter Treffer-Ray, keine zweite Schadens-/Schmelz-/Physikberechnung, keine Veränderung Autorität/Zielausrichtung. E119 besitzt primäre Effekte/Pool und Ton; nur ergänzende Endwolken. E191 koppelt bestätigte Host-Receipts, Floating-Origin, echte Settings und vorhandenen Kamera-Renderpfad; prüft Epoch-Rejoin, Stale Events, getrennte Optionen und echte Nah-/Fernwirkung. |
| [E180](../e180/README.md), `src/studio/ambience/`, [Klangassets](../../../assets/studio/ambience/CREDITS.md) | Pure `AmbiencePlanner::update(AmbienceInput,dt)` einmal pro bestehendem lokalen Mixer-Takt: `StudioInputs.ambience: Option<AmbienceInput>` liefert bestätigte Abdeckung, externe Wetterstärken, lokal tatsächlich freigegebene Bäume/Distanz/absolute Anker, Epoch-Zeit, Enable und bestätigte Warnung. Vorhandener Core-Mixer E118 übernimmt Playback, Busse, Preferences und virtuelle Stimmen. | Vier `AmbienceCue` (Ice/Hangar/Forest/Storm), Key, Asset, relative Priority 10/20/22/16, Pre-Bus Gain, absoluter optionaler Anker, `resume_frame`. Budget Σ Gain ≤1; schneller Warnungsduck und sanfter Raumschichtwechsel. | Core `ClipBank` erlaubt aktuell nur `audio/`; nur vier konkrete `studio/ambience/*.wav` kontrolliert freigeben/mappen. Nicht mit alter E110-Waldwind-Schleife oder geschwindigkeitsabhängigem Wind doppeln. E118 muss echte richtige Stereo-Distanz, vollständige Loopperiode beim virtuellen Resume, geschützte UI-/eigene-/Partnerpriorität, Einstellungen, Hörerlebnis und Koop-Rejoin prüfen; keine zweite Produktions-Audio-Engine. |
| [E189](../e189/README.md), `src/studio/mod.rs` `StudioPlugin`; `examples/studio.rs`+`demo/ambient.rs` | `StudioPlugin` wird einmal zur Präsentation aktiviert, erhält independently optional Camera/Sky/Wetter/Heat/Visier/Contacts/Ambience/Language/Build-ID/Diagnostics. Der **separate** `StudioDemoPlugin` gehört nur ins Example. `DemoAmbiencePlugin` benutzt tatsächliche native DemoCamera, vorhandenen Decoder, sechs vorgeladene native Loops inkl. Zwei-Engine-Referenz und bestätigte Test-Warnungen. F3 Diagnostics, H Last, K Warnung, 1–3 Orte, F8–F12/C Feed-Tests. | DE/EN 27/27 tatsächliche Szenen-/Bedienbelege; ein Listener/World-Camera, sechs Native-Sinks, zehn vorhandene PCM-Clips, gemessene reale GPU/Frame-Werte, keine erfundenen Netzwerte; fehlende Eingaben schalten nur betroffene Ansichten/Loops stumm bzw. aus. | **DemoAmbient-/World-/Interface-Fixtures nicht produktiv registrieren.** E191 verbindet tatsächliche bestehende Kamera/Sinks, Wetter, Session, Text und Input. Echo von Demo-Warnungen, doppelte Listener/Kamera, zweites Wetter-/Overlay-/Audio-System verhindern. Keine zusätzliche Audioausgabe in `StudioPlugin` selbst. |

## E172 · unabhängige erneute Rohdaten-Auswertung / Last

Aus allen 16 versionierten `frames.csv` in
[proof](../e172/proof/) erneut nearest-rank gerechnet: **9.600 reale
Frames**, je Ort/Format ABBA, 600 Frames je Block, 1.200 OFF und 1.200 ON.
GPU-Werte ausschließlich vorhandene `gpu_fresh_graph_ms` (jeder echte
Timestamp einmal), keine Wiederholung unveränderter Anzeige-Samples.
Gleiche deterministische Kamera, GLBs, VSync off, Ryzen 9800X3D / RTX
5080 Vulkan; 120 Warmup-Frames vor Messung. `network_kind` in allen
9.600 Zeilen DEMONSTRATION, nie echte Netzlast.

| Szene | Real P50 OFF→ON ms | Real P95 OFF→ON ms | echte GPU P50 OFF→ON ms (Δ) | GPU P95 OFF→ON ms | frische GPU Samples OFF/ON |
| --- | ---: | ---: | ---: | ---: | ---: |
| Basis 720p (13 originale GLB-Instanzen) | 2,6194→2,5858 | 3,9100→3,9096 | 0,4874→0,5171 (+0,0297) | 0,5087→0,5501 | 1186/1188 |
| Waldüberflug 720p (400 Kiefern) | 2,3527→2,5675 | 3,2120→3,4397 | 0,6380→0,6700 (+0,0320) | 0,6817→0,7009 | 1186/1188 |
| Maschinenlast 720p (110 Originalinstanzen) | 2,7702→2,7040 | 3,4999→3,2286 | 0,6149→0,6300 (+0,0151) | 0,6326→0,6454 | 1195/1190 |
| Basis 2520×1080 | 2,2411→2,3786 | 2,7659→12,0818 | 0,5888→0,6075 (+0,0187) | 0,5983→0,6602 | 1193/1189 |

Alle Werte stimmen mit dem früheren [Protokoll](../e172/proof/verification.json)
überein. GPU-Timer in beiden A/B-Zuständen aktiv; nur Kosten des sichtbaren
Panels verglichen, **nicht Preis gesamter Diagnostik**. Fremde Rust-Builds
liefen gleichzeitig: 12/8, 8/8, 8/8 bzw. 8/6 aktive Rust-Prozesse vor/nach
den Läufen; UW CPU-Mediane 62,7% / **100%** / 54,5% / 55,9%.
UW-Wall-P95 deshalb nicht kleinreden, aber auch keine isolierte
CPU-Overhead- oder Performance-Verbesserungsbehauptung. E191 soll die
echte Lastszene mit derselben Kamera, Warmup, Qualitätsstufe und
Hardware in einem tatsächlich buildfreien Zeitraum erneut vergleichen.
Native 720/UW-Bilder und Pixelvergleich vorhanden; keine überdeckte
Welt außerhalb des Panels und Rückkehr OFF.

## E177 · wiedergeprüfte native Visualbelege

`python -B tools/studio/visor/verify.py docs/studio/e177/proof`
auf dem frischen Checkout erfolgreich; sämtliche Assertions,
Messwerte und tatsächlichen Bildhashes wie [archiviert](../e177/proof/verification.json).
Einzige JSON-Abweichung: drei CSV-Arbeitsdatei-SHA wegen automatischem
Git-CRLF-Checkout. Kanonisches LF und `git show HEAD:<samples.csv>`
liefern jeweils exakt den ursprünglichen archivierten SHA
(ON, OFF, Reduced). Keine neue Proofdatei oder Original-SHA überschrieben.

| Modus | reale Frames gesamt | Wall P50/P95 ms | echte GPU P50/P95 ms | max. sichtbar/Queue |
| --- | ---: | ---: | ---: | ---: |
| OFF | 4352 | 2,1040 / 2,5309 | 0,42214 / 0,45338 | 0/0 |
| Normal | 3876 | 2,3892 / 2,7351 | 0,43059 / 0,47795 | 3/6 |
| Reduced | 4550 | 1,9735 / 2,4895 | 0,42829 / 0,44570 | 1/2 |

Gleiche native Perspektive. ON Erste echte Restwolke 35.809 zentrale
geänderte Farbkanäle (>5/255); zweite 33.163. Idle ON/OFF exakt gleiche
Pixel, keine sichtbare Shader-Vorwärmung. Edge-Frost 9.189 Kanäle Normal,
3.276 Reduced, UW15.539. Reticle RGB64/255/224 an vier Pixelproben
identisch. Höchster optischer Roll 0,0077374 rad (~0,443°);
max. Richtungsabweichung 1,33×10⁻⁷ (Float-Rundung), Positionsabweichung 0.
Separate Kamera/Frost-Optionen und Menü/Fahrzeug-Kontexte setzen
Roll/Frost/Queue korrekt zurück. GPU-P50 Normal–OFF +0,00845 ms in
diesen separaten realen Referenzläufen, keine isolierte CPU-Kausalität.
[Bewegtclip](../e177/proof/E177-Visor-Native.mp4) 9,06 s / 272 Frames
aus 133 zeitgestempelten nativen Screens, **stumm** (rein visuelle
Ergänzung, kein zusätzlicher Ton); kein behauptetes natives 30-fps-Capture.
Kein tatsächlicher neuer Host-Receipt oder Spielsteuerungs-/Koop-Test.

## E180 · tatsächliche Klangprüfung und Wiedereinstieg

Vier WAVs PCM16 mono / 48k, 16–22 s, fünf referenzierte Originalquellen: alle vier
generierten und fünf referenzierten Projekt-WAV-SHA exakt geprüft.
Außerdem alle vier Dateien vollständig **in-memory** aus dem
kanonischen aktuellen Generator neu erzeugt und bytegenau mit Git-WAV
und [Manifest](../../../assets/studio/ambience/manifest.json) verglichen.

**Fresh-checkout-Problem geschlossen:** Das historische Generator-Digest
`88c656757e541633facf67d679cf88d6055877aa2ae90c7f8dcc531a36e96841`
war in der Original-Windows-Erzeugung aus LF-Script + abschließender
zusätzlicher CRLF-Leerzeile entstanden. Kanonischer Git-Blob
`bce1068d2ccd38a8bffee723114d68359e94f45515c07015b3c4bacd94a7bbaf`,
Windows-Worktree
`98634b6833260ef58f0b634b97db17969bed1ed55687594cbeb79813`
(siehe tatsächliche Prüfausgabe) haben allein wegen Text-EOL andere SHA.
`sha256(git_blob + b"\r\n")` trifft das historische Digest **exakt**.
E190 hat nur den [Verifier](../../../tools/studio/ambience/verify.py)
um deterministische, explizit geloggte LF/CRLF-/max. eine zusätzliche
abschließende Leerzeilen-Rekonstruktion ergänzt. Nur ein Kandidat mit
**exaktem historischem SHA** wird akzeptiert, keine nichtleere
Byteänderung oder Binär-Asset-Toleranz. Negative In-memory-Änderungen
`RATE=48000→48001` und `ROOT=Path→ROOT =Path` wurden abgewiesen.
Roh-exakte bzw. kanonische Checkout-Version bestanden. Der vollständige
Original-CLI-Verifier auf dem frischen Checkout mit neuer externer
Belegdestination reproduziert den gesamten [Report](../e180/proof/native-report.json)
inhaltlich exakt und die Offline-Referenz-WAV bytegenau
SHA256 `1357fd71b2591368175abeee75de32aba0d4637240d6560284171eafe909b55c`.
Original-Manifest und Original-Proofs bleiben erhalten.

- Naht-Delta-Perzentile 0,5815–2,1882 der inneren Samples; Naht-RMS
  im inneren 20ms-Pegelbereich, keine Null-Lücke oder Clipping.
- [Native scoped Aufnahme](../e180/proof/native/process.wav): 37,000 s,
  WASAPI Prozess-only 3.700 Pakete / 0 Discontinuities; 30/30
  Projektasset-Instanzen, 6/6 fortlaufende sink cursors (36,995s Ende),
  keine Rücksprünge durch Raumwechsel. Native RMS −33,340 dBFS, Peak
  −12,483 dBFS, Crest20,857, 0 Clips.
- Vier echte Reservewarnungen: im mechanischen Attackband
  NCC 0,8521–0,9869, Template/Residual +4,235…+15,720 dB,
  Einsatz 68–70ms nach native Event; objektive Nachweise nicht
  allein Lautheitswerte. Stufen Eis/Halle/Wald/Sturm unter Ruhe und
  Last, Rückkehr Hallenschutz. Offline-Referenz separat als
  vereinfachte räumliche Prüfrechnung bezeichnet; keine neue
  produktive Engine.
- **Bekannte Stereo-Lücke:** Rodio 0.22.2
  `source/spatial.rs::set_positions` nutzt für das linke Ohr
  `left_dist-right_dist` positiv im Pan-Faktor. Realer Baum links:
  korrekt Equal-Power R/L −3,822dB, pinned Rodio +2,411dB,
  native +2,404dB. Rechts korrekt +4,180dB, Rodio −2,435dB,
  native −2,522dB. Keine blinde Kanalvertauschung, weil
  distanzabhängige Faktoren ebenfalls hineinwirken. E118
  korrigiert tatsächlichen bestehenden räumlichen Pfad und prüft
  reale linke/rechte Quellen sowie Entfernung/Kamerarotation.
  E180 liefert nur Positionen, Messreferenz und Daten.
- **Wiedereinstieg:** Bei Allokation aus virtueller Stimme gilt
  `floor((max(epoch_seconds,0) % (frames/48000))*48000)`.
  Niemals `PlaybackSettings::LOOP.start_position` als Ersatz
  verwenden: gepinntes Bevy wiederholt dann nur den abgeschnittenen
  Rest. E118 benötigt phasenrichtige ganze Rotation
  (offset→Ende, dann 0→offset, ganze Periode wiederholen) im
  bestehenden Mixer/Decoder. Im laufenden Loop nicht jeden Frame
  seeken, keine Neuallokation bei bloßer Raumgrenze. Stimme, Budget,
  Actual Preference und Rejoin weiter E118. Studio-Assetpfade nur
  kontrolliert freigeben; keine doppelte alte Waldschleife.

## E189 · Zusammenspiel im tatsächlichen Example

DE720p und EN2520×1080 aus finaler R2 SHA
`c393c0333c80d9b0c0ec6a6f3acb5a5fbd0c46676583b556725be6f64e193329`
haben jeweils **27/27** echte Captures. Erneut beide
[DE](../e189/proof-r2/de/audit.json) / [EN](../e189/proof-r2/en/audit.json)
JSON geprüft: Eis, Wald, Hangar und Rückkehr, 6 Native-Sinks und 1
Listener, keine doppelte Kamera/Effekte. Das sind reale dynamische
Example-Diagnosewerte, keine stabilen Spiel-Benchmarks;
beispielsweise Ice DE GPU **DE 0,961024 ms,
EN 1,805056 ms**; Forest DE1,182464 / EN2,194176 ms,
Hangar DE0,555008 / EN0,734464 ms; verschiedene Auflösungen und
Einzelsamples, daher kein A/B- oder Netzvergleich.
Fehlender Audio-/Kamerafeed: beide Sprachläufe alle vier Gain-Treiber
0, Sinks bleiben logisch erhalten; zurück aktive Ice-Layer.
Warnungszähler nach K exakt 1. Kein fabrizierter GPU-/Netzwert.

[Native EN-R2 process-only Audio](../e189/audio/README.md) erneut aus
[FLAC](../e189/audio/process-r2-en.flac) **im Speicher** dekodiert,
SHA aller 5.542.488 PCM-Bytes
`e4af62dac2ca84488a7d10926d5dacd95156b078a1c03238772ab2d2b1f668aa`
und FLAC-Digest exakt. 31,420s, 3.142 Pakete/0 Discontinuities,
−34,292 RMS/−13,636 Peak/20,657 Crest/0 Clips. Mit dem versionierten
EN-Zeitlog und dem unveränderten Reserve-WAV K-Warnung unabhängig
erneut reproduziert: 8,247180s Event → 8,304127s Signal, 56,947ms,
NCC0,9188, Template/Residual +7,338dB im Attackband; fehlendes
Audio bzw. Kamera −96,709/−96,699 dBFS RMS, Peak −90,309
(Quantisierungsgrenze, **keine behauptete absolute Digitalstille**).
Motor-Aus tatsächlich 8,955dB RMS leiser als Last. Wetterfehlfeed
lässt übrige Audioquelle weiterlaufen. Keine Systemlautstärkeänderung,
kein Mikrofon/globaler Mix. E189 hat in EN echte Audiowiedergabe
aufgenommen, DE belegt native Sinks/Inputs, kein zweiter DE-WAV-Beleg
erfunden.

**Hörurteil bleibt OFFEN:** root und Agent haben echte PCM-Audioeingabe
der Laufzeit versucht; beide „audio content omitted because you do
not support audio input“. Weder E180 noch E189 behauptet subjektives
Hören. Die echten Aufnahmen bleiben verfügbar zur tatsächlichen
Hörabnahme, inklusive zerstörungsfreiem FLAC. Objektive Naht-/
Warnprüfung ist nachgewiesen; vollständiger Hörentscheid sowie
korrigierte Stereo-Richtung im produktiven Mix an E191 übergeben.
Keine persönliche Playtest-Rückmeldung als schon erfolgt behaupten.

## Quellen und E191-Abnahmecheck

Keine externen neuen Samples oder Musik. Herkunft:
[E180 Credits](../../../assets/studio/ambience/CREDITS.md),
[E110 Original-Wald](../../../assets/audio/ice_layers/README.md),
[World-SFX CC0](../../../assets/audio/world/CREDITS.md),
[Firing Order Engines](../../../assets/audio/engines/CREDITS.md):
projektgerenderte eigene Motor-WAVs auf gepinntem MIT-Simulator
(Meenic; upstream MIT notice im Repo). E177 Frost/Dampf/Brenner-PNGs
eigens generiert, natürliche E92-GLBs Quaternius CC0 bestehendes
Manifest, eigene E42 Bunsenbrenner/Hand-GLBs, vorhandene Ice-PBR,
E169-Sky und Fira-Fonts mit vorhandenen Lizenzdateien.
E172 Lastbelege gleiche Original-GLBs und Schriften,
Bevy/WGPU gepinnt; keine neue Runtime-Abhängigkeit, keine
Auto-Telemetrie. E189/E180 Windows WASAPI prozessbegrenzter
bestehender E148-Helfer erzeugt Beweisdatei, nicht Produktionspfad.

E191 konkrete Tests auf echtem Spielbuild und zwei Rechnern:

1. **Registrierung:** ein tatsächlicher Kamera-Controller/World-Listener,
   nur ein UI-/Metrikplug-in/Poolsystem; kein DemoAmbientPlugin in Main;
   StudioInputs tatsächlich aus bestehender Spiellogik, bei fehlendem
   Hostkontakt/Asset/Camera/Wetter nur abhängige Optik/Audio deaktivieren.
2. **E172:** Host und Gast echte opt-in RTT/TX/RX-Probe, laufende CPU/
   GPU/RAM-Quellen, Stale-/Disconnected-Reset, kein Fake oder Telemetrie.
   Diagnose an/aus und alle Qualitätsstufen, gleicher Seed/Kamera/
   Auslastung auf stillgelegten Build-Prozessen (keine fremde Prozesse
   beenden). Real/GPU separat in ms; WGPU ohne Timestamp-Unterstützung
   „nicht verfügbar“. E187 Bericht nur explizit ausgewählte Werte,
   ohne weitere Personen-/Asset-/Verbindungsdetails.
3. **E177:** bestätigte Primär-/Terminalkontaktsamples bei nah/fern,
   gleiche reale Treffer/Abtragsmenge mit Optik aus/an. Host/Gast
   verspätete/duplizierte/out-of-order Receipts, SnapshotEpoch/Floating
   Origin, Fahrzeug/Menü/Rejoin. Real-Aim/Kamera unverändert, Roll-only
   Render-Kopie, Poolgrenzen, Reduced/Frost/Kamera/Residue einzeln,
   720/UW und unabhängige Safe-Zone. Keine parallele Primärhauchquelle.
4. **E180:** erlaubte Studio-WAVs laden und alte doppelte
   Wald-/Wetterlayer entfernen. E118 realen Voice-Pool in stiller Halle,
   Außenwind, freigeschmolzenem Wald, Wetter/Volllast mit vielen
   Maschinen, eigenem/Partner-Fahrzeug, Warnung messen und tatsächlich
   hören. Bewiesene korrigierte Stereo-Richtung, echte virtuelle
   phasengenaue Reallokation und vollständige Periode, kein Hardcut/
   Ghost-/Loopnaht, Warnung bleibt verständlich, Volume/Bus/Prefs
   pro lokalem Spieler, Host/Gast und Rejoin ohne stale Loop. Geklärte
   Scope-Grenze: E190 liefert vorliegende technische Native-Proofs;
   echte Hör- und Produktionsintegration durch E191, nicht
   Zweitengine.
5. **E189:** kombinierte echte Spielszene mit allen Modulen, DE/EN
   inklusive langer deutscher Texte, Bedieneingabe/Report-Fokus,
   reduzierte Bewegung/Flash/Audio-Feed und Rückkehr. E171/E186
   Build-ID und Rollback-/Updatepfad aus den separaten
   Paketbelegen prüfen, keine automatische Veröffentlichung.
