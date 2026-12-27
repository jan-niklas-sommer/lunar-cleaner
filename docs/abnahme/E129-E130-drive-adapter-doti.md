# E129/E130 – tatsächlicher E109 Stationskontaktadapter

## Bestehende Aufgabenverteilung

Deltas einzeln integrieren, erst nachdem die tatsächliche Stationslaufzeit
E129/E130 (`fe12864`) sowie E211 (`fa846d0`, `0921472`) bereits zentral
integriert sind. Lokale Prerequisite-Cherry-Picks nicht übernehmen.

## Tatsächlicher Bewegungsanschluss

- Bestehendes E109-Support- und Swept-Verfahren bleibt Autorität. Optionaler
  Stationsadapter ergänzt ausschließlich das kanonische Kollisionsset des
  bereits bezahlten Stationsausbaus in `HomeBase`. Leere Ausbaumenge fällt
  bitgenau auf die vorhandenen Boden-/Flugabfragen zurück. Keine eingefügte
  Rampe, kein Ghost-Floor und keine Ersatzmodellierung.
- Signed Height des Stationsdecks wird korrekt in absoluten Planet-Radius
  übersetzt. Jede akzeptierte E109-Teilbewegung aktualisiert ihre tatsächliche
  vorige Aufstandsebene, über die auch alle Rad-/Treadproben dasselbe
  Deck-/Rampenprofil wählen. Dach, Pfosten, Werkbank sind keine Fahrbahn.
  Unter Deck bleibt der wirkliche Boden zugänglich; eine zu hohe Platte
  kann nicht als neue Stufe teleportieren. Unveränderte E109-Stufe, Neigung,
  Unebenheit, Wasser- und R4-Kleinkantengrenzen.
- Geometrische Broadphase nur in Nähe der vorhandenen Ausbausolids; die
  originale schnelle Startereis-Probe bleibt weit weg unverändert. Die bereits
  vorhandenen Kollisionsteile werden pro echter E109-Teilbewegung gegen
  die konservative reale Fahrzeug-/Roboterhülle geprüft. Die analytische
  Rampenstützebene ist erlaubt, ihre Unterseite und nichttragende Solids
  bleiben Hindernisse. Keine Raum-/Reservierungsbox als Ersatzcollider.
- Wirkliche Host-Mover für G-Klasse/Cessna, Unimog/Hovercraft und Raumschiff
  verwenden diesen Adapter. Im unmittelbaren Stationsbereich wird nur
  die akzeptierte autoritative Root-Pose dargestellt, nicht unter eine
  Plattform glättend auf altes E97-Eis projiziert. Alte Renderbewegung
  und Kontaktpfade außerhalb der bezahlten Station unverändert.
- E211-Authentifizierung und die bisherigen Steueraufträge bleiben erhalten.
  Reale Helfer-Rückwärts-/Detour-Proben und Roboter-Routen verwenden die
  gleiche E109-Prüfung. Robotertags ohne Feldauftrag können ausschließlich
  über das vorhandene `active_motion_goal` den tatsächlichen offenen,
  freigegebenen Hangarstellplatz physisch anfahren/verlassen. Pro Tick
  erzeugte lokale Ziele enthalten kein Save/Netz/Wallet und keine
  Besitzerduplikate. Cessna weiterhin manuell. Stationsplattform ist
  keine bestätigte Eisarbeitsfläche; der bestehende Arbeitszustand bleibt
  dort aus. Park-/Visual-Caches werden nur bei tatsächlich nahe liegender
  bezahlter Stationsgeometrie umgangen, außerhalb bleibt der E227-R4-Cache
  unverändert.

## Modellhüllen und Grenzen

E226-LOD0/1/2 der fünf tatsächlichen GLBs gelesen, Position-Accessor-Verts
inkl. aller Node-TRS in Root-Koordinaten transformiert, Minimum/Maximum nach
außen auf mm gerundet:

| Modell | Min XYZ (m) | Max XYZ (m) |
| --- | --- | --- |
| G-Klasse | -1.203, -0.002, -2.561 | 1.203, 2.843, 2.540 |
| Unimog | -2.499, -0.004, -3.577 | 2.499, 3.335, 3.090 |
| Cessna | -5.495, 0.002, -3.531 | 5.495, 3.066, 4.950 |
| Hovercraft | -5.000, -0.390, -5.177 | 5.000, 3.616, 4.045 |
| Raumschiff | -10.854, -0.636, -9.551 | 10.854, 5.245, 9.521 |

Die Stationshülle ist bewusst eine konservative Root-Box mit außen liegendem
Sicherheitsbereich für vorhandene gelenkige Fahrzeuganimationen, keine exakte
dynamische Mesh-Kollision und kein Beweis, dass jede Kombination durch jede
Tür passt. Cessna-Propeller-Schwenk und Robotermaße stammen zusätzlich aus
dem bestehenden E130-Echtmodellvertrag. Keine neuen Modell-/Texturdateien.

**StationDriveIntegration bleibt nicht ausgestellt.** Bezahlte Originale
Werkstatt/Hangar-GLBs, tatsächliche bewegte Tür-/Lift-Kollider und native
Vorher-/Nachher-/Rampendurchfahrten beider Spieler sowie realer Cessna-/Roboter-
Austritt müssen vor echter Freigabe mit importierter Geometrie bewiesen werden.
Dieser Adapter erzeugt keine Ersatzflächen und keine frei erfundenen
Türpositionskollider. Fehlende Originalassets erlauben weiterhin weder
neuen Kauf noch autonome Stationsfahrt oder unbestätigte Versorgung.

## Regressionspfad

`game::station_runtime::tests::e129_e130_real_e109_canonical_deck_contact_and_solid_sweep_contract`:
wirkliches E97-Seed-Layout mit kanonischer technischer Stationskollision
isoliert im RAM; tatsächlicher E109-Fahrzeug-/Roboterweg auf Deck,
analytische Rampenprobe, unter dem Deck kein Bodenteleport, tatsächlicher
Pfosten stoppt Sweep, keine global flache Terrainabkürzung an der Station,
kein echter Asset-/Kauf-/Routenstatus und keine autonomen Zieldaten bei
fehlenden Modellen. Parser, Cargo-Metadaten und Diff geprüft;
tatsächlicher CPU-Regressionslauf sowie native Prüfung zentral ausstehend.
