# E129 · Werkstattflügel – Cozy-Kandidaten

**Nur isolierte Original-Kandidaten.** Zwei wirklich gemessene Layoutvarianten
`workshop_left` und `workshop_right`, je drei geometrische LODs. Keine
Änderung an `assets/models/home_base`, Simulationslogik, UI, Collidern im
laufenden Spiel, Bestandsmodellen oder Zahlungsbereitschaft. Die native
E129-Abnahme bleibt separat offen.

## Konstruktion und Stil

Exakte Grundlage: `docs/abnahme/E129-E130-station-authoring.toml`, aus dem
kanonischen E81-Frame; Referenz für Material und Farbgebung die bestehenden
Cozy-Stations-Trim-Bilder (`docs/studio/cozy/trims-station/cozy-detail.jpg` und
`Station-Vergleich.jpg`). Keine fremden Texturen, Fontdateien oder Assets.
Ruhige cremefarbene Emaille-Dachkassetten mit echten schmalen Fugen, petrol
Trag- und Randprofilen, blaugrünen massiven Servicepaneelen und apricot
Markierungen. Warmes W01-Schild aus eigener Mesh-Geometrie. Vier
Verbindungsstützen stehen exakt auf vermessenen Fundamenten; die Rampenhaut
folgt der exportierten Steigung, ohne erhöhte Fahrbahnmarkierung. Keine
Wandattrappe in den offenen Fahr- und Fußwegen.

Der Lift ist als bündiger eigener Plattenkörper in einen echten sichtbaren
Deck-Ausschnitt eingebaut. Zwei hohle Zylinderhülsen und darin konzentrisch
bewegte Kolben: 17 mm radialer Spielraum, 205 mm verbleibende Führung bei
maximaler Hubhöhe. Reale runde Durchbrüche im sichtbaren Grubenboden.
Werkbank mit Schubladen und eingelegter Arbeitsfläche innerhalb des exakten
Werkbankkörpers. Der Garagenabschluss bildet eine leichte, unter die
Dachträger schwenkende, gegliederte Platte mit seitlich montierten Lagern,
Sicherheitskante und sichtbarem Servicehub. Die Tür läuft im neutralen
Importzustand vollständig aus dem Eingangsbereich zurück; der vordere
Träger liegt außerhalb des gesamten gemessenen autorisierten Schwenkraums.
Die beiden Arten von Bewegung sind in jedem GLB als glTF-Animationsclips
`Door_service_cycle` und `Lift_service_cycle` enthalten, die Darstellung
der Bewegung im echten Spiel ist noch nicht angebunden/geprüft. Der
Türdrehpunkt ist bewusst etwas einwärts vom exakten, unveränderten
`Door_Upper`-Empty; laut Importvertrag ist die neutrale Sichtgeometrie
entscheidend, nicht die vorgeschriebene Achsmatrix.

Der rechte/linke Flügel wird getrennt aus dem jeweiligen Original-TOML-
Eintrag gebaut. Keine negative Skalierung oder nachträgliche Spiegelung
der ganzen Szene. Alle 38 Empty-Marker und acht `COL_*`-Körper exakt
erhalten. `COL_*` sind echte geschlossene Dreieckskörper mit eigener
unsichtbarer Materialgruppe (Alpha 0); der echte Runtime-Importer blendet
diese Helfer aus. Zonen/Verkehrsraum sind nur Empty-Paare und keine
Collider. Der vollständige statische COL_Deck ist der bestehende
Runtime-Vertrag; sichtbarer Lift und Grubenboden ändern ihn nicht. Eingriff
in Bezahl-, Fahr- oder Kollisionslogik wäre deshalb eine eigene native
Abnahmeaufgabe.

## Reproduzieren und prüfen

```powershell
python -B art/infrastructure/workshop/build.py
python -B art/infrastructure/workshop/verify.py --preview
```

Der Generator verwendet ausschließlich die Python-Standardbibliothek und
`tools/model_art.py`. Der Prüfer liest die tatsächlich exportierten
GLB-Bytes unabhängig wieder ein, transformiert Meshvertices und überprüft
38 eindeutige Marker, acht geschlossene Collider (je 12 Dreiecke,
1-mm-Schweißkanten paarweise, alle acht Ecken, Schräge und Volumen),
geladene Meshindices, endliche/nicht degenerierte Dreiecke, neutrale
Tür-/Liftzustände, reale glTF-Animationskanäle und 37 geometrisch
abgetastete Stellungen pro Variante. Es prüft die bewegten Baugruppen auf
Abstand zu Posten, Werkbank, Dach, Trägern und Parkraum. Absichtlich
konzentrische Hydraulik, eingeschobene Achsen, Montageanschlüsse und
verkleidete Träger sind keine behaupteten vollständigen SAT-Freigaben.
Kein sichtbares doppelt deckungsgleiches Dreieck (die gemeinsame
Deck-/Rampennaht wurde entsprechend korrigiert). Ergebnis:
6/6 GLBs bestanden, maximaler gemessener Collider-Volumenfehler
0,000051671 m³, Markerpositionen exakt, 0-Fehler bei Doppel-Dreiecken.
Dreiecke je Layout (sichtbar, Collider extra 96):

| LOD | sichtbare Dreiecke |
|---|---:|
| 0 | 10.532 |
| 1 | 5.252 |
| 2 | 2.948 |

LOD-Reduktion durch Entfernung sehr kleiner Fasen, kleinere Rundsegmente,
abgesetzte Hardware und gleiche großflächige Material-/Silhouetten-
Gliederung. Collider, Marker und Bewegungsidentität in allen drei
Varianten bleiben erhalten. Die Einzelhashes sowie der kombinierte
Kandidatenhash sind in `metrics.json`.

Die PNGs sind **tatsächliche CPU-Tiefenpuffer-Darstellungen der gelesenen
GLBs**, keine Vorschau anhand von Blockouts. Rundumansichten, Übersicht,
niedriger Blick durch die Einfahrt, Schwenktür geschlossen, W01-Schild,
Werkbank und Lift-Nahansicht bei vollem Hub wurden betrachtet. Die
Liftansicht ist ausdrücklich ein auf die Mechanik begrenzter Cutaway,
kein Screenshot des Spiels. Native Bevy-Importmessung, tatsächliche
bezahlte Progression, Licht/Material, gleichzeitiger Host/Gast-Weg,
Fahrzeug-/Spielerkontakt, reale Hebe-/Torsteuerung, E109-Bodenroute,
LOD-Übergänge und belastbare Performance im Spiel sind nicht behauptet.
