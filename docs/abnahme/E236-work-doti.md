# E236: Arbeits-Lkw, Hovercraft und Plasma-Arbeitsschiff

Teilintegration, keine Einzelabnahme des gemeinsamen Tickets. Die drei Spielschlüssel und Fahrzeug-IDs bleiben bestehen. Die fertigen GLBs sind abgeleitete Fassungen der unveränderten drei Originale aus `art/`; Materialnamen, PBR-Werte, Szenen, Anker und Gelenkhierarchie entsprechen je Stufe exakt den Originalen (Prüfung im E226-Exporter). Keine Übernahme externer Modelle. Keine Änderung an Physik, Hitreg, Simulationswerten, Saves oder Netzwerk.

| Schlüssel | LOD-Wechsel ab (m) | Dreiecke nah / mittel / fern | Primitive nah / mittel / fern |
|---|---:|---|---|
| unimog | 42 / 132 | 44.904 / 11.619 / 2.895 | 100 / 94 / 43 |
| hovercraft | 65 / 195 | 44.807 / 11.704 / 2.724 | 86 / 85 / 35 |
| raumschiff | 135 / 405 | 44.776 / 11.757 / 2.854 | 109 / 104 / 63 |

Die größeren Silhouetten wechseln später. Gemessen wurden GLB-Daten, keine Bildrate oder GPU-Drawcalls.

## Nachbauen und prüfen (ab Repo-Wurzel)

1. `python -B tools/models/lod_e226.py unimog hovercraft raumschiff` (vorhandener Meshoptimizer-Export).
2. `python -B tools/models/e236_work_finish.py` (nur Ausgabedateien, wiederholbar).
3. `python -B tools/models/e236_work_finish.py --check` und `python -B tools/models/lod_e226.py --check --audit unimog hovercraft raumschiff`.
4. Pro Ausgabedatei: `python -B art/pruefen.py assets/models/e226/<name>_lod<N>.glb 0.00001`. Durchgeführt: alle neun Dateien ohne Befund unter 0,01 mm; im abgetasteten Lenkwinkelbereich keine Reifenkollisionen. Das prüft nicht jede denkbare Kollision.
5. `rustfmt --edition 2024 --check src/models/work.rs src/fx/machines.rs src/fx/speed.rs`; `git diff --check`.

## Vorher / nachher

- Arbeits-Lkw: Radmitten X ±1,22 / Y 0,70 / Z ±1,55. Vorher überschrieben die visuellen Federbeine die neue Achshöhe mit 0,62; Radumdrehungen und die Spur lagen ebenfalls auf alten Art-Maßen. Jetzt entspricht das sichtbare Fahrwerk den neuen Radankern. Der Simulationskontakt verwendet nach wie vor die Werte des Kernteams (0,62 / ±1,29); kein heimliches Balancing. Nach generischer Vereinfachung lag die Reifenunterseite im Fernmodell in Ruhe bei +80 mm. Das neue Fernband fasst Profilklötze und Karkasse in 16 Umfangssegmente zusammen. Gemessen: Y nahe/mittel −3,6 mm, fern 0 mm (Neutralstellung); maximaler geometrischer Rundlauffehler des 16-Ecks 13,5 mm im Fernmodell. Originalfelgen und Naben bleiben erhalten.
- Hovercraft: In der Mitte des hinteren Schutzgitters treffen acht Speichen mit geschlossenen Stirnflächen aufeinander. Gegenläufige, innere Deckelflächen in derselben Position gezielt paarweise entfernt: 32 / 16 / 16 Flächen. Audit vorher 16 / 8 / 8 überlagerte Dreiecke; nachher 0 / 0 / 0. Außenflächen, Speichenenden am Rand und Propeller bleiben erhalten. Schürze endet bei Y −0,39, auf ebenem Grund mit 0,50 m Schwebehöhe ca. 11 cm Luft.
- Statusanzeigen: Oberflächen in allen neun GLBs vertikal abgetastet, einschließlich der Balkenbreite. Basen liegen knapp im Dach statt in der Kabine, im Tank oder frei über der Dachhaut. Neue (Y,Z): Lkw (2,987; −0,85), Hovercraft (2,553; −2,16), Schiff (3,625; 0). Die drei Schiffsanzeigen liegen nun vor den Plasmatanks. Unterseite des Lkw-Dachs variiert hier nach LOD geringfügig; die Basis steckt maximal ca. 3,5 cm in der tatsächlich abgetasteten Außenhaut.
- Cockpit: Die markierten Kamera-/Steuerpunkte folgen dem sichtbaren GLB. Helfer-/Fahrersitzanker: Lkw (−0,52;1,85;−1,50), Hovercraft (−0,60;1,46;−1,80), Schiff (−0,65;2,25;−5,20); zweite sichtbare Schiffs-Sitzschale ist nicht der Helferanker. Absprache Transport: Cessna-Helferanker vor dem Laden auf X −0,32 statt −0,12, sichtbare Abgasquelle an den authored Rohrmund (−0,20;0,69;−1,90) statt 24 cm darüber. Kamerapose wird nicht im Code ersetzt.

## Übergabe

Technisch verbleiben im geometrischen Topologie-Audit bei 8 mm Abstand 1/4/35, 1/9/26 und 1/1/18 getrennte Boxgruppen. Das sind Indikatoren (auch gewollte Öffnungen, gelöschte Kleinteile oder Gehäusespalte); keine Behauptung, alle Teile säßen im gerenderten Spiel sichtbar perfekt. Keine exakt überlagerten Dreiecke in allen neun Stufen. Die normale Material-/Windingprüfung jeder behaltenen Fläche ist grün; die zusätzliche Kantenstatistik meldet beim Schiff schon im Original 20 mögliche Kantenorientierungsfehler, im Fern-LOD 28 (Lkw/Hovercraft fern je 16). Zentral bitte die echte Bevy-Sicht mit bewegten Rädern, Propeller, ausgefahrenen Düsen und kippenden Triebwerken sowie die Übergänge bewerten. Der Paketautor hat keinen zusätzlichen GPU-Lauf gestartet.
