# E154 – lokale Oberflächenspuren

Eigene, editierbare Eisplanet-Assets. Keine fremden Texturen oder Modelle. Die Nutzungs- und Maskenparameter sind bewusst von Geometrie, Basis-Trim-Sheet und Spielwerten getrennt.

## Quelldateien und Export

- `e154_surface_wear.py` erzeugt die deterministische 512 × 512 Maske (`seed=154197`), zehn gefilterte RGBA8-Mipstufen bis 1 × 1, Kanalvorschau und Messbericht mit Hashes. Python + NumPy 2.5.2 + Pillow 12.3.0 (verifizierte Authoring-Versionen), `python e154_surface_wear.py --check` kontrolliert die gespeicherten Dateien bytegenau; `python e154_surface_wear.py` regeneriert sie. Keine Downloads.
- `wear-mask.png` ist ein **lineares, kanalkodiertes** Bearbeitungsbild; Alpha ist eine Datenmaske, **keine Transparenz**. In Blender `Non-Color` und `CHANNEL_PACKED` verwenden. `wear-mask-channels.png` zeigt alle vier Kanäle als separat lesbare Graustufen.
- `wear-mask-mips.rgba8` ist das produktive, lineare 1.398.100-Byte-Paket. Die Reihenfolge ist mip 0 bis 9, RGBA8 verschachtelt, jeweils zeilenweise. Kein sRGB, keine Alpha-Prämultiplikation, U/V wiederholt, linear/trilinear gefiltert, anisotrop begrenzt. Anders als bei den E150-Trim-Sheets gibt es **keine** Bandgrenzen (hier vollflächig periodisch); den gestutzten Trim-Mip-Generator deshalb nicht anwenden.
- `e154_wear_preview.py` erzeugt mit Blender/Cycles auf der CPU einen **Offline-Materialbeleg**, keine angebliche Spielaufnahme. `blender -b --factory-startup -t 2 -P assets/materials/trims/wear/e154_wear_preview.py` erzeugt `docs/review/e154/wear-pbr-witness.png`. Der endgültige Nachweis erfolgt im laufenden Spiel.

| Kanal | Materialsignal | Behandlung |
|---|---|---|
| R | feine, auslaufende Kratzer | Substratfarbe/Rauigkeit, sparsamer Auftrag |
| G | gestaffelte unregelmäßige Lackabplatzer | freiliegendes Metall, kein vollflächiger Schmutz |
| B | unregelmäßig gerichtetes Ruß-/Schmutzfeld | nachweislich genutzte Heizflächen: dunkler, matter Ruß; schwacher statischer Staub auf autorisierter Außenlackierung |
| A | Frostinseln mit feinem kristallinem Rand bzw. vereinzelten Kondensattropfen | Frost hell/rau nur auf echten Außenoberseiten, Kondensat lokal dunkler und glatter |

## Echte Flächen statt globaler Heuristik

Das Runtime-Material verlängert vorhandene StandardMaterial-Werte, übernimmt deren Originaltexturen und verwendet einen einzigen gemeinsam genutzten Maskensampler; keine zusätzliche Decal-Geometrie. Zustände werden pro realem Besitzer geführt und in vier Bytes eines eigenen MeshTag übergeben (Frost, Hitze, Ruß, Nässe), nicht als ständig neu erzeugte Materialkopien. Nur ausdrücklich markierte, echte Oberflächen erhalten autorisierte Bytes. E154 ändert keine Gameplay-Daten.

- Fahrzeuge: Nur `Vehicle Exterior Paint … / FrostTop` besitzt Frostberechtigung. Das Autorenwerkzeug teilt nachweislich die entsprechenden **Außen-Dreiecke** ohne neue Geometrie; LODs identisch semantisiert. Übriger Außenlack und die definierten außen liegenden Blechkanten erhalten nur dezente Gebrauchsspuren. Kein Innenraum, Sitz, Fahrer, Instrument, Glas, Licht oder Gummi.
- Station: ausschließlich der explizit markierte `Hangar / RoofExterior`-Batch, der nur obere Außenflächen enthält. Innenhimmel und Dachunterseite bleiben unverändert.
- Werkzeug: exakt `E154_SootExterior_*` für Ruß; `E154_HeatFinish` nur an tatsächlich markiertem Austritt `FrontTrim`, `ArtRail_*`, `ArtCap` mit lokaler enger axiale Maske (kein komplett glühendes Gehäuse). Der vorhandene Brenner verwendet nur `HeatGlyphTrim`/`RetainingFerrule`. Optische Zier- und Leuchtelemente bleiben in ihrem E151-System: Beide Systeme lesen dieselbe tatsächliche, volumenkorrekte sichtbare Flamme. Der `Module top collar` des Roboters ist bewusst **keine** Glutmündung; nur `Heat module` mit `E154_SootExterior_*` erhält nutzungsabhängigen Ruß.
- Leitung: `E154_CondensationOuter` am tatsächlich vom Gasdurchfluss betroffenen Rohrmantel/Anschluss. Keine Nähe-Heuristik, keine erfundenen Transferdaten.

Der Shader nutzt lokale Objektkoordinaten, die Längen der Mesh-Transformationsachsen für gleichmäßige physische Korngröße auch bei unterschiedlich langen Rohren, die tatsächlichen geometrischen Normalen und bei Frost die stabile XZ-Projektion über Modell/LOD hinweg. Bevy-PBR-Normal-, ORM- und Lichtauswertung bleiben erhalten. Die Maske wird nicht als statischer Schnee auf der ganzen Welt projiziert.
