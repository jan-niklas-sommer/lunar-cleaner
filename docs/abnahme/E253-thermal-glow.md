# E253 - tatsaechliche Glut der vorhandenen Originalmaterialien

Quellstand, keine Compiler-, Sicht-, GPU- oder Audioabnahme. Ausschliesslich
der bestehende lokale, direkte E253/E263-Waermepraesentationsowner liefert
`GlobalHeatLighting::glow` nach `HeatLightingPresent`. Keine zweite Uhr, kein
neues Licht, keine neue Treffer-/Schmelz-/Auszahlungslogik, kein Ersatzmodell.

Die Original-GLB-JSON-Header zeigen exakt diese eine vorhandene warme
Material-Primitive pro tatsaechlichem E226-Modell:

| Werkzeug | Material | Meshprimitive | Bevy 0.20.1 Standard-Label |
|---|---|---|---|
| flammenwerfer | Glow (12) | Mesh0/Primitive13 | Material12/std |
| grosser_flammenwerfer | Glow (13) | Mesh0/Primitive13 | Material13/std |
| lava_gun | Lava (8) | Mesh0/Primitive9 | Material8/std |

Die GLB-Materialnamen, der originale Meshname `Ground`, die genaue lokale
Assetquelle/Labels und die vorhandenen linearen Emissionsfaktoren werden
am geladenen tatsaechlichen StandardMaterial/Mesh geprueft. Die drei
Originale haben keine Emissionstextur; die Materialgrenze ist ihre Maske.
Der gepinnte `bevy_pbr-0.20.1/src/gltf.rs`-Importer schreibt `/std`, nicht
nur `MaterialN`. Andere Materialien (Fuel, Status, Plasma), Handschuhe,
andere Modelle, konfigurierte verzogerte Effekte und Gast bleiben unveraendert.

Nur der tatsaechlich aktuelle lokale Solo/Host-Mount mit gleichem E253-Owner,
Frame, Profil, ausgeruestetem Katalog, sichtbarer importierter Root und genau
einer Original-Primitive bekommt eine wiederverwendbare, private Kopie des
bestehenden Materials (maximal drei, eine je Material). In-place aendert sich
nur ihre Emission auf Basis des bestaetigten geglaetteten Gluehwerts/Tints;
keine pro-Frame/Partikel neu angelegten Assets. Kein neues Shaderlayout oder
Meshtag. Die Originalmaterialien bleiben unangetastet. Ungueltige/fehlende
Originale, anderer Mount/Welt, fehlender Owner oder verdeckte Szene restaurieren
ausschliesslich den eigenen Materialhandle. Tatsaechliche Aenderung des
Originalmaterials wird erkannt und auf derselben Variante uebernommen, falls
die exakten Originalmaske/-faktoren noch stimmen. Bei unbekannter Geometrie
keine fremde Materialzuweisung. Kalter Grundzustand ist die vorhandene gepruefte
Materialmaske mit schwacher Emission, Rot/Orange/Heiss folgt nur dem vorhandenen
E253-Farbverlauf. Originale Authorfarben bleiben Grundlage; Zielwerte sind erst
im nativen Bild zu beurteilen.

Einbau ausschliesslich als privates `forest_session_thermal_glow`-Kindmodul in
`forest_session_visuals.rs` mit `install(app)`. Der bestehende echte Mount-Root
wird aus dem vorhandenen Pool gelesen, nicht aus einer Namenssuche erraten.
Nichts fuer den historischen Testfield-Besitzer oder unbekannte V9-Remote-
Mounts installiert. Event-/Materialzahl, kalter Start -> echte vorhandene
Direktaktivierung -> Release/Auskuehlung -> Wechsel, fehlender aktueller
Mount/Scene, Fokus/Settings, Original-PBR-Texturen, HDR-Bloom und Nacht/Tag
auf dem Kollegenrechner in der gebuendelten E250/E253/E263-Abnahme ansehen.
Keine neue geometrische oder akustische Arbeit in dieser Runde.

Normalwelt-HD-Quellnachkorrektur: Die aktuell tatsaechliche Fieldbook-Sichtentscheidung
(NativeBookVisibilityReady) wird zusaetzlich zum vorhandenen HeatLightingPresent
abgewartet. Bei ausgewaehlter Normalwelt entscheidet der bereits berechnete
normal_foot_is_current-Stempel mit aktueller Bank, Welt/Frame/Stream und HD-Kollision.
Kein zweiter Kollisionssweep, kein zusaetzlicher Heat-Owner. Bei verlorener
aktueller Freigabe detacht synchronize die eigene alte Glut-StandardMaterialbindung
im selben PostUpdate vor AssetEventSystems / CheckVisibility; Original bleibt
erhalten. Bestehende Nicht-Fieldbook-Schedule bleibt unveraendert. Keine neue
Compiler-, Sicht- oder GPU-Abnahme.