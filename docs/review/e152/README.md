# E152 – Fahrzeug-Trim und Cockpit

**Ausgangsstand:** 43872f2 (enthält die vollständige Cockpit- und
Instrumentrevision 41491c5). E152 verändert ausschließlich explizit
zugeordnete Materialflächen in den zehn vorhandenen Fahrzeug-GLBs. Keine
Änderung an Sitzen, Instrumenten, Scheiben, Federung, Rädern,
Drehgelenken, Ground-/Camera-Ankern oder Spielwerten.
[Quellen, Materialvertrag und Reproduktion](../../../assets/materials/trims/vehicles/README.md).

## Geometrie- und Exportprüfung

`python tools/models/check_vehicle_trims.py --baseline 43872f2`:
Vergleich jedes orientierten Dreiecks samt Normalen und aller Knoten/
Ankertransformationen, auch der fünf realen LOD-Geometrien. Alte
Materialdefinitionen sind unverändert; die gezielt neu gruppierten
UV-Flächen enthalten endliche UVs innerhalb je eines Registers,
normierte Tangenten, korrektes Vorzeichen und nichtdegenerierte
UV-Dreiecke. Alle 10 GLBs bestanden.

`python tools/models/validate_vehicle_models.py`: 5/5 Fahrzeuge und LODs
bestanden auch die bisherigen Sitz-/Rückenpaket-, Griff-, Radhüllkurven-,
Rotorfreigang-, Teleskop- und Cockpitprüfungen. Vorhandene Spielwerte und
Bewegungsbereiche bleiben gleich, keine neu hinzugefügten coplanaren
Bildaufkleber.

| Fahrzeug | Alte und neue Dreiecke (full / LOD) | Neu UV-belegte Dreiecke (full / LOD) |
|---|---:|---:|
| Geländewagen | 32 504 / 10 572 | 582 / 438 |
| Hochdecker | 12 660 / 4 472 | 192 / 128 |
| Geräteträger | 32 740 / 10 020 | 598 / 454 |
| Hovercraft | 22 526 / 6 650 | 376 / 248 |
| Raumschiff | 20 948 / 8 796 | 212 / 180 |

Drei gemeinsame 512²-PBR-Texturen: 63 703 B PNG-Nutzdateien.
4 190 208 B berechnete gemeinsame 5-Mip RGBA8 GPU-Texelnutzdaten
(nicht pro Fahrzeug, nicht pro Instanz); kein Treiber-/Objektoverhead
eingerechnet. Materialtrennung erzeugt zusätzliche Mesh-Primitiven
für die notwendigen echten Finish-Semantiken, aber keine neuen
geometrischen Dreiecke oder decal draw passes.

## Vorher-/Nachher-Methode

Der Vorherstand wurde aus dem unveränderten Git-Assetbaum 43872f2
isoliert archiviert. Für den echten Spielvergleich gleicher
E153-R1-Engine, gleiche E153-Stationsmaps in beiden isolierten
Assetsets, restlicher SHA256-Dateibaum identisch. Nur 10 Fahrzeug-GLBs
und die neuen E152-Trimmaps/Quelltexte unterscheiden sich. Keine
Änderungen in fremden Worktrees. Die E153-R1-Spiel-EXE enthält
den E150-Mip-Loader und Core-Cockpitfix 41491c5; bekannte SHA256
`32A37409B86218406CB98A2B1F80485C13E645C075611905B72C7F0E1B425CFA`.

Der separate kontrollierte Bevy-Prüflauf verwendet dieselben
GLB-Materialien, GPU-Shader und E150-Mip-Funktion. Er hat zwei
Lichtzustände (Tag/Nacht), echte Camera-Ankerperspektive, identischen
Bildausschnitt vor/nach, fünf native Sweep-Samples in 4,5°-Schritten,
Lackwechsel nur auf expliziten Außenlack-Materialhandles und dieselbe
100/140-m-LOD-Vergleichsentfernung. Das ist ein isoliertes PBR-Review,
**kein** bereits implementierter Tag-/Nachtzyklus im normalen Spiel.

**UV-Revision nach Messung:** Starke Dehnung an der abgeschnittenen
halbkreisförmigen Radlaufkante (früher max. 23,25) und den zu breiten
EPDM-Streifen gefunden. U folgt jetzt der tatsächlich abgeflachten
Radlaufbogenlänge; V folgt der lokalen, in die UV-Ebene projizierten
Spaltbreite. Konische Fenster-Reveals berücksichtigen die Tangentialscherung
der beiden realen Kanten. Nach SVD-Prüfung aller zehn GLBs: maximale
Texeldichte-Verzerrung jeder tatsächlichen UV-Fläche < 1,40 (höchstens 1,35
gerundet); keine Ausreißer auf dünnen Fasen. Gesamtgröße zehn GLBs:
9,271,384 B → 9,522,812 B (2.71 % mehr).
Die Normalintensität ist im Quellatlas pro Band gebacken, da Bevy 0.20.1
das glTF-Feld normal_texture.scale noch nicht umsetzt. Stärker spiegelnde
Fensterrahmen und überprägtes Carbon der ersten nativen Probe wurden
daraufhin reduziert. Frühe, asynchron noch nicht vollständig gezeichnete
GPU-Bilder sind ausdrücklich kein Sichtnachweis.

## Endgültige native Abnahme

- [20 echte Spielansichten](gameplay.jpg): pro Familie vor/nach in
  Verfolgerkamera und Fahrerkabine, jeweils nach Kauf, tatsächlichem
  Einsteigen und Fahren in der isolierten Solo-Runde, Frame 320; echte
  Fahrzeug-ID, Geschwindigkeit und HUD belegen den Zustand. Alle fünf
  Fahrzeuge und ihre erhaltenen Instrumente waren tatsächlich sichtbar.
  Die Weltposition und Geschwindigkeit hängen von der realen verstrichenen
  Zeit der Spielsimulation ab; kein Performancevergleich aus diesen Bildern.
  Der kontrollierte A/B unten verwendet dagegen exakt dieselbe Kamera.
- Kontrollierte native Vergleiche bei Tag und simulierter Nacht:
  [G-Klasse](g_klasse-native.jpg), [Hochdecker](cessna-native.jpg),
  [Geräteträger](unimog-native.jpg), [Hovercraft](hovercraft-native.jpg),
  [Raumschiff](raumschiff-native.jpg). Vier echte Kamerapositionen pro
  Lichtzustand: unveränderter Fahrerkameraanker, schräge Front, Seitenansicht,
  tatsächliche 100/140-m-LOD-Vergleichsentfernung.
- Bewegte Perspektive als echte GPU-Bildfolge (6 Stichproben je Lichtzustand,
  4,5°-Kameraschritte):
  [G-Klasse](g_klasse-sweep.jpg), [Hochdecker](cessna-sweep.jpg),
  [Geräteträger](unimog-sweep.jpg), [Hovercraft](hovercraft-sweep.jpg),
  [Raumschiff](raumschiff-sweep.jpg). Kein sichtbarer Texturwandereffekt,
  kein auffälliges Grille-Moiré in den geprüften Stellungen. Die
  zurückhaltenden Materialdetails sitzen an den Bauteilkanten; keine neu
  überlagerten Flächen und keine neuen Geometriekollisionen.
- [Lackwechsel und LOD bei realer Vergleichsentfernung](lod-paint.jpg).
  Die beiden Fernspalten zeigen ausdrücklich 3× vergrößerte
  Nearest-Neighbor-Ausschnitte derselben Bildpunkte. Alle fünf
  Lackproben verändern nur 2 bzw. 3 explizit getaggte Materialhandles;
  23 bzw. 24 übrige bleiben unberührt (einschließlich Glas, Reifen,
  Dichtungen und Instrumente). Beabsichtigte alte Geometrievereinfachung
  (z. B. Radprofile, Rotorkäfig) zeigt das ergänzende
  [close-up von Full und LOD bei gleicher Kamera](lod-close.jpg).
  Am realen LOD-Hysteresezentrum keine neu sichtbare materialbedingte Naht;
  dies ist kein erneuter Test sämtlicher dynamischer Gameplay-LOD-Regeln.
- [Gekürzte Originalprotokolle der 20 Spiel- und 15 nativen Prüfläufe](native-game-log.txt).
  190 volle native GPU-Ausgabebilder im Testcache, 20 echte Spielbilder;
  nur kompakte Belege im Git. Vor jeder finalen Tag-Aufnahme
  128 aufeinanderfolgende Frames nach tatsächlich vorhandenen
  Textur-Handles und fünf Mip-Ebenen; 45 Frames vor Nacht/Lackwechsel.
  Alle zehn neu importierten GLBs und die zehn neuen Spiel-Szenen meldeten
  drei Texturen mit jeweils 512/256/128/64/32 px; kein Material- oder
  Asset-Ladefehler. Vulkan/RTX 5080, gleicher verifizierter Spiel-Build
  für vor/nach. Separates Audit-Executable `review_vehicle_trim.exe`,
  SHA256 `8D7AED41C3CCAC25217D4030344FC2A55364B314B689EA76E7DAC3A945BB2E16`.
- [Export-/UV-Protokoll](geometry-log.txt), [geprüfte Gelenk- und
  Sitzfreiräume](clearance-log.txt), [identischer Assetbaum und
  final geprüfte GLB-Hashes](snapshot-identity.txt).

Reproduktion: `cargo run --example review_vehicle_trim -- models/transport/g_klasse.glb <prefix> --paint`
in einem Checkout mit E152. Der opt-in Reviewer nutzt keine Spielstanddaten.
Das Skript `tools/review_vehicle_trim.ps1` startet vollständige,
isolierte A/B-Familienläufe im nativen Viewer bzw. im echten
`eisplanet --solo` und verhindert Überschreiben bereits erfasster
Nachweise. `tools/review_vehicle_trim_proof.py` ordnet ausschließlich
diese Originalaufnahmen zu beschrifteten JPEG-Kontaktbögen an.

**Abgrenzung:** Keine neue Tageszeit- oder Gameplay-Logik. Die in der
echten Solo-Spielszene vorhandene Sonnenorientierung kann einzelne dunkle
Cockpitdetails verdecken; der kontrollierte native Streiflichtvergleich
zeigt diese Materialdetails ohne das bestehende Beleuchtungssystem zu
verändern. Kein neuer Koop- oder realer Flugtest behauptet. E152
verändert keine Außenmaße, Bewegungspfade, Kollisions- oder
Fahrzeugparameter; die numerischen Modellprüfungen verwenden die
vollständige vorhandene authored Bewegungshülle.
