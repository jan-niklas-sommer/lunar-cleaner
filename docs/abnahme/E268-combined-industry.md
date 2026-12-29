# E268 / E269 - gemeinsamer Originalstations- und Industrie-Owner (Schema 6)

**Stand:** isolierter, statisch gepruefter Source-Kandidat. Keine native Aktivierung,
kein Build, keine Tests, keine neue Bewilligung von Modellen oder Save-Abnahme auf
diesem Rechner. Die bisherigen E268/E269/E249-Gates bleiben bestehen.

## Ein Owner, genau eine optionale gemeinsame Auswahl

- `ExtendedSessionOwner::prepare_combined_station_profile` ist ein separater
  vorbereitender Einstieg: Normal-Solo, Original-Homebase/HD-Trees, Original-Fleet,
  dieselben eingefrorenen Research-/Stationspreise und tatsaechliche Industrie- sowie
  Storage-Power-Terme, inklusive bestaetigter Weltzeit und Statistik. Industry muss
  explizit `true` sein. Der bisherige Station-Einstieg bleibt auf Industry `false`.
- `FrozenBindings` prueft alle tatsaechlichen Terms. Die Kombinationsidentitaet
  traegt den neuen Domain-Tag `forest-normal-station-industry-storage-v1`, danach
  dieselben originalen Normal-/Station-/Bank-Bindungen. Kein Guest/Host-Profil,
  kein Umdeuten alter Slots, kein Sandbox. Keine Preis- oder Balancing-Aenderung.
- Dieselbe bestehende `PreparedStationProfile`/`PreparedExtendedSession` und
  `finish_station` ergeben genau einen Bridge/Wallet/Frost/Story/Time/Research/
  Industry/Garage-Lebenslauf. Der eine `SharedExternalLedger` bleibt die Autoritaet
  fuer jeden echten Kauf, Rang, Lade- und Stationsbeleg. Keine Wiederholung von
  Debits beim Restore. Kein zweiter Tick/zweites Inventar.

## Format und Abnahmegrenzen

V3 = sieben Sektionen; V4 = sieben + Storage; V5 = sieben + Station unveraendert.
V6 = sieben + **Storage, Station** in genau dieser Reihenfolge, je eigene bestehende
Maximalgroesse, zwei zusaetzliche Laengenwerte statt einem. Die vorhandene Compact-
Extended-Huelle benutzt denselben Parser/Encoder und eigene bereits vorhandene
Compact-Identity; auch dort keine automatische Formatmigration. In der alten
Huelle lediglich +8 Bytes maximale Rahmengroesse fuer die zweite Sektion. Der
kanonische Ledger leitet Stationstage und Storage-/Garage-Belege ab, die beiden
Sektionen bleiben nur die vorhandenen separat verifizierten Domaenen. Die bisherige
atomare Validierung und monotone Nachfolgerpruefung gelten weiterhin fuer beide.

`CombinedStationIndustryRead` leiht die **echten** World-/Source-/Frame-/Station-
Terms, Building-, Robot-, Gasfeld-Tabellen und denselben Frost. `ExtendedSceneWitness`
fordert `confirmed_combined_station_industry` fuer detached Restore und Capture,
zusaetzlich `confirmed_live_combined_station_industry` fuer Capture und Freigabe.
Beide Default-Implementierungen lehnen ab, selbst bei leeren Tabellen. Die alten
separaten Einzelbeweise bleiben zwingend. Keine Freigabe anhand eines Flags,
einer Statik oder eines hypothetischen Yard. Erst echter Depot-/Solar-/Gas-/Pipe-/
Cable-/Robot-Nachweis gegen die eingefrorene Originalstation und alle reservierten
Baubereiche sowie wirkliche aktuelle Publikation erlauben Combined-Save.

Der alte `StationActivationProof::from_actual_native_read` verweigert Combined.
Nur `from_actual_native_combined_read` kann nach derselben normalen Station, Fleet-
und aktuellen HD-Kollisionspruefung und beiden Combined-Witnesses die gleiche
quarantaenierte Autoritaet freigeben. World, Source, bestaetigter Frame, Ledger-
Lebensdauer und explizites Profil bleiben gebunden. Solange der native Anschluss
nicht vorhanden ist, startet oder speichert das neue Profil nicht.

## Native Anschluss / noch zu pruefen

- Explizite eigene Moduswahl und eigener Slot; aktuelles V5/Compact-V5 bleiben
  unberuehrt. Nur tatsaechlich ausgewaehlte Combined-Profile und echte Planbytes.
- Yard-Anker aus tatsaechlichem `NormalHomebasePlan::base().frame.origin`, niemals
  der alte Villagemarker. `NormalHomebasePlan::blocks_unrelated` (Originalbasis,
  Rampe, beide vorgesehenen Fluegel, echte Zugangstrasse) fuer neue Industry-
  Placement-/Cable-/Pipeline-/Robotroute und detached Topologie nutzen, nicht als
  erfundene Solid-Collider; tatsaechlich vorhandene Station-/Base-COL bleiben echt.
- Gas-Katalog/Roboter und sonstige originale Daten tatsaechlich laden, erhaltene
  bezahlte Industry- und Station-Rows vor Eingabefreigabe exakt einmal live
  publizieren und die kombinierten Read-Witnesses implementieren. Auch beim
  stationsweisen Ausbau die bestehenden Industry-/Robot-Envelopes und station-
  eigenen Sicherheiten weiter pruefen. Kein UI-Kauf bei fehlender echter Szene.
- Bestehender positiver Owner-Tick muss exakt einmal Industry/Storage und Fleet
  abwickeln; keine parallel laufende Engine. Realer Save/Continue mit Werkstatt,
  Hangar, Ranks, Gas, Solar/Speicher/Flotte und Robotroute; misslungener Restore
  bleibt atomar. Alte V3/V4/V5 und Compact-V5 ablehnen sofern der Combined-Slot
  explizit ausgewaehlt ist, und umgekehrt.
- Source-only Framing-Regression `distinct_legacy_and_combined_section_layouts`
  trennt beide optionalen Sektionen bei V6 sowie alte V3/V4/V5 in beiden Huellen;
  fehlende Sektion und falscher Schema-Tag werden abgelehnt. Noch nicht ausgefuehrt.
  E250/kollegiale echte CPU-/native Pruefung umfasst zusaetzlich das kombinierte
  Profil/Digest, beide Storage-/Station-Framing-Varianten, Witness-Fail-Closed,
  Original-Szenen- und Progressionsmatrix, Restore/Successor und reale Physik.
