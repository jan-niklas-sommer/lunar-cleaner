# E99 Native Prüfungen bbfb512

Frozen `bbfb512` EXE SHA256 `959EC18B0DAC30B769772BC1AABF372B4447AE2C91C582AC16F521CE1132B0BD`, Seed42, isoliertes echtes Solo-Volumen, 1280×720. Alle sechs nativen Prozesse Exit0; echte Screenshot-PNGs/kompakte Review-Kopien und selektierte Original-Logs. Scanner Rich/Cheap je900 Frames, Grove/Nadelwald, Küste, Trockenland Flug je900 Frames, tatsächliche bewegte Flugkamera1100 Frames. p50/p95ms: Grove 16.448/18.426; Küste13.359/15.754; Trockenland13.314/14.479; Scanner Rich13.310/14.861, Cheap13.326/14.785; Flugbewegung13.176/35.815 (einschl. 133 nativer Sequenzbilder und LOD-Wechsel). Kein isoliertes GPU-Pass-Timing. Keine Änderung an Natur-/Modell- oder Textur-Assets.

## Scanner Nahsicht tatsächlich behoben

Der alte dunkle Strich und weiß/blauer Fleck sind nicht mehr sichtbar; natürliche Schneestufen sind als dezente matte Linie lesbar statt heller Zipper. Exakte aktive Kachel642 17/-7, Pixel869/593 gerendert minus physisch −0.0000109m; 815/573 −0.0000072m, 310/382 +0.00000062m. Bei 1057/90 bleibt tatsächlicher E98 Wall-Kontakt bestehen, Rayfehler 0.0000035m; radialer optischer Normalanteil .9964 reduziert lediglich den dünnen natürlichen Schneeauflage-Glanz, nicht die Geometrie. Beide Qualitätsvarianten mechanisch und in Nahsicht visuell bestanden.

## Tatsächliche Biome-Wände vs. fehlerhafte Übergänge

- Nadelwald/Grove: scheinbar abgesetzte rechte und vordere blaue Flächen bei 982/433,965/438,872/426,455/300,602/600,658/646 sind **echte physische E96-Makroschicht-Wände** bei globalen x=0/±8m. Gemessene Raydifferenz <0.000024m; keine doppelten aktiven Eigentümer, maximaler Render-Ankerfehler 0.0000674m. Diese quaderartigen realen Stufen nicht als erfundenen Spalt entfernen. Echter Fehler: Pixel829/203 autoritativer Boden bei55.434m, kein gerendertes Vorderseiten-Dreieck; dunkler Strich sichtbar. Gewöhnlicher Hintergrundtop bei309/545 Fehler−0.111m.
- Küste: tatsächliche falsche grobe Top-Rampe Pixel550/276, Feld1192 local(−21.434,43.273), Snow1105 UV, 1.45144m über realem Boden, gerendert26.269m statt E98 Kontakt32.639m (−6.3705m). Andere physische Wall-Näherung ±0.142/0.182m und Top-Fehler−0.334m; dunkle Flecken teils legitime Beleuchtung echter Oberfläche (≤.006m physischer Rayfehler). Kein Doppelbesitz.
- Trockenland: große dunkle Schichtwände überwiegend echte Physik (drei Rayanalysen <0.0001m, größte beobachtete grobe Annäherung .255m); sichtbare natürliche 8m Diskretisierung, nicht durch Deckel oder falsche Massenänderung glätten. Tatsächlicher Baum bleibt gerootet.

**Real bewegte Flugprüfung**: 133 native Frames, 58m tatsächliche Kamerabewegung, reale Höhe10–19m, vom Gegenlicht (Look·Sun-Tangente +.866) auf andere Seite (−.885), exakte sichtbare Besitzkacheln 64→43→19 mit realen wechselnden Kacheln. Kontaktübersicht sechs echte Frames aus der Bildfolge. Tiefe Wände und echte Freilegung bleiben erkennbar, doch weit entfernte geometrische Seams und echte grobe Näherungen an Schichtstufen machen keine vollständige visuelle Abnahme möglich.

Nächster geometrischer Fix `361c132` verwendet im nahen Hintergrund begrenzte adaptive reale Layer-Höhen, gemeinsames integer Kantenprofil und genau einen höheren echten Wandbesitzer. Autoritative 8m Makroschichten, physische Zellen, Abtrag und Auszahlung bleiben unverändert. Kein globaler Vollraster. Reale Coast/Grove-Wiederholungsray-tests und native Nachprobe erforderlich. **E99 offen**, persönliches Feedback kein Gate.


## E96/E99 Makrokontur: tatsächliche Strahlenkorrektur (CPU, 9374d59)

Gezielter Test `cargo test --locked --offline --bin eisplanet real_coast_grove_background_rays_follow_physical_stratum_steps -- --nocapture` auf Seed 42, normaler R2000 und echten E97-Plasmaangeboten; tatsächliche vorwärts sichtbare Dreiecksflächen gegen `DepthSurface::raycast`, keine geänderten Toleranzen. Der ursprüngliche 0,4-m-Repräsentant der natürlichen Schichtkante traf den sehr flachen Küstenstrahl 7,649640 m zu früh, weil er die reale globale E96-Makroebene x=744 m um ca. 0,16 m verschob. Eine versuchte dichte Konturverschiebung blieb 4,576332 m zu früh und erzeugte ~652k Dreiecke im Prüfgebiet; sie wurde verworfen.

| Echte Probe | Physischer Treffpunkt | Sichtbarer Treffpunkt | Differenz | Abtrag |
|---|---:|---:|---:|---:|
| Küste, Hex1192 | 32,690914 m | 32,690092 m | 0,000823 m | 243,308051 m³ |
| Nadelwald, Hex852, zuvor fehlende Fläche | 55,490485 m | 55,344635 m | 0,145850 m | 320,040947 m³ |

**1 Test bestanden**, keine fehlenden Fronttreffer. Radialabweichung am Küstentreffer 0,000196 m. Die echten globalen E96-Makroschichtschritte werden an den quantisierten Referenzzellübergängen in unmodifizierten Hintergrunddreiecken geschnitten, Material über denselben unveränderlichen E96-Spaltengenerator bezogen; keine zusätzliche Oberfläche, keine Physik-, Volumen- oder Save-Anpassung. Feinkachel-nahe und bearbeitete Kacheln behalten ihre bisherigen Eigentümer. Kombinierte geteilte Kanten besitzen maximal eine reale Hochspalten-Wand. 257.375/339.531 Hintergrunddreiecke in den sieben Prüffeldern; keine gemessene Framerate-Aussage. Keine überlappenden oder flächenfehlerhaften Makropolygone in diesen Fällen. **11/6 Rest-Kantenabschnitte** wurden im ersten Lauf noch als nicht gepaart gemeldet. `501ed85` ersetzt die Rundungs-Bucket-Paarung durch echte kollineare Überlappungsintervalle mit räumlich begrenztem Kandidatensatz und misst verbleibende Länge; dessen Testergebnis steht separat aus. Kein verfrühter Abschluss.

Die diagonale türkisfarbene Linie im echten E107-Mischfeldbild `16009ac` (HUD Zielfeld881, SCAN Freier Boden) ist die beabsichtigte ausgewählte Feldgrenze der Scanner-/Zielanzeige, kein geometrischer Riss. Die übrigen sichtbaren Wandfacetten werden separat beurteilt. `3c4eb7d` behandelt die tatsächlich im E109-Bewegungsbild grob/unowned verbliebenen beiden Hinterreifen-Kacheln durch begrenzte echte Kontakt-LOD-Priorisierung; keine Veränderung der Reifen-/Fahrzeughöhe. Native Wiederholung und Gesamtabnahme weiterhin offen; umfassende Performance-Prüfung auf Nutzerwunsch erst am Ende.
