# E227 R6 / integrierter R25: echter nativer Diagnosebeleg

- Spielquellstand `4c59cee`, Testfixture-only Nachfolger `70917f0` (kein produktiver Unterschied).
- Vollständige kombinierte CPU-Regressionsprüfung mit `cargo test --offline --locked --features dev-tools --bin eisplanet -- --test-threads=4 --nocapture`: **862 bestanden, 0 fehlgeschlagen, 13 ignoriert**. Log `C:/dev/eisplanet-graphics-target/e227-combined-cpu-r25b-20261227.log`.
- Normaler nativer Build `cargo build --offline --locked --bin eisplanet` beendet; SHA256 der eingefrorenen EXE `6E15E39C1276B10A844DF3E8E0EF4DEE8917EC23F211A5A7A6505A76019EE931`. Der alte doppelte Discovery-Plugin-Startfehler ist nicht mehr aufgetreten.
- Isolierter markierter Testordner `C:/dev/eisplanet-graphics-target/e227-native-4c59cee-r25-thin/`, `--solo --volume`, Seed 42, `EISPLANET_E227_SMOOTH=1`, `EISPLANET_E227_R6_TRACE=1`, Szene `volume:mixed:e227-basin-thin`, 1280x720, 420 Frames, Prozess exit 0. Tatsächlicher Screenshot `thin.png`, Originaldiagnose `stderr.log`. Keine persönlichen Saves berührt. Kein Release- oder Coop-Nachweis behauptet.

## Ergebnis

- Der reale Spielstart und Screenshot wurden erfolgreich geprüft. Die 3D-Szene ist noch nicht ausreichend rund. Das große dunkle Relief ist keine bloße Ersatzkappen-Lücke: die drei R6-Strahlen (638,100), (655,64), (734,42) treffen echte Wände, die vorderste sichtbare Geometrie liegt zwischen 7.5e-6 und 9.9e-6 m vom tatsächlichen `SurfaceQuery`-Treffer entfernt. Die Wanddreiecke überspannen radial 2.878 bis 2.934 m. Referenzraum z = Richtung.z * 2000 ergibt ~936.0 m, also die globale 8-m-Baseline-Makrokante. Die konservative bisherige Glättung lässt diese physischen natürlichen Absätze stehen.
- 31 Diagnose-Strahlen; `unsupported_terrain_candidates=0` ist keine GPU-Okklusions-/Blendfreigabe. Bei Pixel (676,107) liegt die veröffentlichte gröbere Feldfläche etwa 0.232 m vor dem echten Treffer. Dünne Diagonalmarkierung separat noch sichtbar. Verbleibende E227-Sichtabweichungen ausdrücklich offen.
- R7 verfolgt echte gemeinsame abgerundete Darstellung und Support-Abfrage an natürlichen Makrokanten mit begrenzter konservativer Übergangszone; gespeicherte Masse/Ertrag bleiben unverändert. Kein scheinbares Shader-Fix oder stilles Verschieben der Toleranzen. Ein finaler visueller und mechanischer Nachweis bleibt nötig.
