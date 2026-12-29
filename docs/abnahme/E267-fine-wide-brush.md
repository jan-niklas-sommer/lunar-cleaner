# E267 – begrenzte breite Arbeit auf dem feinen Wald-Frostraster

**Status: Quellcode-Fix, Prüfungen ausstehend.** Dieser Teil behebt den
konkreten flächenbezogenen Ablehnungsgrund, nicht die gesamte native
Fahrzeugintegration oder die Endabnahme. Keine Builds, CPU-Tests oder GPU-
Läufe in der Arbeitsphase; noch keine gemessenen Fahrzeug-Framezeiten.

## Vorher / nachher

Waldplanet verwendet kanonisch 262144 Zellen je Würfelflächenkante,
Referenzradius 2000 m. Alte `apply_budgeted_disc_inner`-Vorprüfung zählte
alle nicht schon vollständig klaren Kacheln einer Teilcap als zu prüfende
Zellen. Bei UFO r=20 m und 100 m² Impuls (TOML: 40 m Breite × 25 m/s × 0,1 s)
überschreitet bereits die Cap in der Flächenmitte den 4-Mio.-Zellen-Grenzwert.
Beim Hovercraft r=9 m nahe Würfelecke besteht der gleiche Fehler. Ein gültiger
einziger Arbeitsimpuls wurde also vor jeglicher legitimer Abtragung verworfen.

Die vorher erlaubten kleinen Teilcaps benutzen weiterhin den vorhandenen
`PartialCapCache` mitsamt exakt distanzsortierter Ring-Suche und optionaler
Boundary-Prefetch. Vollcap und historische Raster nutzen unverändert den
bisherigen, transaktionalen Vorprüfpfad. Die Änderung gilt ausschließlich
für bisher am **gesamten** Teilcap-Scan gescheiterte gültige Caps auf dem
aktuellen feinen 262144-Raster. Der bestehende eigentliche Cap-Tiles-Grenzwert
400000 sowie die 4-Mio.-Zellen-Schranke bleiben unverändert. Ein planetenweiter
unerlaubter Brush wird weiterhin vor Mutation verweigert.

## Ablauf der begrenzten Suche

1. Die Originalcap unverändert sammeln; keine kleinere Wärmescheibe, keine
   gröbere Ersatzauflösung. Pro realer Kachel konservatives Distanzinterval
   zur Mitte mit derselben normalisierten Chart-1-Lipschitz-Schranke plus
   Rundungsmarge. Sortiert nach unterer Schranke, Kachel-ID als stabiler Tie-
   Breaker. Keine neue Frostgeometrie (reine temporäre Suchmetadaten).
2. Die bestehende geometrische annulus-Suche zählt vor dem tatsächlichen
   Zellscan die Kacheln eines *vollständigen* radialen Präfixes. Passt der
   gewünschte nächste Ring nicht ins verbleibende Zell-Arbeitsbudget, stoppt
   er streng unter der konservativen unteren Schranke der ersten nicht mehr
   prüfbaren Kachel, einschließlich gleicher Schranken als unteilbare Gruppe.
   Sicher vollständig klare und nachweislich innerhalb schon bestrichener
   radialer Intervalle liegende Kacheln brauchen keine Zellprüfung. Kein
   weiter entfernter Zellkontakt kann dadurch einem ausgelassenen näheren
   vorgezogen werden. Jeder ausgelöste Zellscan verbraucht sein echtes
   Kachelzellkontingent; die Summe bleibt <= 4 Mio. pro **breitem** Aufruf.
3. Unveränderte echte `coverage_steps` bezogen auf die **Originalcap**,
   unveränderte exakte Sortierung `(distance_squared, FrostCell)`, dieselbe
   `take_budgeted`-Funktion und reale `BeforeTiles` vor der ersten Änderung
   je Kachel. Keine Änderung der bezahlbaren konservativen Außenrand-
   Abdeckung oder der budgetierten 0–255-Skalarrechnung. Ein eingeschränkter
   Suchring gilt nie als fertiger Cap-Rand (dessen Zellzentren teils jenseits
   des Chords liegen). Die Suche rückt pro erfolgreich begrenztem Ring
   streng vor; ist kein vollständiger neuer Ring mehr bezahlbar, endet nur
   dieser tatsächliche Suchaufruf ohne weiteren Zellkontakt.
4. Kein Fehler nach begonnenem Schmelzauftrag aufgrund des Scanlimits:
   Rückgabe nur der wirklich neu geschmolzenen m², tatsächlichen geänderten
   Zellen und Kachel-Vor-/Nachzustände. Rest des bereits konsumierten
   Wärmebudgets ist nicht nachbuchbar, keine Rückerstattung, Replay-Queue
   oder verzögerte Auszahlung. Ein Nullbeleg bedeutet **keine Änderung in
   diesem Impuls**, niemals eine Bestätigung, dass der gesamte Cap frei ist.
5. Breite Suche ist vollständig temporär, nicht in der Frostautorität
   persistent, nicht übers Netzwerk und nicht über Frames weitergetragen;
   jeder nächste Auftrag bewertet den aktuell bestätigten Schnee erneut.
   Somit ist ein Clone/Rejoin desselben Maskenzustands keine zusätzliche
   versteckte Arbeits-/Fortschrittsvariable. Historische Session-Kataloge,
   Save- und Delta-Drahtformate unverändert.

## Reale Schnittstelle für Story-Belege

`BeforeTiles::was_pristine_tile(key) -> Option<bool>` (fehlender Eintrag !=
pristin), `BeforeTiles::face_resolution()`, `FrostSurface::tile_is_clear`
(bestehender konservativer Read) und `FrostSurface::tile_area_m2(key)` mit
validiertem Key und exakt derselben Kugelquadrat-Integration wie bisherige
Clear-Marker. Keine Snapshot-Allokation. Downstream kann nur bei tatsächlichem
Pristin→Clear **und** nachgewiesener einheitlicher Regionszuordnung die
identische vollständige Kachelfläche aggregieren; keinesfalls gemischte
Regionsgrenzen oder unvollständige Witness-Sätze pauschal buchen.

## Geplante Prüfungen / verbleibende Grenzen

- Neue **nicht ausgeführte** Tests: `wide_fine_vehicle_caps_accept_small_budget_and_same_state_repeats`
  (echte 20-/9-m-Caps, alte Vorprüfung nachweislich zu groß, kleine Budgets,
  identischer Clone-Beleg und Vorzustände),
  `bounded_annulus_only_consumes_complete_ordered_prefix_and_returns_real_witness`
  (kleines Scanlimit im isolierten Test, gleiche Sortierfolge/echtes Delta
  gegen eager Referenz), `truncated_final_annulus_never_claims_fractional_perimeter_finished`.
  Der explizit ignorierte `ufo_actual_100_square_metre_fine_pulse_has_real_receipt`
  ist der volle Fahrzeug-Lastbeleg, erst in der geplanten kontrollierten CPU-
  Sammelabnahme; als `--ignored` gezielt laufen lassen. Alte exakte Rand-,
  Hauch-, Seam-, Cache-, Budget- und BeforeTiles-Tests bleiben bestehen.
- 4 Mio. begrenzte Zellprüfungen sind **kein** Nachweis für flüssige 30/60 fps.
  Breite Teilcaps können viele hunderttausend/millionen tatsächlich bezahlte
  fine Zellen, Sortierarbeit und geänderte Kacheln erzeugen. Story-/Dirty-
  Historie, Netz-Deltas, CPU-Gesamtzeit und Framezeit bei fahrenden Fahrzeugen
  und an Würfelseams bleiben zu messen. Ein gleichmäßig aggregierbarer
  Pristin→Clear-Regionsbeleg spart nachgelagert Aufwand, nicht die echte
  Frostrechnung. Bei Bedarf weitere genuin belegte, exakt flächentreue
  Optimierung; niemals Auflösungsverringerung, ungebundener Scan, verfälschte
  Energiebilanz oder mehr bezahlte Fläche als reale Abtragung.
