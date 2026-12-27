# E231 · Zeitlich faire Fahrzeug-Zapfreihenfolge

**Quellstand `770d0cd` ab `22dfb39`; zentrale CPU-Prüfung ausstehend**.
Reservierung E231-CORE-FAIR-CALLERS, ausschließlich
`src/vehicles/flame.rs`, `src/vehicles/ship.rs` und dieser Nachweis.
Die bereits zentral geprüfte [tatsächlich lieferfähige Quellenauswahl](E231-supply.md)
bleibt unverändert. Kein neuer Verteilungsdienst, keine neue persistente
oder replizierte Information, kein Gameplay-Preis-/Rate-/Reichweiten-
oder Physikwechsel, keine GPU-/Performance-Reihe.

## Konkretes bisheriges Restproblem und Grenze der Korrektur

E231-CORE-SUPPLY priorisiert echte lieferfähige Menge, danach Distanz und
stabile BuildingId. Bei zwei unabhängigen Quellen können beide Fahrzeuge
voll versorgt werden. Eine knappe einzige Quelle konnte aber noch immer
von derselben ersten `Fleet.all`-VehicleId in jedem Tick vollständig
beansprucht werden, obwohl ein weiteres berechtigtes Fahrzeug dauerhaft
am selben Anschluss wartete. Die vorhandenen autoritativen Caller
`flame::refuel` und `ship::charge_ships` bearbeiten jeweils eine eigene
Ressourcenart im `SimSet::Systems`, nach bestehendem Tickreset. Hier ist
keine Ausführung einer zweiten gleichzeitigen Simulation zulässig.

`SupplyTurn` ist nur ein **lokaler Bevy-Systemzustand** (`Local<...>`) je
bestehendem Caller. Kein neues repliziertes `Resource`, kein Save-/Wire-
Feld, kein weiterer Tickzähler oder Zeitsystem. Der Zustand hält lediglich
die letzte `SnapshotEpoch` und den `VehicleId` der letzten ersten
**tatsächlich positiv belieferten** Anfrage. Beim neuen Runden-/Save-
oder Snapshot-Epoch beginnt die Reihenfolge wieder stabil bei der
kleinsten gültigen ID. Die vorhandene Session lässt `SimSet::Systems`
nur bei autoritativen tatsächlich laufenden Ticks ausführen; eine
Gast-/Pausen-Render-Updatefrequenz ist kein Verteilungstakt.

1. Sammle vor der Request-Reihenfolge die passenden Fahrzeugarten mit
   zugeordnetem gültigem Fleet-Key, endlicher Position/Fahrtrichtung für
   die tatsächliche Support-Abfrage, gültigem endlichem Bedarf, endlicher
   Geschwindigkeit innerhalb der existierenden Versorgungsgrenze und
   tatsächlich zulässigem Bewegungsmodus. Ungültige Energie, voller
   Tank, nicht benötigte Fahrzeugart, fliegendes oder zu schnell
   fahrendes Fahrzeug erhalten keinen Anfrageslot. Legacy-Position bzw.
   E109-Volume-`work_ready`/-Stützrahmen bleiben die bisherige physische
   Grundlage; Gas-Legacy Bogenentfernung und echter Volume-Bodenkontakt,
   Schiff lädt nicht aus der tatsächlichen Flughöhe. Keine neue
   Lieferreichweite. Ein strukturell unerreichbarer oder erschöpfter
   Anschluss kann nach wie vor null liefern; ein solcher Versuch zählt
   gerade nicht als erfolgreiche Priorität.
2. Sortiere die gültigen `SupplyDemand`s nach stabiler `VehicleId` und
   beginne beim ersten Nachfolger der letzten erfolgreich ersten ID,
   ansonsten beim Beginn der Liste (Zirkel). Entfernte oder momentan
   ungültige IDs sind keine Plätze. Der Index wird aus den **aktuellen**
   gültigen IDs (`partition_point`) berechnet, nicht aus einer früheren
   Listengröße oder einem beliebigen Renderframe.
3. Durchlaufe alle Anfragen einmal, über exakt dieselbe bestehende
   Gas-/Strom-Request-API, mit dem realen verbleibenden gemeinsamen
   Quellenbudget/Vorrat. Nur positive tatsächliche Lieferung erhöht
   den Tank/Ladestand (höchstens Kapazität) und genau dieselbe tatsächliche
   Menge geht unverändert in den vorhandenen `MachineSupplyTick`.
   Unbenutzte Quellen werden nicht belastet, Übertragung bleibt
   Ein-Quellen-Request. Keine doppelte Gebühr/Versorgung, keine künstliche
   Quellenreservierung oder zweite Flow-Buchung.
4. Erst der **erste positive** Übertragungsnachweis dieses autoritativen
   Ticks avanciert den lokalen Cursor. Ein Tick ohne positiven Fluss,
   unerreichbarer/ungültiger Verbraucher, Gasttick oder vorhandene freie
   Quelle ohne Bedarf verändert den nächsten Prioritätsplatz nicht.
   Andere Verbraucher können weiterhin im gleichen Tick verbleibende
   Ressourcen oder unabhängige Quellen verwenden.

Fahrzeuge behalten den bisherigen automatischen Versorgungsvorgang auch
wenn sie unbesetzt aber sicher geparkt sind. Bei einem Gast-Disconnect
räumt das bestehende `Fleet::begin_vehicle_tick` den Fahrer und die alte
Fahrabsicht auf. **Keine** neue Spieler-ID-basierte Zapfberechtigung oder
Verbindungspflicht. Die Priorität ist an die beständige Fahrzeug-ID der
laufenden autoritativen Runde gebunden, nicht an den getrennten Client.
Ein geparkter früherer Gast kann seine gültige Fahrzeug-Versorgung
weiterhin erhalten, eine entfernte/volle/bewegte Maschine blockiert
sie nicht. Neuer Epoch verwirft den rein temporären Cursor; der tatsächliche
Tank und kWh-Vorrat kommen weiter aus dem echten geladenen/autoritativen
Zustand. Kein zusätzlicher Vorrat aus Reset oder Rejoin.

## Tatsächliche CPU-Systemtests vorbereitet

Zwei neue Tests führen **die wirklichen** `refuel`-/`charge_ships`-Systeme
in einer persistenten Bevy-`FixedUpdate`-Schedule aus (lokale System-States
bleiben dabei über Ticks erhalten). Die echten `GasPlugin`, `SolarPlugin`
und `MachinesFxPlugin` liefern die vorhandene Reset-/Publish-Logik;
`Fleet::begin_vehicle_tick` wird tatsächlich im Movement-Set ausgeführt.
Der Test konfiguriert die bestehende autoritative Reihenfolge der Sets und
nutzt keine Visual-Startup-/Update-Systeme und keinen GPU-Start. Kein
gefälschter Fuel-Transfer oder manuell gesetztes `MachineSupply`-Receipt.

Beide Testfälle verwenden dieselben realen TOML-Raten, stabile Fahrzeuge
ID10 (A) / ID20 (B), Quellen an tatsächlich gültigen Bodenpositionen.
Die Fahrzeuge stehen 24 m auseinander, jeweils rund 12 m vom ersten
Anschluss und rund 15,6 m vom zweiten. Beides innerhalb des vorhandenen
25-m-Radius, beide zunächst näher bei A. Niedrigere IDs 3 (ungültige
Geschwindigkeit) und 5 (physisch gültig aber tatsächlich außerhalb des
Versorgungsradius) dürfen keine Lieferungen und keinen eigenen
Prioritätsfortschritt erzeugen. Legacy nutzt die echte sphärische
Positionierung; Volume nutzt echte Seed42-`VolumeRound`/`IceWorld`, eine
explizit breitere 100-m-Starter-Flachzone ausschließlich als Fixture,
`tanks/ship` tatsächlich mit der vorhandenen E109-Supportberechnung
aufgesetzt und `work_ready` vor dem Test geprüft. Keine Veränderung der
produktiven Weltparameter.

- `e231_gas_real_callers_rotate_shared_source_and_use_both_independent_sources`
  (echter Unimog + Hovercraft, Gas-Reset und veröffentlichter `GasFlow`
  auf tatsächlichem Quellanschluss).
- `e231_power_real_callers_rotate_shared_storage_and_use_both_independent_sources`
  (zwei echte Schiffe, tatsächlicher endlicher `PowerNetwork.stored_kwh`
  Ausgangsvorrat 30 kWh als kontrollierte gespeicherte-Zustands-Fixture,
  keine Zellen in diesem isolierten Prüffall und damit keine neue
  Generation; `SolarPlugin::charge` führt weiterhin den realen
  Abgaberaten-Reset durch). Jede positive kWh im veröffentlichten Receipt
  muss der tatsächlichen Speicherabnahme und Fahrzeugenergie entsprechen.

**Assertions der vorgesehenen, noch zentral auszuführenden Regression**
bei explizitem 1-s-Testtick (nicht produktive Tickrate; die echten TOML-Raten
sind für diese Probe 2 L bzw. 1 kWh je Quelle):

| Tickfolge am selben einzelnen Anschluss | Tatsächlich erwarteter `MachineSupply`-Gewinner / Menge |
|---|---|
| vier stabile Ticks | A, B, A, B; je tatsächliches volles Tickbudget, beide je 4 L/2 kWh |
| Gast trennt Verbindung nach Tick1 | tatsächlicher Driver-Cleanup; geparktes B erhält Tick2 wie vorher gültige Fahrzeugversorgung |
| beide zu schnell | kein Transfer/keine neue Quittung, Cursor bleibt |
| beide wieder gültig, dann B zu schnell | A, A, keine falsche B-Buchung |
| B wieder gültig | B, A |
| echter neuer SnapshotEpoch nach A | A erneut als kleinste stabile ID (ohne Reset wäre B zuerst) |
| nichtautoritativer Gasttick, dann Host im selben Epoch | keine Bestandsänderung beim Gasttick; danach B |
| zweite unabhängige Quelle in Reichweite | beide derselben Tick-Schedule positive volle Menge; 4 L bzw. 2 kWh gesamt; beide echte Quellen genutzt |

Die Testfolge erzwingt identische echte Receipt-Map in Legacy und Volume.
Nach jedem positiven Host-Tick wird das `MachineSupply`-Publikat strikt
mit der erwarteten Gewinner-ID/Menge und der tatsächlichen Änderung
**aller** Fahrzeugtanks verglichen, einschließlich unveränderter
ungültiger/nicht erreichbarer Fahrzeuge. Bestand nie negativ/über
Kapazität. Gasfluss-Marker entsprechen tatsächlicher Quelle, Solar
Speicherabgang und Abgabebudget der echten gelieferten kWh; keine
Doppelbuchung und kein fiktiver Receipt beim Nulltick. Der zusätzliche
unabhängige Anschluss ist keine neue gemeinsame Ressource im
Produktionsschema, sondern ein normaler zweiter Fixture-Bau. Mit
beiden echten heute spezifizierten Raten sind die geprüften Zahlen
exakt darstellbare f64-Tickmengen.

`rustfmt` und `git diff --check` auf beiden reservierten Dateien bestanden.
Keine Rust-/Cargo-Ausführung durch diesen Worker; die beschriebenen Werte
sind konkrete Testassertions, noch keine bestandenen zentralen Ergebnisse.
Keine Aussage über native Disconnect-/Rejoin-/Mehrrechner-Sitzung aus
einem CPU-Systemtest ableiten. Keine zusätzliche GPU- oder Performance-
Probe initiiert.

## Fairnessumfang und weiterführende Vertragsgrenze

Für **eine dauerhaft stabile Gruppe zweier gültiger Verbraucher**, die
um eine tatsächlich lieferfähige einzelne Quelle konkurrieren, alterniert
die erste positive Gelegenheit; eine dauerhaft höhere Priorität aufgrund
bloß niedriger ID ist beseitigt. Auch ein leerer/ungültiger Versuch verbraucht
keinen Prioritätsturn. Bei einer einzigen Quelle gibt es weiterhin kein
pro Tick reserviertes halbes Budget: der zuerst berechtigte Verbraucher
kann die ganze tatsächlich mögliche Menge nutzen, der Rest geht an
die folgenden. Das ist zeitliche Gelegenheit, **keine** Max-min-Zuteilung
pro Tick, kein Beweis gleicher Gesamtmengen für unterschiedliche Bedarfe,
keine universelle Starvationfreiheit für wechselnde/gewichtete Netze und
keine Priorisierung verschiedener zukünftiger Ressourcen-/Auftragsklassen.

Der dokumentierte [E136/E213/E214-Vertrag](E231-supply.md#gemeinsamer-weiterf%C3%BChrender-vertrag-e136--e213--e214)
für echte Batch-/Reservierungslogik bleibt notwendig, wenn Anhänger,
Raffinerien und Logistikjobs hinzukommen: explizite stabile Consumer-/Job-ID,
Sammeln aller berechtigten Requests vor der einzigen gemeinsamen
Kapazitätsverteilung, atomare tatsächliche Verbrauchs-/Vorrats-/Receipt-
Buchung, gemeinsam definierte Priorität/Fairness und Save-/Rejoin-Vertrag.
Der heutige enge Fix ist kein zweiter Scheduler für diese späteren Tickets.
