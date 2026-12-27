# E104 – Freilegung und stabiler Bewuchs

## Kern / Rendervertrag

- Globale deterministische, flächenkorrigierte Cubemap-Kandidaten auf der Referenzkugel, unabhängig von Floating Origin, Kamera und Feldchart. Feste ID (Face, X, Y), Seed-Domäne decoration, stabile lokale Priorität gegen Nachbarkandidaten auch über Face-/Hexgrenzen. Nur der konservative Richtungsbereich des abgefragten Feldes wird durchsucht, keine globale Kandidatenliste und keine Zellmatrix. Gruppenschlüssel Hex/Face/8er-Kandidatenblock.
- E107 wählt Kategorie, Biome und geprüfte Modellvariante aus denselben unveränderlichen Selektoren. Skalierung/Winkel ebenfalls deterministisch. Bodenhöhe + Normale kommen aus derselben tatsächlichen Relief-/Excavation-Abfrage des Volumenmodus. Kandidat mit dünner Restschicht ist nur Tint-Zustand, nicht Modellfreigabe. Vollständige Freilegung erst, wenn der konservativ vergrößerte, anhand der tatsächlichen Modellmaße inklusive geneigter Krone berechnete Fußabdruck auf allen betroffenen gültigen Feldrasterzellen **exakt null** Restvolumen meldet. Enger Fahrweg wird durch zusätzliche freie Fläche um aufrechte Pflanzen nicht mit Bäumen oder Felsen besetzt.
- Echter Basisdeck-/Rampen-/Fahrkorridor (geometrische lokale Prüfung plus Hemisphärenbedingung) bleibt frei; flaches Startergebiet neben der Fahrtrichtung darf erwachsen. Statische Kreisausschlüsse für Bauten/Gas/Wege, ungeeignete Steigung und unebene Anker geprüft. Bodenanker tatsächlicher Reliefradius, Wurzeltoleranz über acht Abweichungsproben am modellbezogenen Fußabdruck. Nahe tatsächliche Spieler/Fahrzeuge nur temporär sichtunterdrückend, keine neuen Blockier-Collider oder zufällig neu entstandenen Kandidaten. Flug weit über Boden verdeckt nicht versehentlich den Bewuchs.
- `RegrowthSampler`, `RegrowthEvaluator` und `ReleasedGrowth` liefern gruppierbare, stabile IDs/Position/Normal/Winkel/Skala/Stage. Der Renderer verwendet die gleiche E107-Modellvariante, nicht eigene zufällige Platzierung. Eigener Dirtyfeldpfad im integrierten VolumeRound versorgt Regrowth unabhängig von Netzdaten und Oberflächenrenderer. Geladener oder erneut beigetretener Weltzustand kann dieselben Kandidaten aus eingefrorenem Seed/Profil und exakt wiederhergestellten Abtragsdaten ableiten.

## Technische Nachweise

Im integrierten Cargo-Lauf am 26.12.2026 laut Hauptagent **230 aktive Tests bestanden**, darunter die vier neuen E104-Testfälle:

1. `small_world_all_face_edges_match_brute_oracle_and_spacing`: kleines echtes PlanetGrid, lokaler Kandidatenscan gegen komplettes Cubemap-Orakel ausschließlich im Test; ID-Eindeutigkeit, Mindestabstand, Seedwechsel und erneute Erstellung.
2. `e90_local_pentagon_and_cube_corner_candidates_are_bounded`: tatsächliche E90-Welt mit 4.842 Feldern, gezielte Pole, Fünfecke und Cubemap-Ecken; kein globaler Scan, gültige Feld-Eigentümer, begrenzte Kandidatenzahl.
3. `actual_volume_thin_tint_then_exact_bare_footprint_and_rejoin`: echte Profil-/Relief-/Tiefenabfrage; kontrolliert dünne Schicht zuerst Tint, einzeln freier Mittelpunkt genügt nicht, echte vollständig freigelegte Disc-Maske ermöglicht Wachstum; echte Ankerhöhe, Schauspieler-/Bautenschutz und separater Speicher mit wiederinstallierten Kacheln ergeben identischen freigegebenen Kandidaten. Dies ist ein reproduzierbarer Kern-/Geometrietest, kein bezahlter Spieltreffer, Save-/Tunneltest oder visueller Nachweis.
4. `base_deck_and_corridor_protected_but_side_clearing_allowed`: echte HomeBase in E90, Deck und Vorfahrt geschützt, seitliche Fläche nicht fälschlich komplett gesperrt.

## Offen bis integrierter Sichtprüfung

E107-/E99-Modelle und gruppierte Darstellung einkoppeln, tatsächliche Boden-/Nahaufnahme eines nach Spielerabtrag freigelegten Bodens und Überflug im selben Seed aufnehmen; Randkronen, Wurzelkontakt, Figuren/Fahrweg, Wiederbeitrag und Bildzeit beurteilen. Technische Modulprüfung ist erfolgt, visuelle E104-Abnahme noch nicht. Ticket bleibt bis dahin offen.

## Native Lichtungs- und Biom-Nachweise, 27.12.2026

[Native E104/E107-Abnahme d0aaec9](../review/e104/d0aaec9/NATIVE.md): echte 15/15 mechanische Windows-Bevy-Reviews (Exit 0), sieben exakte Boden-/Luft-Identitätspaare. Vorher kein Bewuchs/Abtrag; nach realem thermischem Angebot 320,040947 m³ Lichtung mit tatsächlich freigegebener und geladener Kiefer `pine_b`, sichtbarem niedrigem Grün/Fels, sechs ECS-Instanzen in zwei Gruppen. Alle sechs Biome mit tatsächlichen charakteristischen GLB-Modellen in Boden-/Luftbildern. Die zentralen Modelle stehen sichtbar auf freiem Boden; verbleibende Eiswand-/Chart-/LOD-Artefakte sind als E99-Mängel dokumentiert. Rejoin desselben Baums auf tatsächlichem lokalem Host/Gast und E99-Abhängigkeit weiterhin offen; keine falsche Fertigmeldung aus Solo-Kamerapaaren.
