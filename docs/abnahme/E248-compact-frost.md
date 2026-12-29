# E248/E247 – kompakte kanonische Frost-Indizes (Quellphase)

## Tatsächlicher Architekturfehler

Der aktuelle feine Waldplanet hat Auflösungsstufe 262144 Zellen je
Würfelfläche, Kantenlänge 16 Zellen je Kachel und deshalb 16384² Kacheln je
Fläche, **1.610.612.736** insgesamt. Bei R=2000m entspricht eine volle Kachel
höchstens ca. 0,059605 m², sechs Flächen entsprechen rund 50,265 km².
Eine einzeln gespeicherte Clear-Markierung je aufgetauter Kachel kann somit
bei der bisherigen Obergrenze von einer Million Snapshot-Kacheln nicht
annähernd das Spielziel erreichen (höchstens ca. 0,119 % des Planeten).
Einfach höhere Byte-/Kachellimits einzusetzen würde den Speicherbedarf
nicht grundsätzlich lösen.

## Erste isolierte Quelle

`src/forest_planet/frost_clear_runs.rs` implementiert exakt die Menge
vollständig freier Kacheln als kanonische, maximal zusammengefasste,
halb-offene Morton-Intervalle pro FrostFace. Gemischte skalare Kacheln
gehören **nicht** in den Index. Kein zweiter sichtbarer/physischer Zustand.

- Fläche und Kachelkoordinaten bleiben unverändert. Einfügen einer Kachel
  kostet logarithmische Suche plus höchstens die zwei angrenzenden Zeilen;
  bewiesene ganze Intervalle/ausgerichtete Quadrate lassen sich ohne
  Kacheliteration vereinigen. Der Rückgabewert zählt ausschließlich neu
  repräsentierte Kacheln, ist niemals eine Flächen- oder Geldquittung.
- Streng geordnete, disjunkte und nicht aneinandergrenzende Zeilen erlauben
  vorab validiertes Restore, exakte Zugehörigkeit, monotone Nachfolger und
  den nächsten nicht vollständig freien Kachelindex ohne Vollscan.
  Zusätzliche geprüfte Morton-Code-/Kachelschlüssel, Intervall-/Quadrat-
  Schnittabfragen und lokal begrenzte erste Lücke ermöglichen später den
  disjunkten Mixed-Index auf demselben Morton-Raster und exakte
  Regional-/Renderer-Prüfungen ohne globalen Snapshot.
- Maximale ausgerichtete Quadrate zerlegen dieselben Intervalle disjunkt
  zur späteren analytischen Kugelfläche über bestehende Chart-Integrale.
  Kein Entfernen/Interpolieren von Frostwerten, keine Gameplayfreigabe.
- Eine komplett freie feine Kugel hat nur sechs Zeilen/sechs Quadrate.
  Beliebig fragmentierte Muster sind weiterhin teuer; Bytes-/Zeilenlimits
  und ggf. seitenweise Übertragung bleiben notwendige separate Gates.

## Weitere tatsächliche Integration (noch offen)

1. Autoritative `FrostSurface` explizit mit ausgewähltem neuem Schema:
   ClearRuns und Mixed-Blätter disjunkt, ausgelassene nicht-freie Blätter
   weiterhin vollständig gefroren. Alle bestehenden Scalar-/Tile-Queries,
   BeforeTiles, Brush-/Block-Überspringen, Canonical Clear und Mutation
   müssen aus derselben Menge lesen. Alte V1/V2-Speicherung, alte
   Profilidentität und ungeänderte Legacy-Quittungskodierung bleiben
   ausdrücklich unverändert. Kein automatischer Save- oder Netz-Migrationspfad.
2. Eigenständiges `CompactFrostSnapshot` statt neuem Variant in
   `FrostTileState`/`ThawDelta`: neue explizite Profilidentität,
   Save-/Checkpoint-/Koop-Version und Verifikation von Zeilen/skalaren
   Blättern, kein stilles Aufblähen in Legacy-Marker. Bestehende pro-Aktion-
   Deltaquittungen bleiben auf tatsächlich geänderte Arbeit begrenzt.
3. Exakte analytische Flächen-/Regionsreconciliation über die maximalen
   Quadrate und vorhandene RegionPartition. Nur bei mehrdeutigen
   Regionsgrenzen rekursiv teilen. Neue kompakte Gesamtfläche numerisch
   stabil summieren; alte Summenordnung und bestehende Belege nicht
   rückwirkend verändern. Snapshotprüfung ist keine weitere Auszahlung.
4. Transportbegrenzungen, Guest-Story-/Checkpoint-Verifikation und
   Restore/Superset-Prüfung auf die tatsächlich ausgewählte kompakte
   Darstellung umstellen; alte V1–V2 und bestehende V6–V8 Zusatzkanäle
   nicht implizit überschreiben. Optionaler Story-Blick bei veraltetem
   Frost bleibt verborgen.
5. Native Rendering-/History-Pfade separat auf tatsächliche lokal relevante
   Kacheln begrenzen: aktuell wird bei Guest-Deltas ein globales Snapshot-
   History-Budget von 16384 Kacheln getroffen; die kumulative Render-
   Dirty-Menge kann bei 400000 eindeutigen Kacheln anstoßen. Ein
   kompakter Index allein behebt diese Pfade nicht.
6. Verbleibende kleine Restflächen im Kartenziel nicht mit visuell bereits
   erwachtem 98-%-Dorf verwechseln. Nächste tatsächliche unfreie Kachel
   liefert lediglich kanonische Suchreihenfolge, kein nächstes geografisches
   Ziel. Alle positiven Skalare und Restfläche bleiben echte Autorität.

## Belege und Restnachweis

Diese Quelle enthält Regressionen für sämtliche 4×4-Masken, doppelte
Einfügungen, beidseitige Zusammenfassung, fehlerhafte Restores,
Monotonie, exakte quadratische Partition, ungefüllten Cursor und
exakte lokale Schnitt-/Lückenabfragen über sämtliche Intervalle eines 8×8-Tests und
sechs Vollflächen bei echter feiner Auflösung. Der erste reine
Indexbaustein ist getrennt von laufenden älteren Froständerungen abgelegt;
die Einbindung in thaw.rs, Ausführung und vollständige Produktprüfung sind
noch ausstehend. Kein Test-/Laufzeit-/Performance-PASS in diesem Schritt.
E247/E248/E249/E250 bleiben offen.
