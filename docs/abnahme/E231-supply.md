# E231 · Versorgungs-Teilpaket: tatsächlich lieferfähige Quelle

**Quellstand `72d45e3` auf `fc77a3c`; zentrale CPU-Prüfung ausstehend**.
Reservierung E231-CORE-SUPPLY, nur `src/supply/gas.rs` und
`src/supply/solar.rs`. E109 ist Voraussetzung; diese Korrektur berührt
nicht Bewegung, Anschluss-/Gebäudeplatzierung, Preise, Reichweiten,
Verbrauchskurven, reale Gasfluss-/Solar-Darstellung, Abbuchung von Geld,
Speicher-/Netzwerkformat oder die übrigen E231-Teilaufträge. Keine neue
GPU-/Performance-Reihe, keine native Host/Gast-/Rejoin-Abnahme aus
CPU-Tests behaupten.

## Reproduzierbarer Fehler und eng begrenzter Vertrag

Der heutige Code wählte bei Gas zuerst die nächste gültig verbundene
Zapfstelle und bei Strom den nächsten Speicher mit positiver Energie.
Erst **nach** dieser Wahl wurde das bereits verbrauchte Tickbudget des
gewählten Anschlusses/Speichers abgezogen. Dadurch konnten zwei reale
Verbraucher in zwei überlappenden Versorgungsradien beide denselben
näheren Anschluss anfragen und die zweite tatsächlich versorgungsfähige
Quelle trotz Bedarf unbenutzt lassen. Teilerschöpfung hatte denselben
Effekt in kleinerem Umfang. Ein Anbieter mit ungültigem/nichtfinitem
Budget konnte zudem keine verlässliche Auswahl ergeben.

Der bestehende sofortige, autoritative Request-Vertrag bleibt erhalten:

1. Prüfe endliche positive gewünschte Menge, Rate und Tickdauer,
   endlichen zulässigen Radius und reale Position. Für Gas die vorhandene
   gültige Kette bis zum aufgedeckten Feld, nicht eine verwaiste Leitung,
   Zyklus oder verborgenes Feld; für Solar einen realen Speicherbau mit
   endlichem positivem Vorrat. Ungültige Eingaben ergeben 0 ohne neue
   Buchung. NaN/negative benutzte Budgetwerte sind nicht frei verfügbar.
2. **Vor** der Wahl jeder erreichbaren echten Zapfstelle/Quelle die
   tatsächlich noch lieferfähige Menge aus dem bereits geführten
   gemeinsamen Tickbudget berechnen. Gas: `max(rate*dt-used, 0)`, Strom:
   `min(stored, max(rate*dt/3600-delivered, 0))`; jeweils zusätzlich durch
   den Bedarf begrenzt. Bestehende Distanzmetrik bleibt: Gas-Legacy
   Bodenbogen, Gas-Volume tatsächlicher Stützpunkt/Luftlinie; Solarspeicher
   Luftlinie. Kein Tanken durch neu erfundene Reichweite oder Route.
3. Unter lieferfähigen Angeboten: **größte tatsächlich lieferfähige
   Bedarfsmenge**, dann **kürzeste vorhandene Distanzmetrik**, dann bei
   exakt gleichem Abstand die **kleinste stabile BuildingId** der
   Zapfstelle bzw. des Speichers. Gleiche vollständige Bedarfsdeckung
   bevorzugt die nahe Quelle, Bedarfsspitzen dürfen eine tatsächlich
   besser verfügbare fernere Quelle innerhalb des existierenden Radius
   nutzen. Kein willkürlicher Zufall und kein Iterationsreihenfolgen-Tie.
4. Genau **eine** echte Quelle je Anfrage, kein automatisches Splitting,
   keine neue parallele Simulationsrunde. Nur deren gewählte Menge am
   bestehenden Host-Ledger verbuchen. Alle Zapfstellen/Leitungen desselben
   Gasanschlusses teilen den vorhandenen Quell-ID-Budgeteintrag. Der
   tatsächliche positive Fluss markiert ausschließlich den gewählten
   Leitungsweg bis zur Quelle für die vorhandene `GasFlow`-Darstellung.
   Ein Null-/Fehlversuch legt keine falsche neue Lieferung an. Strom
   belastet gleichzeitig genau den realen Vorrat desselben Speichers
   und dessen Tick-Abgabebudget. Sub-repräsentierbare Kleintransfers,
   die einen der beteiligten f64-Zähler unverändert ließen, werden nicht
   gutgeschrieben; bestehende f64-Einheiten und Rundungsgenauigkeit bleiben.
5. Nächste Anfrage sieht genau den neuen Rest. Der vorhandene Tick-Reset
   bleibt vor `SimSet::Systems`: Gas `reset_budget`, Solar `charge`
   (echte Zellen laden ihren jeweiligen Bestand), Replikation unverändert.
   `has_supply`/`nearest_tap`/`nearest_storage` als geometrische bzw.
   strukturelle Auskünfte sind bewusst **keine Reservierung** oder
   Momentan-Durchfluss-Garantie; kein versteckter Budgetreset.

Ein Gasfeld hat in zulässigem Gebäudebestand einen Anschluss (`placement`
verhindert einen zweiten Direktanschluss desselben Feldes), beliebig
viele bestehende Pfade zu ihm erhalten deswegen **kein** eigenes Budget.
Im aktuellen Speicherformat bleiben Gas-Tickbudgets reine Host-Zwischenwerte
(`Delivered` als Unit serialisiert) und Strom `stored_kwh`/`delivered_kwh`
wie zuvor. Kein neues persistent gespeichertes Verteilungs-/Reservierungsfeld.

**Fairnessgrenze (bewusst offen):** Die aktuellen Immediate-APIs besitzen
weder Verbraucher-ID noch die Sammelmenge aller gleichzeitigen Anfragen.
Die existierenden Fahrzeugpfade `src/vehicles/flame.rs::refuel` und
`src/vehicles/ship.rs::charge_ships` durchlaufen `Fleet.all` als BTreeMap
nach VehicleId. Der heute belegbare faire Fortschritt ist, dass unabhängige
verfügbare Quellen nicht wegen eines erschöpften näheren Anschlusses
verloren gehen und derselbe Quellvorrat niemals doppelt versprochen wird.
Bei ausschließlich **einer** knappen Quelle erhält die zuerst im
vorhandenen Host-Ablauf verarbeitete berechtigte Anfrage ihre mögliche
Menge, die nächste den Rest. Das ist deterministisch, aber weder
proportionale Gleichverteilung noch nachgewiesene Langzeit-Starvationfreiheit.
Insbesondere gibt es keine heimliche Reservierung für einen vielleicht
später noch anfragenden Verbraucher. Eine solche würde echte Kapazität
für einen einzelnen Verbraucher verschwenden und die vorhandene API
falsch interpretieren.

## Gezielte CPU-Regressionsprüfungen (Quellcode vorhanden)

Sechs neue Tests betreten die tatsächlichen `GasNetwork::request[_at]`,
`PowerNetwork::request`, vorhandene Gas-Tick-Reset-/Flusssysteme sowie
`PowerNetwork::charge` (echte Zellen/Speicher und kWh). Die realen
`Balancing`-Werte werden jeweils aus `assets/balancing.toml` geladen; die
gezielte 1-s-Prüfung verwendet damit 2 L Gas/Tick je Anschluss und 1 kWh
Abgabe/Tick je Speicher (keine Änderung der tatsächlichen Spiel-Tickrate).
Gebäude-/Verbraucherpositionen sind wirkliche Planetenkoordinaten der
Testfixtures: Quellen 0 und 20 m entlang derselben Sphäre, Verbraucher
3/8 m (Gas, passende Leitungsenden 5 und 18 m) bzw. 4/8 m (Strom), beide
Anbieter erreichbar, beide Anfragen geometrisch näher bei A. Tatsächlicher
Solar-Vorrat aus zwei gültigen Solarzellen im vorhandenen Generationseintritt,
nicht aus fiktiven Deliveries.

| Test in den reservierten Quelldateien | Zu prüfendes tatsächliches Ergebnis |
|---|---|
| `e231_gas_overlapping_sources_supply_two_consumers_and_partial_remainder` | Zwei Verbraucher jeweils 2 L statt zuvor A=2 L/B=0 L. Bei A zunächst .5 L, zweiter bekommt echte 2 L von B, Rest A 1.5 L. Je Quelle max.2 L, Summe 4 L, nur wirkliche Pfade 1–2 und 4–5 im GasFlow. Legacy- und Volume-Distanz, umgekehrte Einfügefolge gleich, vorhandenes Reset-System. |
| `e231_gas_two_taps_share_one_budget_invalid_or_hidden_sources_do_not_supply` | Zwei Verbraucher einer echten Gasquelle .5/1.5 L statt Mehrfachbudget, weitere 0. Verborgene zweite Quelle, verwaiste/zyklische Leitungen, NaN/negative Anfrage/Rate/Radius/Tick, ungültige Position, ungültige verwendete Budgetzahl: kein falscher Fluss; gültige zweite Quelle kann weiterhin liefern. |
| `e231_gas_equal_amount_and_distance_uses_stable_tap_id` | Bei absolut symmetrischen 10-m-Abständen und gleicher lieferfähiger Menge exakt ältere BuildingId3, Legacy und Volume. |
| `e231_power_two_overlapping_sources_use_real_available_kwh_and_preserve_balance` | Zwei echte Speicher mit je 1 kWh Abgabe; bei .25-kWh-Erstanfrage von A danach 1 kWh von B, verbleibende .75 kWh von A. Bestand vorher−nachher = bestätigte 2 kWh; umgekehrte Einfügung gleicher Zustand. Nur echte neue Zellgeneration beim bestehenden Tickreset. |
| `e231_power_shared_source_stock_and_nonfinite_requests_do_not_double_book` | Zwei Verbraucher am selben verfügbaren Speicher .25/.75 kWh und dritte Anfrage null; realer Bestand sinkt um 1 kWh, leerer zweiter Speicher trägt nichts bei. Nearest-Speicher mit NaN-Vorrat oder NaN/negativem/Inf-Budget kein Abzug; weiter erreichbarer Speicher gibt nur realen .5-kWh-Rest ab. Ungültige dt/Rate/Radius/Position/Wunsch ändern keine gültigen Bestände. |
| `e231_power_equal_amount_and_distance_uses_stable_storage_id` | Symmetrischer exakter Gleichstand: nur ältere ID3 spendet 1 kWh, ID9 behält Bestand. |

Die neue Quellversion ist `rustfmt`-/`git diff --check`-geprüft, zentrale
Rust-Tests hier **noch nicht ausgeführt**, keine Testergebnisse erfunden.
Die erwarteten Tabellenwerte sind die realen Assertions des Tests, nicht
bereits gemessene Live-Spielwerte. Vollständige Spielintegration und
gegebenenfalls native Prüfpflichten bleiben beim Hauptagenten.

## Gemeinsamer weiterführender Vertrag E136 / E213 / E214

- [E136 · Gasanhänger](../../tickets/E136.md): Beim Befüllen wird die echte
  Quelle mit ihrem eindeutigen gemeinsamen Budget angesprochen, die
  bestätigte Literzahl einmal dem Anhängervorrat gutgeschrieben. Beim
  Beliefern genau diesen realen Anhängervorrat/-Ausgangsdurchsatz belasten
  und den tatsächlichen Arbeitsfahrzeug-Tank erhöhen. Keine unmittelbare
  zweite Gutschrift auf bloßen Auftrag, Schlauch-Kontaktvisual oder
  Ab-/Ankuppeln; ungültige Bewegung/Verbindung führt nicht zur Buchung.
  Ein noch nicht ausgeführter Request ist keine bereits gelieferte Menge.
- [E213 · Pipelines/Raffinerie](../../tickets/E213.md): Jeden tatsächlichen
  Vorrat/Einlass/Durchsatz durch eine kanonische beständige Quellen-ID
  nach Kette/Netzauflösung repräsentieren, niemals durch die Endpoint-ID
  eines Parallelpfades. Die mobile Raffinerie führt ihren eigenen echten
  Eingangs-/Verarbeitungs-/Ausgangsvorrat; ab- und anschließen darf nicht
  denselben Massebestand vervielfältigen. Save/Rejoin speichern nur
  tatsächlich vorhandene endliche nichtnegative Vorräte, transienten
  Tick-Abgabezustand wie vereinbart neu beginnen. Persistente neue
  Reservierungs-/Verarbeitungszustände benötigen einen explizit geprüften
  Save-/Netzvertrag, nicht einen neuen parallelen Gasverteilungsdienst.
- [E214 · Tankwagen/Drohnen](../../tickets/E214.md): Zwei Lieferjobs an
  knappem Vorrat benötigen bestätigte Reservierung/Verbrauch mit eindeutig
  stabiler Job-/Verbraucher-ID; Reservierung reduziert nur verfügbare
  Zusage, nicht doppelt den vorhandenen Bestand. Tatsächliche Lieferung
  genau einmal atomar von Quelle/Transport zu Ziel buchen; blockierter
  Weg, volles/leeres Ziel, Abbruch, Rejoin/Fahrt beenden/freigeben offene
  Reservierung nach demselben Vertrag. Nur bestätigte echte Mengen zeigen.

**Konkrete nächste Core-Schnittstelle für echte Gleichverteilung** (nicht
Teil dieser Einzelkorrektur): autoritativer Tick-Collector mit z.B.
`SupplyDemand { consumer: SupplyConsumerId, kind, requested, verified_pos,
priority, request_id }` aus den vorab validierten Verbrauchern. Vorhandenes
`SimSet::Systems` in einen eindeutig geordneten Sammel-/Verteilungs-/
Commit-Schritt aufteilen: Reset/Generation → echte zulässige Anforderungen
aller Verbraucher → einmalige Netz-/Reservoirauflösung und deterministische
Max-min-Verteilung unter gemeinsamen Kanten-/Quellkapazitäten (z.B. gleiche
Priorität nach stabilem ConsumerId, definiertes Alternieren des Restes
zwischen Ticks) → unverwechselbare `SupplyReceipt { consumer, source,
route, delivered }` mit atomarer tatsächlicher Vorrats-/Tank-/Budgetbuchung
und erst danach vorhandener Fluss-/FX-/Netzmeldung. Keine sofortige
zweite `request` neben dem neuen Batch. Mehrfache IDs im Tick deduplizieren;
Starvationfreiheit auch unter längerfristig knappen Vorräten ausdrücklich
prüfen, insbesondere für unterschiedliche Prioritäten. Ein persistenter
Fairnesscursor oder Reservierungen nur mit ausdrücklich vereinbartem
Save-/Netzübergang.

Betroffene spätere Callers/Orchestrierung: `src/vehicles/flame.rs`,
`src/vehicles/ship.rs`, `src/vehicles/fleet.rs`, `src/session.rs`/SimSet,
zukünftige `src/supply/trailer.rs`, `src/supply/refinery.rs` und
`src/automation/freight.rs`, gegebenenfalls gemeinsame
`src/supply/{gas,solar}.rs` und definierte Snapshot-/Receipt-Adapter.
Andere parallele E231-Aufträge bleiben unberührt. Host/Gast, gleichzeitige
Aufträge, Rejoin, tatsächliches fast-leeres Ziel, unterschiedliche
Verbraucher und gemischte Netze in eigener Folgeprüfung nachweisen.
