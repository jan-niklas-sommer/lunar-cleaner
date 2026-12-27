# E174 — Abnahme geschützter LOD-Kandidaten

Ausgangsstand `745a74f` + E174-Werkzeuge; Blender 5.2.0 LTS (fbe6228777e7), Bevy 0.20.1, tatsächliche Windows/Vulkan-GPU. Keine produktive Registrierung, kein Aufruf von main.rs, keine Änderung an Spielphysik oder Spielbalancing.

## Zugelassene tatsächliche Modelle und Kosten

| Original / Variante | Dreiecke | Mesh-Payload (Bytes) | Schwellwerte runter / hoch (projizierte Pixel) |
|---|---:|---:|---:|
| G-Klasse Original | 32.504 | 1.783.008 | – |
| LOD1 | 27.888 (−14,2 %) | 1.719.912 (−3,5 %) | 180 / 225 |
| LOD2 | 24.651 (−24,2 %) | 1.482.978 (−16,8 %) | 65 / 81,25 |
| pine_b Original | 2.716 | 110.544 | – |
| LOD1 | 2.210 (−18,6 %) | 85.764 (−22,4 %) | 170 / 212,5 |
| Speicher Original | 1.532 | 133.008 | – |
| LOD1 | 1.424 (−7,0 %) | 118.584 (−10,8 %) | 170 / 212,5 |
| LOD2 | 1.334 (−12,9 %) | 113.148 (−14,9 %) | 65 / 81,25 |

[Vehicle Kosten/Entscheidungen](vehicle-lod.json) · [Tree](tree-lod.json) · [Machine](machine-lod.json). Diese Werte sind echte GLB-/Accessor-Daten, keine geschätzten Polygonquoten und **kein** Nachweis gemessenen GPU-Speicher-, FPS- oder Drawcall-Gewinns. Die Grafik- und Physikregistrierung bleibt Kernteamarbeit.

E167-Manifeste für die tatsächlich geschriebene Geometrie, E173-Lint, Vergleich der lokalen/Welt-Anschlüsse zu Original, ursprüngliche Bildbyte-Hashes und Materialparameter, geschützte Primitive sowie 7 CPU-Silhouettenansichten geprüft. Fahrzeug und Maschine kleinstes geometrisches Masken-IoU 1,000 (384px-Probe); Baum 0,99643. Der gesamte Kronen-/Nadelprimitive des Baums ist **werteidentisch** (inkl. Indizes, UVs/Normalen/Tangenten). An der vereinfachten Rinde alle **326 originalen UV-Rand-/Nahtkanten exakt erhalten**, 0 geänderte Kanten; symmetrischer gesampelter Oberflächenmaximalfehler 0,00855 m. UV-Abweichung p95 etwa 0,00408, Maximalwert 2,218 bei mehrdeutiger Naht-/Überlagerungs-Nächstepunktsuche: letzterer ist nicht verschwiegen; Fehlerverteilung, gleiche Nahtkante, erhaltene originale Attribute und tatsächliche native Ansicht sind entscheidend. Es wird keine exakte mathematische Flächen-/UV-Hausdorff-Garantie behauptet.

### Ausgeschlossen

- Fahrzeug-Rahmenkandidaten (bis 0,35035 m Oberflächenfehler) hart verworfen; aggressiver Stahlkandidat (0,05918 m) nicht übernommen. Räder, Lenkung, alle Bodenkontaktpunkte des Schutzbereichs, Anker und das eigentliche Glas-/Kabinentrim bleiben exakt.
- Früher Medium-Fahrzeugversuch sparte Dreiecke, vergrößerte aber die Geometriepuffer durch neu gebildete Normalen-/Indexdaten; nicht freigegeben. Umgestellt auf passende 16-Bit-Indizes nur für neue Teilgeometrie und Kostenprüfung erneut durchgeführt.
- Aggressiver Baumkandidat mit 0,06307 m Oberflächenfehler verworfen; keine zweite Baumstufe mit erzwingbarer Quote. Speicher: nur statische kleine Instrument-/Einlegegeometrie reduziert, tragende Teile und Steckbuchsen nicht verändert.
- Keine schlechten/rejected GLBs im Studio-Paket, kein bestehendes Hand-LOD angetastet.

## Native Probe

**Wirkliche native Renderfahrt** mit projizierter Größensteuerung, sichtbaren, vorher je Stufe 110 Frames stabil aufgewärmten Modellen, ein identischer Nahvergleich je Stufe. R1 wurde vorzeitig aufgenommen: zuerst im Fahrerfenster fehlte noch transparente Pipeline, Baum/Maschine waren zeitweise nur als Schatten sichtbar. Nicht abgenommen. R2 zeigt die tatsächlichen vollständigen Szenen in allen Meilensteinen und der Fahrt. Für Fahrzeug Original-Host-Seated-GLB (SHA256 `decb33674d5a3e8c06c63980be8152fec3321489d639cd3ffa1142e2851a6013`) an der importierten Sitzankermatrix sichtbar; während beider Richtungen und aller Stufen **0,0 gemessene Matrixabweichung** im echten Bevy-Import. Schutz des Wurzelbezugs, kein künstlicher Fahrerplatz-/Posewechsel. Die Probe nutzt die originale starre Sitzpose, keine neue produktive Hand-IK oder Fahrwerksanimation.

| Modell | Natives Stufenbild (gleiche Kamera) | Echte Kamerafahrt als Bildfolge | Animierte Prüfvorschau |
|---|---|---|---|
| G-Klasse inkl. sitzendem Spieler | [Full/LOD1/LOD2](vehicle-comparison.webp) | [Alle Samples](vehicle-sweep-strip.webp) | [Bewegung](vehicle-motion.webp) |
| Nadelbaum | [Full/LOD1](tree-comparison.webp) | [Alle Samples](tree-sweep-strip.webp) | [Bewegung](tree-motion.webp) |
| Speicher | [Full/LOD1/LOD2](machine-comparison.webp) | [Alle Samples](machine-sweep-strip.webp) | [Bewegung](machine-motion.webp) |

Nativ je 900×620. Stufenvergleich stapelt die Originalpixel nur nebeneinander; die animierten WebPs zeigen erfasste Samples des tatsächlichen Kamerapfads (50 ms je logischem Schritt, bei 720px Breite), keine Bildinterpolation oder konstante 30-fps-Aufnahme. Alle Vergleichsbilder und Sweep-Bildfolgen visuell überprüft: kein sichtbarer Verlust des Nadelbaums, der Reifen, der Steckbuchsen, keine sichtbaren sprunghaften Sitzpositionen; Hysterese hält niedrigere Stufen beim Hereinfahren bis zum höheren Rückschwellwert (keine erzwungene Blind-Umschaltung). Native 4/2/4 tatsächliche Stufenwechsel (auswärts/einwärts), 36/34/35 Bilddateien einschließlich der Vergleiche. [Native Log-Belege](native-log.txt), [EXE-/Rohbild-/Stufen-Hashes](native-proof.json), EXE-SHA256 `ed912fca84a003e8d4466561aedfa9739a2169849c7fdfdc254a7bbe35bbac14`. Renderprüfung ist eine kontrollierte Sichtprobe, nicht gemeinsamer Online-Spieltest oder Prüfung aller denkbaren animierten Fahrzeugbewegungen.

## Echter Regressionstest und Studio-Paket

3/3 Python-Prüfungen (lossless Repack/16bit-Index, Maskenschwelle, UV-/Kontaktgates) und 2/2 Rust-Hysterese-Tests. Besonders hartes Gegenbeispiel: vom echten günstigeren Fahrzeug-LOD (27.888 Dreiecke) separater Testableger, `Joint_Chassis` um 0,10 m verschoben. `Seat_Driver` heißt weiterhin gleich, seine **lokale Transform ist unverändert**, das eigene E167-Manifest wurde korrekt aus dem kaputten GLB erzeugt. Eigener E173-Check ist deshalb grün; E174s **Vergleich zur unveränderten Originalmodellwurzel** lehnt zwölf verschobene Anschlüsse ab, darunter Sitzanker x=-0,34→-0,24 m. [Abgelehnter eigener Manifestvertrag](bad-parent-manifest.json) · [Befund](bad-parent-REJECTED.json). Erneut auf Kopie des **endgültigen kuratierten** GLB-Pakets bestanden: [finaler Paketregressionsbeleg](final-package-regression.json).

[**Konsumierbarer Studio-Katalog**](../../../assets/studio/e174/catalog.json): fünf nativ abgenommene, direkt ladbare reduzierte Modelle plus nur benötigte gemeinsame, byteidentische Texturdateien, ursprüngliche LOD0-GLBs bewusst nicht dupliziert. Alle relativen URLs zeigen in das Asset-Wurzelverzeichnis; ursprüngliche Quelle mit Pfad + SHA im jeweiligen Manifest. [E173-Paket-Lint](package-lint.json): 5/5, keine Anker- oder Materialvertragsabweichung zu aktuellen unveränderten Original-Assets. Gesamtpaket etwa 5,57 MB vor Repo-Kompression.

Finaler Generator R3 mit strengem UV-Nahtkantenvergleich erzeugte **sämtliche akzeptierten GLBs SHA-256-byteidentisch** zu den in der R2-Nativprobe gezeigten Dateien. [Quellen-/Wiederholungsintegrität](source-integrity.json): 1.212 Original-Assetdateien SHA256 vor/nach unverändert, inklusive vorhandener Hand-LODs. Rohartefakte außerhalb des Repositories (`proof-e174-r2/r3`, `proof-e174-native-r2` unter lokalem Grafik-Belegordner); neue Studio-GLBs byteidentisch, keine persönlichen Saves und keine Rohvideos.

Repro, Schnittstelle und Einschränkungen: [Werkzeug-README](../../../tools/studio/lod/README.md).