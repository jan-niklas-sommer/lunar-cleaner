# E91 – Generatorvergleich auf dem vorhandenen Hexraster

## Ergebnis und Entscheidung

**FastNoise Lite 1.1.1** ist der Produktionssampler; 3D OpenSimplex2/FBm mit f64-Koordinaten und unabhängiger Feuchte. Die Höhe bleibt ein vorzeichenbehafteter dimensionsloser Wert, den E95 aus dem eingefrorenen Weltprofil in Meter umrechnet. Kein fremder Planet, kein zweiter Renderer und kein PlanetPlugin. Die Weltkoordinaten, Feld-IDs, Referenzflächen und vorhandene WESL-Renderpipeline ändern sich dadurch nicht. Der reine Adapter wird aus E95/E96 verwendet; alte Flächenwelten sind davon getrennt.

Die Engine-Probe bleibt als explizites optionales Cargo-Feature `planet-engine-comparison` exakt gepinnt und reproduzierbar, nicht Teil des normalen Builds. Die Version der Engine ist nicht die Generatorversion des Spielstandes.

## Reproduzierbare Probe (CPU, native Windows)

Ausgewerteter Stand: Basis `41491c5`, Sampler-Code `9ac9a8d`, Ryzen 9 3900X, Rust 1.99.1, Bevy =0.20.1. `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_INCREMENTAL=0`, bestehendes dev-Profil (Dependencies opt-level 3). Ausführung **ohne Fenster, Renderer oder PlanetPlugin**. Keine Remote-Daten/Spielstände.

```powershell
cargo tree --locked -i bevy
cargo tree --locked --features planet-engine-comparison -i bevy
cargo run --locked --features planet-engine-comparison --example planet_compare -- e91-probe
python tools/planet_compare_image.py e91-probe docs/review/e91/generator-comparison.png
```

Der native Vergleich importiert `src/planet/grid.rs` unverändert: Radius 2.000 m, Hex-Zielfläche 10.000 m², 4.842 Felder (12 Fünfecke). Weltseed 42, gleicher stabiler 32-bit Hash 803958421 für die Primärlandschaft. Keine per-Hex Seeds. Die Engine verwendet `Preset::Frozen.world(seed)`, dann einmal `world.sampler(Body::Planet)` und `site(Dir3).elevation * Radius`. **Nicht** `radius()`: dieses API clippt unterhalb der Meeresspiegelhöhe auf die Wasserhaut. Das öffentlich verfügbare SurfaceSite enthält keine Feuchte; FastNoise misst zusätzlich die unabhängige Feuchte.

Die FastNoise-Probe verwendet 6/3/72 Frequenzen (Grobrelief/Feuchte/Detail je Einheitsradius), 18 % Feinanteil, eine reine Vergleichsamplitude von ±60 m aus 3 % des Referenzradius. Das sind Testwerte, keine festen Balancingvorgaben. Der nichtganzzahlige, versionsgebundene Lattice-Offset verhindert künstlich konstant null an den Polen bei ganzzahligen Frequenzen; nach Änderung sind Nord- und Südpol sichtbar verschieden. E95 übernimmt Wellenlängen/Reliefgrenzen aus E93 (`radius_m / wellenlaenge_m`), Startkorridor und Kollision, E96 die Schichten/Materialien.

Beide Provider bekommen identische Richtungen und denselben Pfad: Hex **20** Zentrum (0.2572130664, 0.7738725825, 0.5787595912) nach Nachbar **761**, 112.189003 m. Gemeinsame Kante bei (0.2694593101, 0.7559836772, 0.5965570886). Je 50.000 vorberechnete Richtungen (halb Route, halb verteilte reale Hexzentren/Lambert-Koordinaten), 5 Wiederholungen, Queryzeit pro Richtung ohne Grid-Aufbau. 1.000 einzelne Sampler-Konstruktionen inkl. Drop (Verteilung im Nanosekundenbereich durch Timerauflösung begrenzt). Für die Kartenprobe 180 × 180 Meter mit je 1 m Abtastung über dieselbe Tangenten-Kamera.

| Messwert, finaler CPU-Lauf | PlanetEngine | FastNoise Lite |
|---|---:|---:|
| Sampler-Konstruktion + Drop Median / P95 | 600 / 800 ns | 100 / 100 ns |
| Query Median, 5 Durchläufe | 4.809,2 ns | **366,9 ns** |
| Schnellster / langsamster Durchlauf | 4.683,1 / 4.880,2 ns | 346,4 / 371,0 ns |
| Höhe Hex 20 Zentrum | 32,397378 m | 13,408071 m |
| Höhe Nord-/Südpol | −0,186346 / 5,982963 m | −15,822720 / 10,411262 m |
| Bildbereich Min / Max | 9,352 / 45,535 m | −18,570 / 27,054 m |
| Größte Nachbar-Höhendifferenz im 1-m-Raster | 6,026 m | 2,688 m |
| Nahtabweichung gleiche Richtung, zwei Projektionskarten | 0 m | 0 m |

Grid-Aufbau allein: **3,096 ms**. Alle 14.520 gemeinsamen Kanten jeweils an 5 Punkten einschließlich gemeinsamer Ecken, insgesamt 72.600 unabhängig zurückprojizierte Richtungen. Max. Richtungsabweichung 4,04127e−16; beide Höhen identisch auf dieser Hardware. Fünfecke 0–11 und Pole endlich. Der gemeinsame Pfad wechselt dieselben Hex-IDs [20, 761]; die Abfrage im bekannten Hexzentrum ist mit frisch konstruierten Samplern gleich. Rohchecksumme der fünf Querydurchläufe 5.346.558,13254349 (Engine) bzw. 1.209.554,85503478 (FNL); unterschiedliche Formen sind beabsichtigt, kein Gleichheitskriterium. Messwerte sind keine FPS, keine Startzeit eines kompletten Spielprozesses und keine Garantie für plattformübergreifende Float-Bitgleichheit.

![Tatsächlich abgefragter Höhenvergleich mit beiden gemeinsamen Hexkarten und Kamerapfad](review/e91/generator-comparison.png)

Technisches Nahtbild aus tatsächlichen TSV-Abfragen, visuell kontrolliert: beide gleiches 180-m-Fenster, gleiche Relief-Farbskala −60..+60 m, gleiche Kamera/Abtastung. Feine dunkle Kontur bezeichnet absichtlich die Hexgrenze, weiße Linie die gemeinsame Tangentenrichtung, unterer Graph den Zentrum-zu-Zentrum-Pfad im selben Metermaß; der senkrechte Marker ist der tatsächliche Hexwechsel. Keine künstliche Sprunglinie in beiden Verläufen an der Grenze. Die Engine liefert charakteristische harte Ridge-/Fracture-Muster, FNL rundere topographische Formen und getrennt steuerbare Wellenlängen. Absolute Höhen unterscheiden sich durch die unterschiedlichen originalen Generatorrezepte, nicht durch verschiedene Kamera. Beide Rohvarianten bei ±60 m sind außerhalb des Startkorridors lokal steil; das ist **keine** begehbare Spielszene. E95 stellt echte Meter-Skalierung und befahrbaren Korridor her.

## Warum diese Wahl?

- Die Engine ist kompatibel, korrekt nahtfrei und für große Wasserplaneten attraktiv. Ihre feste Frequenzgrenze 0,35..3,5, f32-Richtungsabfrage, intern gekoppelte Fraktale/Platten und nicht öffentlich verfügbares Feuchte-Sample erschweren die überschaubare, gezielt befahrbare 2-km-Welt. Die importierte Bibliothek kompiliert allein; kein Plugin wurde registriert.
- Der vollständige FNL-Adapter (Relief plus Feuchte) ist in derselben CPU-Probe **13,1× schneller** als die Höhenabfrage der Engine. Bei vielen Abfragen pro Schicht/Gitterpatch sinnvoller, ohne Kameraeinfluss oder Allokation pro Weltzelle. Physische Wellenlängen kann das eingefrorene Profil separat bestimmen. Vorzeichen bleibt erhalten; Wasser/Vegetation werden später aus der gemeinsamen Oberfläche abgeleitet.
- Kein zweiter weltweiter Mesh-/Hexcache. E95 kann lokale Ergebnisse puffern; der Sampler selbst hält nur drei kleine Rezepte. E96 verwendet denselben Weltseed getrennt von Dekoration, nicht Feldindex oder Sichtweite.

## Versions- und Lizenznachweis

`cargo check` mit beiden zuerst direkten Pins erfolgreich. Danach Engine optional und finaler CPU-Probelauf mit `--offline --locked --features planet-engine-comparison` erfolgreich. Beide `cargo tree --locked --offline [-–features planet-engine-comparison] -i bevy` ergeben nur Bevy 0.20.1; normal hängt nur Eisplanet an Bevy, in der Probe zusätzlich die Engine. Lunex unverändert Rev `15fdc857d938a7aba138f07424a98890245e9779`. Lockfile bestehende Pakete unverändert; hinzu nur diese zwei Einträge.

| Paket + exakte Quellen | SHA256 aus Cargo.lock | Lizenz |
| --- | --- | --- |
| [bevy-planet-engine 0.1.1](https://github.com/dmoore-dwmmholdings/bevy-planet-engine), [API](https://docs.rs/bevy-planet-engine/0.1.1/bevy_planet_engine/) | `c3a2034401b76188d7ced001e7e6ae4d0694c156f3ee86d18f9cc1021176ed23` | MIT © 2026 Dawson Moore; [Hinweis](../assets/licenses/bevy-planet-engine-0.1.1.txt) |
| [fastnoise-lite 1.1.1](https://docs.rs/fastnoise-lite/1.1.1/fastnoise_lite/), [Quelle](https://github.com/Auburn/FastNoiseLite) | `3e5f3c3cc9081e5d0e18bcd50e80cd33cba47fc22f88a9da9c33ecd1c87ea5c0` | MIT © 2023 Jordan Peck und Contributors; [Hinweis](../assets/licenses/fastnoise-lite-1.1.1.txt) |

Abhängigkeit einmalig aus crates.io bezogen; keine Downloads zur Laufzeit. Die gepinnte veröffentlichte Engine-Quelle wurde für die Site-Semantik und Frequenzgrenze direkt geprüft. FastNoise Lite nutzt std + f64 Eingaben; Werte intern bleiben f32. Produktions-Generator prüft Einstellungen und nutzt keine impliziten Ersatzwerte. Tests decken identische Seeds/Richtung, Upper-Seed-Bits, Pole, Wertebereich und ungültige Einstellungen ab; native Spieltests sowie erneuter Example-Test nach Isolierung des Vergleichs-Testharnesses sind noch auszuführen.

## Integration / verbleibende Abnahme

Schritt 1 ist bereits im laufenden Spiel nachgewiesen ([E91-bevy.md](abnahme/E91-bevy.md): unveränderte Lunex-Bedienung, WESL, Host/Gast/Rejoin). Schritt 2 hat echte CPU-Messungen und visuelle technische Nahtbilder, aber das ist noch **kein** Start des neuen E95 Reliefs im realen Spiel. Ausstehend: finaler integrierter `cargo check/test`, tatsächliche Startzeit und normales Lunex/WESL-Laufspiel nach E95/E96 (identische Kamera und ein sichtbarer Startkorridor); integrierter Root prüft. E91 nicht allein aus dieser CPU-Probe auf erledigt setzen.

## Echter Spielstart nach Integration des gewählten Samplers

Normaler Build auf Basis d2fc803, Bevy =0.20.1 und bestehendes Lunex, SHA-256 `BBF854A0D3BE7FC43503AC429B81D2A2261DCADD24A3097EBE4A974D03BE9D6C`. Die optionale Vergleichskompilierung hatte 2/2 Tests bestanden; der integrierte Standard-Cargo-Test lief mit 174 bestandenen, 0 fehlgeschlagenen und 5 ignorierten Tests (vor eng begrenzten E93/E94-Nachträgen). Der gewählte FastNoise-Adapter ist auf 1.1.1 gepinnt und registriert; kein zusätzlicher PlanetPlugin, keine zweite Renderkugel.

| tatsächlicher Lauf | Frames | p50/p95 ms | Ergebnis |
|---|---:|---|---|
| [Menü 720p](review/e91/foundation/menu.png) |120|13,362 / 14,471|Start, Solo-Fokus, Exit 0|
| [Ultrawide native Fehlerbehandlung](review/e91/foundation/join-invalid.png) |150|13,322 / 16,466|Adressfokus, korrigierbare Leereingabe, Exit 0|
| [WESL-Demomaske](review/e91/foundation/e91-demo.png) |181|13,478 / 17,165|97,99 %, 9.459,0 m², keine sichtbare Shaderregression, Exit 0|

[Gefilterte echte Logs](review/e91/foundation/review.txt). Diese Läufe enthalten noch bewusst die Flächen-Referenzszene; der tatsächliche gerichtete Samplervergleich auf dem E90-Hexraster und die Entscheidung für FastNoise sind oben dokumentiert. Das neue metrische Relief und dessen produktive Nutzung werden separat unter E95–E99 umgesetzt, ohne bestehende Saves rückwirkend umzuwandeln.
