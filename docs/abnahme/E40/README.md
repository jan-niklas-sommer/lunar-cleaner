# E40: Import- und Bewegungsprobe

Die isolierte Beispielszene verwendet die echte `RegistryPlugin`-Implementierung, Bevy mit den im Spiel gepinnten Abhängigkeiten sowie unveränderte GLBs aus dem Spiel. Die lokale `MainCamera`-Markierung liefert ausschließlich die Entfernung für die LOD-Auswahl. Die Beweiskamera steht fest; sie bewegt den Testfahrer nicht. Kein Anschluss an produktive Kamera, Fahrzeuglogik, Simulation oder Netzwerk.

## Wiederholen

Ab Repository-Wurzel:

```powershell
python docs/abnahme/E40/check_glb.py
cargo test --locked --offline --example studio_e40 -j4 registry::tests
cargo run --locked --offline --example studio_e40 -j4 -- C:\Temp\e40-neuer-ordner
```

Der letzte Pfad darf nicht existieren, sein Elternverzeichnis muss existieren. Genau **eine absichtlich fehlende** GLB (`__E40_deliberately_absent__.glb`) erzeugt den erwarteten AssetServer-Fehler. Andere Fehler nicht als Teil des Tests akzeptieren. Die Wiedergabe sucht in der geladenen Originalanimation in Schritten von 1/30 s; der bewegliche Knoten wird **nicht** vom Beispiel rotiert. Drei Belegbilder zeigen −25°, 0° und +25° aus derselben Kamera. Eine fehlende Animation oder ein falscher Drehpunkt lässt den Prüflauf scheitern.

## Was die isolierte Probe misst

- Referenz, zweite Instanz, Sitz, Geländewagen mit eigenständigem LOD, fehlendes Basismodell und fehlendes LOD. Direkte Fallbacks sind echte Meshes. Es wird in jedem Frame die Zahl tatsächlich hierarchisch sichtbarer Darstellungsgruppen gezählt, nicht nur der Ready-Marker.
- Beim Wechsel bleiben Spielzustands-Sentinel und Root-Position konstant. Die zwei Instanzen vergleichen *alle* Mesh-/Material-Handlepaare; beim Fahrzeug werden die benannten Anker relativ zum Spielobjekt für Nah- und Fernmodell verglichen, inklusive identischer realer Handles bei Rückkehr zum Nahmodell.
- `check_glb.py` liest die exportierten binären Vertex- und Animationsdaten direkt. Es prüft die volle Bewegungsbahn für zwei konkrete sichtbare Fugen: Schale ↔ Gabel/Lagerring und Bolzen ↔ polygonale Lagerring-Bohrung. Das ist keine Aussage über beliebige Spielassets oder nicht sichtbare Innenflächen.

## Quellen / konkrete Übergabe

`assets/models/registry/README.md` und `assets/models/transport/README.md` enthalten Herkunft und Nutzungsbedingungen der unveränderten Originale. Keine zusätzlichen Assets oder Drittanbieter-Credits.

**An Claude:** Die aktuelle Transport-README nennt für den Geländewagensitz (−0,44; 1,26; −0,45) m, die Knoten `Seat_Driver` und `Seat_Helper` in `models/transport/g_klasse.glb` und `g_klasse_lod.glb` enthalten jeweils **(−0,34; 1,26; −0,25) m**, bezogen auf den `Ground`-Root bei Identitätstransform. Nah- und Fernexport sind hier konsistent; die zwei Namen für denselben Sitz sind laut Modellvertrag gewollt. Bitte Dokumentation oder Ursprung mit Modellautor und produktivem Sitzabgleich klären; keine Modellkorrektur durch das Prüfpaket.

## Ergebnis auf Branch-Basis 5134c6a, 27.12.2026

**Isolierte Bevy-Prüfung bestanden, keine produktive Spielabnahme.** Windows 11 / GeForce RTX 5080, Vulkan / Bevy 0.20.1. Die drei Registry-Regressionen liefen grün. In der nativen Probe waren alle sechs Slots im ersten Frame im Fallback, die Referenz, der Sitz und der Nahwagen wechselten im zweiten Frame. Der fehlende Basispfad blieb durchgehend im Blockout, der separate Slot mit fehlendem LOD zeigte stattdessen sein echtes Nahmodell. Der normale Fahrzeugswitch lag bei Frame 31 (fern) und Frame 33 (nah). In **150** geprüften Frames hatte jeder Slot genau eine hierarchisch sichtbare Mesh-Gruppe, keine Lücke oder doppelte Gruppe. Beide separat importierten Referenzen hatten über alle **18** Mesh-/Materialpaare identische Asset-Handles. Das ist eine ECS-/Render-Sichtbarkeitsprüfung, keine bildbasierte Messung einzelner Pixel am Fahrzeug.

**Bewegung:** Alle 121 Bevy-Zeitpunkte von 0 bis 4 Sekunden in 1/30-s-Schritten folgten der tatsächlichen exportierten Animation. Abgebildet sind [unterer Anschlag, 1 s](frames/reference-030.png), [Mitte, 2 s](frames/reference-060.png), [oberer Anschlag, 3 s](frames/reference-090.png). Der Sitzanker lag in der Sitzreferenz stabil bei Y=0,68 m. Der Nozzle-Auslass hatte Y=0,4445 / 0,6600 / 0,8755 m; der Lagerpunkt blieb durchlaufend bei (0; 0,66; −0,31) m. Bei direkter Bildsicht unterscheiden sich die drei Stellungen deutlich: die fixen Lagerböcke und die Basis bewegen sich nicht; der Körper bleibt sichtbar an der Achse, am unteren Anschlag bleibt Abstand zur Basis. Keine sichtbare Durchdringung an den beobachteten außenliegenden Flächen.

**Geometrie:** Original-GLB direkt geprüft. Seitlicher Spielraum mindestens 7,00 mm, Bolzen im polygonalen Ring rechnerisch mindestens 2,64 mm radial. Alle drei äußeren bewegten Meshes gegen alle 14 festen Meshes: 201 Stellungen im Bereich ±25°, konservativ auf die Zwischenwinkel erweitert mindestens **5,861 mm**. Fester Lagerkörper und eingefasster Bolzen sind konstruktiv getrennt behandelt.

**Grenze / Übergabe:** Kein Wechsel an produktivem Gameplay, keine Ausfahrt im laufenden Spiel und kein direkter Ingame-Kameratest. Das Kernteam behält die produktive Abnahme mit der echten Fallback-Geometrie. Die Prüffigur verwendet zum Erkennen der Fallbackphase absichtlich eine unterscheidbare Geometrie, nicht eine Kopie des Fertigmodells. Migration der Beispielszene in das Spiel ist nicht erforderlich. Der Vulkan-Loader meldete vor der erfolgreichen Initialisierung eine lokal fehlende Manifestdatei des EOS-Overlays; die tatsächliche Rendererinitialisierung und alle drei Screenshots waren erfolgreich. Die absichtlich fehlende GLB war der einzige fehlende Spiel-Assetpfad.
