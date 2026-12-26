# Jetpack – Kunstobjekt für Lunex

Originales, absichtlich nichtfunktionsfähiges Requisit, erstellt aus der
vorhandenen Winteranzug-Silhouette (siehe ../player/bevy_contact.jpg) und dem
Bild eines eng am Körper sitzenden Tourenrucksacks. Gepolsterter Rücken,
breite Auflagen und Schulterriemen folgen der vorhandenen Rückenplatte;
der farbige Seitenträger sitzt hinter den beweglichen Ärmeln. Die abstrakten
Leuchtkörper sind massive, dekorative Spielformen, keine technischen Geräte.

Generator: `python -B tools/make_jetpack.py`. Keine Fremdassets, CC0-1.0,
soweit eigene Rechte bestehen. GLB: Spielmeter, +Y oben, -Z vorwärts,
Ursprung mittig am bestehenden Rucksack. `JetpackMount` sitzt als Kind
am Avatar; `Joint_Nozzle_R/L` und `Nozzle_R/L`/`Effect_R/L` sind
reine Darstellungsanker, durch die importierte Form und Leuchte gemeinsam
bewegt werden. Egokamera hat keinen Rücken- oder Düsenmesh.

2336 Dreiecke, 37 benannte Knoten; der bestehende ModelRegistry lädt und
teilt eine Szene für Host/Gast. Der sichtbare Fallback wird beim Import
atomar ersetzt. `src/fx/jetpack.rs` verwendet dieselben dekorativen
Drehpunkte, kleine gepoolte Reifwolken nur bei tatsächlich bestätigtem
Schub nahe Eis und nie auf einem Stationsdeck.

Hörquellen: `assets/audio/generate_jetpack_sfx.py` reproduziert drei
originäre nichtmusikalische PCM-Mono-WAVs für Start, Schub und Abkühlung
(48 kHz). Sie laufen im bestehenden Tools-Bus aus replizierter Leistung
und Zündzähler, mit eindeutiger Spielerquelle und explizitem Stop.

Vorprüfung am exportierten Modell: [CPU-Übersicht](jetpack_overview.png) und [CPU-Detail](jetpack_detail.png), keine Bevy-Aufnahme.

Abnahme bleibt offen bis zur tatsächlichen GPU-Spielprobe aus Ego-/Partner-
perspektive, inklusive Start, Auslaufen, Landung und Ton. Einzelasset- oder
Regressionsprüfung ersetzt diese Sicht-/Hörprobe nicht.
