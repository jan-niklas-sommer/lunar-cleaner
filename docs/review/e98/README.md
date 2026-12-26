# E98 — echte Prüfszenen für Krater, Wand, Fall und Basisdeck

**Vor der zentralen Abnahme:** Diese opt-in Szenen wurden implementiert; das
integrierte Spiel und die Screenshots sind noch zu prüfen. Tests und Grafik
dürfen nicht durch eine simulierte Abnahme ersetzt werden.

Alle Szenen nutzen eine frische, isolierte `--solo --volume`-Runde mit
`EISPLANET_REVIEW_SEED` (Standard 42). Die vorbereitende Hitze ist ausdrücklich
ein beschleunigtes **Testangebot**, über den echten geprüften `VolumeRound.process`-
und Ledger-Pfad. Keine gefälschten Zellen oder Restmassen. Der Schauspieler
steht anfangs auf noch unberührter tatsächlicher Außenschicht; nach dem
Abtrag wird seine Position nicht erneut gesetzt. Ein separater Fixed-Update-
Beobachter misst echte 30-Hz-Füße, Boden-/Deckauflage, signed Höhe, Falltempo,
Sprungfolge, Rückkehr auf die Außenschicht und Einschlag. Der normale
Bewegungs- und Werkzeugpfad ist unverändert. Eingaben sind isolierte
Host-Aktionswünsche, keine Behauptung über physische Tastatureingaben.

| Review-Fall | Erwartung / reale Prüfung |
| --- | --- |
| `volume:surface:starter` | kleiner echter 60-mm-Startkrater unter Füßen; Fall und sicherer Ausstieg auf echte unberührte Eisfläche ohne Jetpack/Sprung |
| `volume:surface:starter-jump` | gleicher Startkrater, echte Sprungflanke und Landung, kein Jetpack |
| `volume:surface:fall` | tatsächlicher generierter tiefer Krater mit signed Bett unter Referenzradius; schneller freier Fall und echte Landung ohne Durchdringung |
| `volume:surface:wall` | gleicher Krater, echte Vorwärtsbewegung gegen hohe Wand; vor Sprung Distanz/Tempo, echte Sprungflanke, keine Teleportation auf obere Eisfläche |
| `volume:surface:projectile` | tatsächliche übereinstimmende endliche schräge Wandabfrage, echtes fiktives Spielwerkzeug aus Shop, echter Spiel-Einschlag / Volumenbeleg und Abweichung vom vorhergesagten Wandpunkt |
| `volume:surface:deck` | normaler Basisstart auf Deck; echte Säulen unter Deck abtragen, Deck behält reale Auflage, anschließend echte Vorwärtsbewegung über Rampe zum Boden |

Zusätzlicher CPU-Test: geprüftes tatsächliches Host-Volumen, exakte
Patchbytes und Feldledger, unabhängiger Gast-Grid/Generator aus gleichem
eingefrorenem Profil. `install_replica_update` übernimmt tatsächliche
geprüfte Daten; Host-Ray und dessen Gast-Segment müssen dieselbe erste
Wandposition liefern, ein zu kurzes Segment bleibt trefferfrei. Kein
Render-/GPU-/Kamera-LOD-Zugriff. Das ist ein semantischer Replikatest,
kein eigenständiger Nachweis für zwei externe PCs; dafür E103.

Wenn der Projektileinkauf mit dem beschleunigten echten Setup-Abtrag nicht
finanzierbar ist, wird einmalig ausdrücklich **isoliertes Testgeld** für den
Kauf gebucht, nicht zusätzliches Material oder Ertrag. Keine
Balancing-Aussage aus dem Szenen-Kauf. Die Produktionslogik bleibt unverändert.


## Tatsächlicher lokaler Host/Gast-Wandvergleich

Zusätzlicher ausdrücklich opt-in Fall auf beiden echten lokalen
Spielprozessen der bestehenden `koop-host`/`koop-guest`-Prüfung:
`EISPLANET_E98_PAIR_RAY_FILE` muss auf eine neue isolierte Prüfdatei
zeigen. Der Host wartet auf den tatsächlich verbundenen Gast, führt
den geprüften Volumenabtrag aus und setzt die **anfänglichen** beiden
Prüfpositionen auf reale neu freigelegte Bodenauflage. Der Host
berechnet seinen endlichen ersten Wandtreffer selbst. Die Prüfdatei
enthält ausschließlich Seed, Beleg-Sequenz und Eingabewerte des einen
kanonischen Rays (Mitte, Ursprung, Richtung), **keine Trefferausgabe
und keinen Einladungscode**. Der Gast muss erst den echten atomaren
Protokoll-5-Volumendelta samt Beleg und freigelegter Mitte empfangen,
sowie die autoritative Prüfposition erhalten; anschließend berechnet er
seine eigene endliche Wandposition. Der Gast richtet nur die Kamera
auf die tatsächlich replizierte Pose, setzt keinen lokalen fiktiven
Spielerstand. Die echten Logwerte `REVIEW E98 PAIR role=Host/Guest`
sind separat zu vergleichen. Kein zweiter Netzwerkpfad/Spielzustand,
kein externer Rechner behauptet. Laufnachweis noch offen.

