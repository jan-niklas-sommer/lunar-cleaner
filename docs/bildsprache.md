# Eisplanet – Bildsprache und erster Ausgang (E69)

## Tatsächliches Vorherbild

[Startbild aus der ausgelieferten Ausbau-v3, 1600 × 900](review/e69/v3-start.jpg), unveränderter Solo-Start ohne Entwicklungsgeld, aufgenommen 26.12.2026 mit der vorhandenen EISPLANET_REVIEW_PNG-Schnittstelle des Spielprogramms. EXE-SHA256 EE48A3349AB1F3E1F3131410D6656295AD777EF6EAF7859A4AF5CB9DE1CBC184. Windows 11 / Ryzen 9 3900X / RTX 2070 SUPER / Vulkan, keine Fehler/Panik im Log. Der eigene Screenshot-Prozess wurde ordnungsgemäß beendet.

Das alte Spielbild besteht fast vollständig aus hellem, wenig strukturiertem Eis. Beide Handschuhe sind klein am unteren Bildrand; die Textur hat wenig Kontrast. Die Startblickrichtung war sehr steil nach unten (forward - up * 5), sodass weder Horizont noch eine tragende Architektur im Blick liegen. Es gibt an diesem alten Startpunkt noch keinen Hangar, keinen aktiven Brenner und keine warm beleuchtete Station. Das Bild belegt diesen alten Zustand, nicht die Zielabnahme.

Eine Stichprobe über 6.709 Pixel in der zentralen Eisregion (x 430–1299, y 210–699, Schritt 8; Fadenkreuz ausgespart) ergab sRGB-Luma P10 213,4 / P50 215,6 / P90 216,8 von 255; kein RGB-Kanal ≥250. Das Problem ist die flache Wiedergabe (P90−P10 nur 3,4), nicht eine nachgewiesene Überbelichtung der Datei. Das 100-Frame-Capture loggte auch 14,184 ms geglättete Framezeit bzw. 70,911 FPS; Mittelwert inkl. Start 19,744 ms. Dies ist ein kurzer tatsächlicher Messpunkt, kein stabiler Benchmark.

## Verbindlicher visueller Vertrag

Kälte draußen, Wärme nur dort, wo menschliche Technik Arbeit ermöglicht. Die visuelle Sprache nimmt die eigenen gefasten Modelle und Materialanschlüsse als Ausgangspunkt; keine generischen Neonflächen, keine Spielzeugen ähnlichen gesättigten Vollflächen. Formen werden durch wenige echte Licht- und Materialwechsel lesbar.

| Rolle | sRGB Startwert | Verwendung |
| --- | --- | --- |
| Weltraum | #10192B | tiefes Blau, nicht reines Schwarz |
| Eis | #789CB8 | milchiges kühles Grundmaterial, Reserven für Glanz und Reif |
| Stahltragwerk | #253745 | matte/dunkle Kanten, Kontrast zum Eis |
| Isolierschale | #C2CDD1 | nur auf Verkleidung und gedämmten Flächen, keine Weißplatte |
| Gummi/Glove | #232C33 | Handschuhe/Griffe, mit weicher heller Schattierung |
| Lokales warmes Arbeitslicht | #FFC281 | warmweiße Technikleuchten, Deck-/Rahmenkanten, keine globale Gelbtönung |
| Amber | #FFAF39 | Arbeits-/Warnstatus und klar begrenzte warme Akzente |
| Teal | #5FE3C8 | Interaktion, Auswahl oder Energiefluss, nicht jede beliebige Dekoration |
| Team Host / Gast | #E98B50 / #A282DC | Markierungen zusätzlich zur Form |

Bevy: vertikales Sichtfeld 60° (ultrawide darf mehr horizontal sehen), ursprüngliche normale Augenhöhe 1,70 m, Near 0,05 m. Am künftigen Stationsausgang Blick entlang −Z bei etwa −10° Pitch (kein freier Kameratrick: gleiche Spielerpose bei der Prüfung). AgX-Tonemapping und ein zurückhaltender Bloom-Anteil 0,14 statt 0,35 reduzieren milchiges Streulicht im gesamten Bild. Keine zusätzliche Kamera-Lichtquelle als Verdeckung schlecht konstruierter Oberflächen.

Sonne: 7.500 lx, kühlweiß #D6E6FF, gleichbleibende Welt-Richtung aus dem ersten regulären Hexfeld, etwa 34° über dem örtlichen Horizont und seitlich zum Ausgang. Dadurch lesbare Schattenkanten statt Licht aus Blickrichtung. Umgebung #90A9D0 bei 145 statt 350 Füllhelligkeit. Drei gerichtete Schattenkaskaden (erste 8 m, Maximum 96 m, 2.048er Karte) für nahe Rahmen, Handschuhe und Kontaktflächen; keine teuren Punktlicht-Schatten pro jedem Gerät. Außerhalb dieser Schattenreichweite sind Formen noch über Material und geometrische LODs lesbar.

Der Eis-Shader verwendet dieselbe reale Auftau-Maske; E69 macht lediglich den Eis-Grundton dunkler, den lokalen Reif/Strata-Kontrast stärker, den hellen flächigen Fresnel-Anteil und die künstliche Emission kleiner. Die E70-Detailarbeit ergänzt weitere Maßstabseffekte auf der gemeinsamen Basis. Keine Änderungen an Spielfläche, Geld, Auftauleistung oder Rasten.

## Gemeinsame E80/E81 Ausgangsszene

Stations-Modellursprung auf der Planetenoberfläche, +Y entlang Normale, +X rechts, −Z in Richtung Eis. Plattform 12 × 14 m (x ±6, z ±7); Oberkante y=2,80 m, Unterkante y=2,55 m, vier nominelle 0,30-m-Stützen bei x±5,65 und z±6,65. In der Mitte ein freier 4-m-Weg von z=+2 über z=−7 zur Rampe bis z=−17. Rampenkeil und Seitenanschlüsse aus tatsächlicher E80-Radialgeometrie berechnen (nicht auf alten Radius 1.000 m oder pauschale flache y-Koordinate festbacken). E90 ändert den Radius; der Kollisions- und Modellkontakt bleibt dadurch korrekt.

**E81 Entwurf, noch kein Nachweis:** durchgehende dunkle Stahl-Randträger, aufliegender sichtbarer Gitterrost mit vertiefter Unterlage statt flimmernder Zusatzhaut, geführte Geländer außerhalb des mittleren Rampenkorridors, begehbarer Unterraum und sichtbar verankerte Stützen. Offen nach draußen; über dem Deck min. 2,45 m Kopffreiheit. Die E80-Kollisionsflächen müssen mit Dach/Handläufen übereinstimmen oder diese außerhalb der möglichen Lauf-/Flugbahn liegen. Werkbank hinten links (Vorschlag x−4,4/z+4,5), zwei seitliche Stellplatzmarkierungen (ca. x±3,8/z+0,6); mittleres Sichtfeld frei bleiben. Ankermarken für E82/E76 werden mit dem tatsächlichen HomeBase-Modell abgestimmt.

Zwei sichtbare Leuchten an den inneren oberen Rahmenpfosten (ca. x±4,4 und z−1,5, Höhe y≈5,2) führen warm zum kühlen ersten Eis. Die verfügbare Material-/Leuchtenvorlage palette::station_work_lamp() setzt 10.000 lm, 8,5 m Reichweite, 0,22 m Leuchtenradius, Farbe #FFC281. Bei präzisen Leuchten an Dach/Deck sind gerichtete Abschirmung bzw. Spot-Schatten vorzuziehen: keine Lichtlecks in den Unterraum. Kein Dauerstrahl oder dekorativer Rauch ohne tatsächliche Spielaktion. Menüflug, Host-/Gast-Augenblick, Unterdeck und Rampenweg erhalten damit dieselbe Geometrie, nicht vier voneinander isolierte Kulissen.

## Abnahme-A/B

1. Normaler Start der final integrierten, isolierten Testwelt mit 1600×900, Kamera auf derselben vorgegebenen Pose positioniert (nicht normale Nutzer-Savedatei). Übersicht und Nahblick: Hand/aktives Werkzeug unten im Vordergrund, dunkle warme Metallkante flankiert den Ausgang, kaltes strukturiertes Eis direkt davor, Horizont und klare Silhouette. Normale Aktion des Host-/Solo-Spielers auslösen, nicht verbotener Cheatspeicher in regulärer Runde.
2. Dieselbe Szene und identischer Kamerablick mit Licht-Effekten an/aus. Standard: Richtungsschatten + Bloom; ausschließlich Review EISPLANET_E69_NOFX=1 deaktiviert genau diese beiden Effekte, kein Spielwert und kein Werkzeug-FX-Ereignis. EISPLANET_PERF=1 schreibt Framezeit/FPS; möglichst mindestens 8 s nach Warm-up, Startframes nicht als stationären Durchschnitt ausgeben. Falls Spiel-VFX separat abgeschaltet werden, deren eigenen Schalter und Variante getrennt loggen.
3. Je Variante Bild, Messintervall, Median/Spannweite und zentralen Helligkeitskontrast prüfen. Sichtkriterien: dunkle Handschuhe erkennbar, Glanzlichter und aktive Flamme begrenzt statt weißes Vollbild, kein Flackern an Feldgrenze/Kontaktschatten, im Unterraum keine Lichtlecks. Eine bessere Bildgestaltung bei unverhältnismäßig hoher Kostensteigerung nacharbeiten.
4. Normale Solo-/Koop-Kamera unverändert; dasselbe Material und derselbe Schattenwurf außerhalb des Heimatfeldes kontrollieren. E70/E71, E72/E73/E74 und E81 setzen auf diesem Vertrag auf.

## Tatsächlicher Spielstart: Material- und Licht-A/B (26.12.2026)

[Direkter Vergleich, 480 Frames pro Variante](review/e69/idle-ab.jpg) aus dem tatsächlichen Solo-Spiel, unveränderter alter Blickwinkel und Ausgangspunkt, 1600 × 900. Links die Referenz 9f55341 mit ausschließlich dem neutralen E88-Messhook (EXE-SHA256 ECE3BD3C302564EA65991605D9F056A8B0BA15146FD23AFCA22CE2A3189F4B11); Mitte und rechts E69 a38325b mit demselben Messhook (EXE-SHA256 9917A1E9761C9C32A5E764EF3E359E118A54E9ECD8F7E4B0AA8AE2512B44A55D). Drei getrennte, geordnet beendete Spielprozesse. Keine Fehler oder Panik protokolliert. Gleicher Rechner wie oben, keine beobachteten Cargo/Rustc-Prozesse während der zwei Nachher-Aufnahmen.

| Zustand | Framezeit P50 | Framezeit P95 | gemessene Zeit bis Frame 480 | zentrale sRGB-Luma P10 / P50 / P90 |
| --- | ---: | ---: | ---: | --- |
| Referenz | 13,324 ms | 14,404 ms | 7,101 s | 213,4 / 215,6 / 216,8 |
| E69 Schatten + Bloom | 13,289 ms | 14,556 ms | 7,106 s | 153,4 / 158,6 / 163,3 |
| E69 beide deaktiviert | 13,304 ms | 14,710 ms | 7,142 s | 154,4 / 159,3 / 163,6 |

Messung der Framezeit ab Frame 20, nicht isolierte GPU-Zeit. Die rund 13,3 ms in allen Varianten sind mit der beobachteten ~75-Hz-Ausgabe vereinbar: kein messbar relevanter schlechterer Frame-P95 in diesem kurzen Standbild, **keine Aussage über maximale unlimitierte GPU-Leistung oder spätere Maschinenlast**. Die Stichprobe einer identischen Bildregion umfasst je 6.733 Pixel (Schritt 8, Fadenkreuz ausgespart); bei keiner Variante erreicht ein RGB-Kanal 250. Durch E69 steigt P90-P10 von 3,4 auf 9,9, Handschuhe und Tiefenstaffelung werden sichtbar. Der neue tonale Abstand bildet die Grundlage für warmes Arbeitslicht. Das Bild vor E70 bleibt bewusst noch ohne feinere Risse und ohne Horizont (alter Spieler-Startwinkel).

**Konkrete Nacharbeit nach der Sichtprüfung:** Mit Schatten zeigen sich zwei schwebende dunkle Handschuh-Schatten auf dem Eis. Die kameraangehängten Griffmodelle werden daher im Licht-Plugin vom Schattenwurf ausgeschlossen, wobei Lichtempfang und alle tatsächlichen Weltmodelle unverändert bleiben. Auch später geladene GLB-Kinder werden erfasst; der ECS-Test prüft diese Unterscheidung. Das Vergleichsbild zeigt absichtlich den Zwischenstand mit diesem erkannten Fehler; die integrierte Folgemessung muss die Korrektur visuell bestätigen. Die tatsächliche aktive Flamme und der Stationsausgang fehlen noch; bis zum zentralen Spielbuild keine Behauptung ihrer Abnahme.


## E69 Nacharbeit: Griffmodelle im realen Hangar-Schatten

[Integrierter echter Host-Spielstart nach E81-Lichtüberarbeitung](review/e69/hangar-gloves-before.jpg), 1280 × 720, 26.12.2026: Die warmer beleuchtete Deckzone führt gut lesbar zur kalten Rampe; im unmittelbaren Vordergrund liegen die dunklen Handschuhe jedoch fast schwarz auf der ebenfalls dunklen Deckfläche. Die frühere Aufhellung sämtlicher Weltflächen oder ein zusätzlicher Kamerascheinwerfer wäre hier die falsche Korrektur – sie nähme dem tatsächlich verschatteten Raum seine Tiefe und veränderte die Spielwelt.

Deshalb erhalten nur die eigenen Kamera-Griffmodelle (Hand und physisches gehaltenes Werkzeug, nicht die externen Spieler-/Fahrzeug-/Bauformen) einen sehr kleinen, albedoproportionalen PBR-Helligkeitsboden als Näherung des indirekten Lichtanteils. Das sichtbare Material bleibt normal beleuchtet und rau/metallisch wie zuvor; lediglich für bislang nicht emittierende, opake, texturlose Werkstoffe wird eine eigene gecachte Materialvariante erstellt. Stärke 0,24 der linearen Albedo (bei Metall bis zu einem Viertel geringer), je Kanal maximal 0,065 linear. Keine neue Punktleuchte, kein Licht in der Welt, keine neue Schattenkarte, keine Änderung der globalen Belichtung; der niedrige Beitrag liegt weit unter echten Emissions-/Flammeneffekten. Das reguläre Weltmaterial, vorhandene Emissionen, transparente und unlit/texturierte Materialien sowie Funktionsanzeigen/Jetpack-FX bleiben exakt unverändert. Später eintreffende GLB-Kinder werden erfasst; gemeinsam benutzte GLB-Materialien bleiben dabei unverändert.

Zwei Regressionstests prüfen die beschränkte Materialänderung, den unveränderten PBR-Charakter, das Auslassen aktiver Emission/Transparenz/Textur sowie die Cache-Reuse und getrennten Weltmaterialien bei nachgeladenen Modellknoten. Das Opt-in EISPLANET_E69_NO_VIEW_FILL=1 wirkt nur mit einer ausdrücklichen EISPLANET_REVIEW_PNG-Schnittstelle und erlaubt einen direkten Vergleich bei identischer Kamerapose; Sonne, Stationsleuchten, Shadowmaps und Bloom bleiben eingeschaltet. Empfohlen: derselbe frische Solo-Start, 1280 × 720, Frame 181 in zwei getrennten isolierten Läufen, erst Reserve aus, dann an; prüfen, dass der Boden/Himmel unverändert bleibt, die Griffsilhouette erkennbar ist, das dunkle Gummi dunkel bleibt und kein unerwünschtes Glühen auftritt. Separat den realen Werkzeug-Einsatz (inkl. FX) mit unverändertem Sichtziel prüfen.

Die tatsächliche Vorher-Szene ist belegt; die neue Materialreserve, ihre visuelle Dosis und die Tests müssen im zentralen neuen Build geprüft werden. Keine zusätzliche Kamera-Lichtquelle, kein behauptetes visuelles Abschlussurteil.

### E69 Tatsächliche Nachprüfung der schwachen lokalen Materialreserve

[Direkter Spielbildvergleich, inkl. vergrößertem rechtem Handschuh](review/e69/hand-polish-ab.jpg).
Frozen integrierter Kandidat A (b44d086), EXE-SHA256
9801AD8DCF1DFE46E2B3520651DBBEDBC5E9A3A4847EFB5E41DF777DC1AEB5F5.
26.12.2026, Windows 11 / Ryzen 9 3900X / RTX 2070 SUPER / Vulkan.
Vier frische isolierte Solo-Prozesse, jeweils 1280 × 720, 181 Frames.
Hangar-Startpose unverändert und regulärer Eingabepfad; getrennte aktive
Werkzeugprobe `tool:bunsenbrenner` mit nativ ausgelöstem linkem
Mausbutton und echtem Schmelzpfad. `EISPLANET_E69_NO_VIEW_FILL=1` nur
für die je linke Aufnahme, rechts normal. Schatten, Bloom, Station,
Weltlicht und Auflösung bleiben unverändert. Alle vier Exit 0, keine
Renderer-/Asset-/Shaderfehler oder Panik. Die neue Runde wählt zufällig
eine andere Gasfeldposition im Hintergrund; kein behaupteter kompletter
Framebuffer-Gleichstand.

| Szene | P50/P95 ohne Reserve | P50/P95 mit Reserve |
| --- | ---: | ---: |
| Hangar | 13,304 / 14,492 ms | 13,283 / 14,907 ms |
| Bunsenbrenner im Feld, aktiv | 13,365 / 14,305 ms | 13,338 / 14,633 ms |

Die Ausgabe ist bei ca. 75 Hz begrenzt; beide Varianten messen den
tatsächlichen Framepfad, aber keine unabhängige unlimitierte GPU-Leistung.
Keine relevante Mehrkostenänderung in diesem kurzen Standbildpfad
aufgelöst. Die ältere E69-A/B-Lichtmessung mit Schatten/Bloom an/aus
steht weiter oben; diese Messung isoliert ausschließlich die neue
lokale Materialreserve.

Die PNGs wurden komplett zu RGB dekodiert. Reproduzierbare feste
Pixelregionen gleicher Pose (sRGB-Luma 0–255, Rec.709-Gewichte; Werte unten
aus den Original-PNGs, **nicht** aus den komprimierten Belegbildern):

| Region (x,y, halb offen) | Median aus | Median an | mittlere absolute Luma-Änderung |
| --- | ---: | ---: | ---: |
| Rechter Handschuh, x845–989/y655–719 | 5,87 | 24,02 | 22,980 |
| In dieser Region nur die 6.007 Pixel mit Luma-Zuwachs >2 (Griffsilhouette) | 10,66 | 59,83 | 35,719 |
| Warmer Deck-Lichtpool, x550–999/y380–474 | 65,63 | 65,63 | 0,036 |
| Kalte Rampe / Eis, x640–759/y300–344 | 147,20 | 147,20 | 0,023 |
| Eisumgebung beim Brenner, x350–589/y185–329 | 156,56 | 156,56 | 0,002 |
| Brennermodell / Griff, x790–1079/y500–719 | 156,42 | 156,63 | 5,476 |

In der Handschuhregion mit Reserve maximaler RGB-Kanal 84, kein Pixel
mit Kanal ≥250. In der Brennermodellregion maximaler Kanal 238, ebenso
kein Pixel ≥250 in beiden Varianten. Die Brenner-Journalzeilen bestätigen
beide `player tool=bunsenbrenner active=true vehicle=None`, gleicher
Geldstand 999999973,46 aus isoliertem Prüfbudget. Der HUD zeigt in **beiden**
Läufen 4.550 cm² tatsächliche freigelegte Fläche. Die vorhandene helle
Brenner-Flammenform blieb sichtbar und ihre Darstellung wurde von diesem
Materialwechsel nicht verändert.

**Sichturteil:** Die zuvor fast schwarzen Handschuhe trennen sich nun
deutlich vom verschatteten Deck, ohne zu leuchten; warme Lichtfelder,
kalte Eisfläche und Weltkontrast bleiben praktisch unverändert. Die
schwärzesten Handschuhflächen haben weiterhin wenig gerichtete
Schattierung, bleiben bewusst dunkles Gummi. Das mechanische Werkzeug
bleibt unter der hellen Eisumgebung lesbar, die echte Auftauwirkung
unverändert. Kein Eingriff in Menü-Kamera und -Licht; das System ist
nur in Playing aktiv. Diese Probe enthält **nicht** die aktive Flamme
im selben warmen Hangar-Ausgangsbild wie die Handschuhe (regulärer
Werkzeug-Review setzt den Spieler aufs freie Eis); genau diese gemeinsame
gestalterische Zielszene und die abschließende Bewegungs-/Effektkostenprobe
bleiben offen. Kein vollständiger E69-Abschluss behauptet.
