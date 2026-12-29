# E264/E270 – aktuelle Originaldächer und Wetter-Ambience (Quellstand)

Native Feldbuch-Route: unveränderte bestätigte E249-Weltzeit und E127-Feld.
Die bestehende `WorldSupport`-Autorität liefert nur einen konservativen
Innenraumkandidaten aus den tatsächlichen E246 Boden-/Wandhüllen. Ein
entferntes Gebäude macht nicht mehr die gesamte geladene Umgebung zu einem
unbekannten Wetterraum. Die separat installierte Showcase-Homebase wird nicht
fälschlich als gewöhnliche Hütte behandelt.

`forest_weather_shelter.rs` benutzt ausschließlich den tatsächlich aktiven
Base-GLB-Szenenbaum derselben stabilen Gebäude-ID. Geprüfte, vorhandene
Mesh-Ray-Abfrage mit exakter Hierarchiefilterung; keine zweite Pick-/Frost-
Autorität. Nahe echter Raumkandidaten höchstens vier neue gefilterte Proben/s,
maximal 4096 Hierarchieelemente. Die tatsächlich getroffene Dreiecksgeometrie
bleibt in Gebäudekoordinaten; ein nachfolgender Blickpunkt ist nur gedeckt,
wenn seine Projektion weiterhin auf genau diesem Dach-/Oberdeckendreieck
liegt und die reale Oberdeckung oberhalb des Auges und der Wandhöhe liegt.
Scene-/LOD-/Sessionwechsel und unbestätigte Geometrie verwerfen den Zeugen.
Keine Abfrage im freien Außenraum.

Ein real gedeckter Raum erhält den künstlerisch begrenzten E264-Schutzfaktor
0,85, niemals `sealed=true` (Originaltüren sind offen). Unbekannter Übergang
verliert Schutz sanft über denselben Presenter ohne Wetter-Neuphase; Innenraum
und unklarer Portalbereich haben keine dekorativen Schneeflocken, um keine
Wandpenetration zu behaupten. Volle orientierte Portal-/Fenster-/Cockpit-
Partikelvolumen und separat gerenderte Außenflocken durch Fenster bleiben
offen. Keine neue Uhr, Wetterberechnung oder physische Aktion.

E270 nutzt nun das vorhandene E180-Ambience-Ziel aus demselben aktuellen
bestätigten Wetterframe. Nur drei originale Cue-Pfade (Ice/Hangar/Storm),
kein erfundenes freigelegtes Natur- oder Warnereignis. Bestehender einfacher
Wind wird im realen Wettermodus abgeschaltet; max. drei eigene Loop-Sinks,
0,12 Ambience-Busbudget, absolute Master-Gain-Updates ohne Decoderneustart.
Bei echter Session-/Szenen-/Fokus-Auflösung sauber stoppen, normales Windbett
nur bei fehlendem aktuellem Wetter-/Assetzeugen. Kein zweiter Clock/Mixer,
keine Musik, keine neuen Audioassets. Die tatsächliche hörbare Balance,
Nahtlosigkeit bei Dachwechsel, FPS-/RAM-Kosten und Referenzhardware bleiben
Block B/D im gemeinsamen Prüftermin. Kein Compile, kein Test oder Native-Run.
