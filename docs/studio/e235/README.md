# E235: abgenommene Himmel im vorhandenen Studio-Pass

**Dies ist der isolierte Anschluss für das Kernteam, keine produktive E226-/E191-Abnahme.** Der vorhandene `StudioSkyPlugin` hat genau einen Hintergrund. Ohne `PaintedSky` bleibt die klassische E169-Darstellung gewählt. Die vier abgenommenen R3-Stimmungen verwenden die originale [Wolkenmalerei](../../../assets/studio/skybox-probe/painted.wesl) und denselben [Reliefatlas](../../../assets/studio/skybox-probe/cloud-relief.png).

## Schnittstelle für E226 / E191

1. `StudioSkyPlugin` einmal registrieren; nur den gewünschten perspektivischen Kameras die vorhandene `SKY_LAYER` ergänzen. Keine zweite Hintergrundgeometrie, `StarfieldPlugin` und sein bestehendes Kamera-Cubemap nicht duplizieren oder ersetzen.
2. Statischer erster Anschluss für eine Spielprobe: `let (input, art) = SkyMood::ClearIceDay.reference();` Beim vorhandenen `SkyPresentation` `input` setzen, `enabled = true`, `art` als `PaintedSky`-Ressource einsetzen. Die anderen drei `SkyMood`-Stützpunkte sind abgenommene Vergleichsbedingungen, **keine vier diskreten Wetterzustände**.
3. Zur Laufzeit kommen radialer Aufvektor, nichtparallele Osttangente, Sonnenstand, Tagesphase und optische Wetterwerte aus der autoritativen Welt. `PaintedSky::from_weather(input, cloud_cover, orbit)` leitet den Nachtanteil stetig aus dem Sonnenstand ab und prüft normierte Werte. Präsentationsbewegung wird über `SkyInput.motion_phase` (Zyklen) vorgegeben; reduzierte Bewegung hält die letzte Phase fest. Kein eigener Taktgeber, keine lokale Wetter- oder Koop-Simulation.
4. Die Kernwelt liefert `orbit` als stetigen Anteil 0 (Luft) bis 1 (Weltraum) aus der **radialen** Kamerahöhe relativ zur tatsächlichen Planetenoberfläche. Normalisierungsbereich und Qualitätsprofile sind Entscheidungen des Kernteams. Bei 1 ist der E169-Hintergrund verborgen; sichtbar bleibt die vorhandene Spiel-Cubemap. Mond-/Sonnenposition und Licht-Simulation werden nicht überschrieben; `reference_rig()` liefert nur die vier kalibrierten Lichtmuster für Vergleich und Art Direction.
5. Release-Paket einschließen: `studio/e169/sky.wesl`, `studio/skybox-probe/painted.wesl`, `studio/skybox-probe/cloud-relief.png` relativ zu `assets/`. Der [Original-Baker](../../../assets/studio/skybox-probe/sculpt_clouds.py) ist editierbare Quelle und keine Laufzeitabhängigkeit. Keine neuen fremden Inhalte.

**Wenn E189 im Spiel läuft:** Der übergeordnete `StudioPlugin` registriert E169 bereits und schreibt `SkyPresentation` aus `StudioInputs` während `StudioSet::ApplyInputs`. Dann ausschließlich `StudioInputs.camera` (gültig) und `StudioInputs.sky` befüllen, `PaintedSky` separat setzen und **keinen zweiten** direkten Schreiber oder Plugin-Start installieren. Fehlende Kamera deaktiviert die Präsentation absichtlich. E176s optische Abschwächung wird dort bereits angewandt, also nicht im Adapter ein zweites Mal multiplizieren.

## Reproduzierbare isolierte Prüfung

E169 und das neue [E235-Beispiel](../../../examples/studio_e235.rs) verwenden bei der E235-Prüfung **nur den produktionsfähigen Studio-Himmelspfad**. Das historische [R3-Vergleichsbeispiel](../../../examples/studio_skybox_probe.rs) behält seinen separaten Vergleichspass; Kamera, sphärisches Gelände, Material und Platzierung seiner 17 GLB-Instanzen sind jetzt für beide Prüfbeispiele [dieselbe Quelle](../../../examples/support/sky_reference_scene.rs). Gleiche Gelände-, Fahrzeug- und Kamerakonfiguration, 1280×720 und AgX. Die Höhenfolge im Beispiel ist ein definierter Prüfpfad; sie simuliert kein Raumschiff und kein Wetter.

PowerShell im Worktree. Die GPU-Probe erzeugt einen bislang **nicht vorhandenen** Ordner; bestehende Belege bleiben erhalten:

```powershell
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
$env:CARGO_TARGET_DIR='C:\dev\eisplanet-graphics-target'  # optional, lokaler Cache
cargo test --locked --offline -j4 --example studio_e169 --example studio_e235
cargo check --locked --offline -j4 --example studio_skybox_probe
$out = Join-Path $env:TEMP ('sky-e235-' + [guid]::NewGuid())
cargo run --locked --offline -j4 --example studio_e235 -- $out
python docs/studio/e235/verify.py $out
```

Der letzte Schritt prüft alle vier Motive gegen die [abgenommenen R3-Originale](../skybox-probe/README.md), den Zustand der einen E169-Entität und das unveränderte Cubemap-Handle, einen gemischten Wetterwert, den atmosphärischen Zwischenzustand bei 25 %/75 %, das Orbitbild gegen deaktivierten Pass mit unveränderter Kamera und zwei unterschiedliche externe Phasen im Modus „reduzierte Bewegung“. Rohbilder/CSV liegen im gewählten Ordner. Optional erzeugt `--publish <Ordner>` ein kompaktes Kontaktblatt, Messwerte und die protokollierten Passzustände.

**Nicht daraus ableiten:** erfolgreiches Rendering über der echten freigeschmolzenen E226-Lichtung, Fahrzeugfahrt, lokaler/Gastzustand nach Rejoin, Verdeckungen durch transparente Spielflächen, Release-Asset-Aufnahme, Grafikprofile, P95/P99 oder VRAM/Kosten auf schwächerer Hardware. Diese Punkte benötigen die tatsächliche produktive Registrierung, Spielzustände und Messungen des Kernteams. Diese Studio-Prüfung startet keinen Leistungsbenchmark und verändert keine Spiellogik.

## Tatsächlicher Prüfstand (27.12.2026)

[Vorher/Nachher und Aufstieg](proof/studio-vergleich.jpg) · [nativer Zwischenschritt bei 75 %, unverkleinert](proof/ascent-75.png) · [Pixelmessungen und RGB-Prüfsummen aller elf GPU-Readbacks](proof/measured.json) · [GLB-, Pass- und Cubemap-Protokoll](proof/checks.csv).

Basis `5134c6a` plus E235-Teiländerung; Bevy 0.20.1, NVIDIA RTX 5080, Vulkan 617.14. Beide Beispiele erfolgreich gebaut; isoliert `studio_e169` **6/6**, `studio_e235` **10/10** Tests bestanden (gemeinsame Basistests enthalten). Ein kompakter nativer Durchlauf mit elf echten Aufnahmen. Alle 17 GLB-Instanzen geladen; genau ein E169-Hintergrund und dasselbe Original-Cubemap-Handle in jeder Aufnahme. Das fehlende lokale Epic-Overlay-Manifest erzeugte eine Loader-Meldung; der echte NVIDIA-Vulkan-Adapter und sämtliche Readbacks wurden erfolgreich ausgeführt.

- **R3-Vergleich:** Jedes der vier integrierten Motive ist über das ganze native 1280×720-RGB-Bild pixelidentisch zu seiner genehmigten R3-Vorlage (maximaler Kanalunterschied **0/255**). Deshalb keine zweiten PNG-Kopien derselben vier Bilder im Repo.
- **Übergang:** Im definierten Himmelsstreifen beträgt der mittlere RGB-Abstand zum Bodenbild beim Aufstieg **0 → 6,10 → 70,79 → 146,41** (0/25/75/100 %). Bei 75 % sind Sterne *hinter* den Wolken erkennbar. Der Endpunkt entspricht bei identischer Kamera dem unveränderten produktiven Sternfeld bei deaktiviertem E169-Pass: **0/255** Maximaldifferenz. Kein Beleg für einen echten Spielflug.
- **Reduzierte Bewegung:** Zwei verschiedene externe Phasen (0,12 und 0,83) bei gehaltenem Bewegungszustand: **0/255** Maximaldifferenz. Der mittlere Wetterzustand unterscheidet sich nachweislich von beiden Endpunkten. Sichtkontrolle des Vergleichsblatts: Tag mit klarer Staffelung, warme Abendfüllung, differenzierte graue Front und meergrüne Polarlicht-Vorhänge erhalten; keine offensichtliche Verdeckung der GLB-Silhouetten.
