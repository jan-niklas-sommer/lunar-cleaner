# E128 – gemeinsamer fünfspuriger Forschungsbaum

E113 liefert die eingefrorenen `CampaignSettings::forschung` mit fünf typisierten Preis-/Wirkungskurven. E128 ergänzt ausschließlich **Teamzustand und versionierte Freischaltungstopologie**. Keine zweite Währung, Preisdatei, neue thermische Formel oder Änderung bestehender Werkzeug-/Fahrzeug-Upgrades. In E113 ist kein Prerequisite-Feld definiert; die folgende stabile Typstruktur ist deshalb Teil von `TREE_VERSION=1`, nicht ein verstecktes Preisprofil.

## Fachlicher Vertrag

Jeder Pfad hat Basisrang 0 (Faktor 1) und drei buchbare Ränge 1–3. Rangfolge zwingend; ergänzende Querverbindungen:

| Forschungsweg | Zusätzliche Voraussetzungen (neben dem eigenen Vorgängerrang) | Genau einmal anzuschließender Faktor |
|---|---|---|
| Thermodynamik | keine | allgemeine Wärmeleistung als vorhandenes Spielangebot |
| Geologie | keine | Scanner-Reichweite, separat Rohstoff-/Ertragsfaktor |
| Maschinenbau | Rang 2: Thermodynamik 1; Rang 3: Geologie 1 | Tank-/Speicherkapazität, separat Antriebseffizienz |
| Robotik | Rang 1: Maschinenbau 1; Rang 2: Maschinenbau 2; Rang 3: Thermodynamik 2 | Routen-/Arbeitsablaufeffizienz |
| Plasmatechnologie | Rang 1: Thermodynamik 1 + Geologie 1; Rang 2: beide 2; Rang 3: Thermodynamik 3 + Maschinenbau 2 | fiktiver Plasma-Schmelzprozess |

Die Kurve wird direkt aus dem eingefrorenen gewählten Profil gelesen, kein kumulatives Multiplizieren der Ränge. Mehrere benannte Verbraucher desselben Pfads erhalten den gleichen Faktor und dürfen ihn nicht für dieselbe Rechnung nochmals multiplizieren. Alles sind **optionale** Freischaltungen; kein Zwangsforschungsweg vor erster Benutzung des Basisspiels. Der Graph wird vollständig auf Knoten, Vorgängerkanten, Duplikate, unbekannte Kanten und Zyklus geprüft.

Jedes Angebot `ResearchState::quote(&Ledger, ResearchNode::new(track, rank))` liefert Zielrang, aktuellen Rang, exakten Preis (auch zur Vorschau), alten/neuen Faktor und konkrete fehlende Voraussetzungen. Der aktuelle Geldstand wird über `Ledger::affordability` bewertet, nicht eine neue UI-Währung. `ResearchState::purchase` verlangt eine **konkrete Zielstufe**, nicht den Auftrag „einmal nächsthöher“. Der Host prüft Rolle und verbundenen Spieler, exakte Stufe und Voraussetzungen erneut; erst dann schlägt er über das vorhandene `Ledger::buy(OrderId, price)` zu. Kein Geld wird durch die Forschung direkt gesetzt. Gleichzeitig in Auftrag gegebener gleicher Zielrang kostet genau einmal, der zweite bekommt einen kostenlosen Zustand `AlreadyOwned`. Ein Wiederholungsauftrag liefert `replayed=true` und `charged=0`; alte/geänderte Order-IDs werden verworfen. Die bestehende Ledger-Auftragsprüfung deckt unterschiedliche Fachbereiche ab. Das UI darf aus einem Receipt keine zweite Auszahlung/Buchung ableiten.

## Zentraler Anschluss (E114, E120, produktive Integration)

- `pub mod research;` in `src/economy.rs` einbinden. Für eine neue Kampagne `ResearchState::from_frozen(&CampaignSettings)` aufrufen; für Alt-/Legacywelten ohne Kampagnenprofil nicht automatisch Forschung freischalten. Dieser Teilauftrag schreibt keine zentralen Dateien und fügt keine eigene Netzwerk-/Save-Nachricht hinzu.
- E114 kann `ResearchState::snapshot()` als separate typisierte Branch im Kampagnen-Save und Host-Snapshot aufnehmen. `ResearchSnapshot` hat Schema- und Baumversion, Profil-ID, exakte typisierte Regelbestätigung und fünf stabile Ränge. Beim Laden **zuerst detached** mit `restore(&stored_campaign_settings, snapshot)` prüfen, niemals Tages-TOML oder Gastpreise verwenden. Abweichende Regeln, unbekannte Version, unmögliche Ränge/Voraussetzungen verwerfen, bevor irgendeine produktive Resource installiert wird. Keine Walletkopie im Snapshot.
- In bestehender Autoritäts-Queue ausschließlich authentifizierten `OrderId` aus der akzeptierten Action verwenden; Payload darf weder Absender-ID noch Sequenz bestimmen. Host ruft `purchase(&mut Ledger, role, &Players, ResearchRequest { order, target })` im deterministischen Simulationsschritt auf, liefert Receipt/Snapshot über bestehende Replikation. Gast-UI sendet nur Anforderung, nie direkte Ressourcenschreibzugriffe.
- Bei Gastwechsel alte Inbox-Eingaben verwerfen. Anschließend `research.forget_player_orders(id)` **zusammen** mit bestehendem `Ledger::forget_orders(id)` aufrufen. Forschung und Geld bleiben unverändert. Verbindungssequenzen gehören wie beim Ledger nicht ins Save. Positiver Orderguard erfasst je Spieler max. einen letzten Forschungsauftrag; globale Cross-Subsystem-Duplikatprüfung bleibt im Ledger.
- E120/Lunex: `all_nodes()`, `ResearchTrack::locale_key()`, `prerequisites(node)`, `quote` und `effects()` sind die einzige Quelle für Knoten, Pfeile, Preise, Sperrstatus und Vorher/Nachher-Effekt. Teamzustand aus Host, deaktivierte Knöpfe mit konkreten Voraussetzungen/Geldmangel; Gast wartet auf echte Antwort. Lokalisierte Texte/Stile in dessen Zuständigkeit.
- Gameplay-Verbraucher: Wärmeangebot vor der einmaligen E97-Materialeffizienz; Scanner tatsächlich dieselbe Reichweite für Treffer/Anzeige; Ertragsfaktor bei E101-Bilanz und Quittung (historische Auszahlung nie nachträglich ändern); Tank-/Antriebsfaktor in tatsächlicher Kapazitäts-/Verbrauchsberechnung ohne automatische Tankauffüllung; Roboterroute im bestätigten Bewegungs-/Routensystem; Plasma als eigener bestehender fiktiver Materialprozess, **nicht** allgemeiner Wärmefaktor zweimal. Diese produktiven Verbraucher benötigen jeweils versionierten Save-/Netz- und Machtbalance-Abgleich; dieses Paket verändert sie bewusst nicht.

## Prüfplan

`cargo test --locked --offline --bin eisplanet e128_ -- --nocapture`

Tests erzeugen echtes Teamgeld aus `LedgerPlugin::RoundSetup` (nur explizit konfiguriertes Testszenario-Startkapital), kaufen über echte Ledger-Aufträge und prüfen Geldabbuchung, unveränderte Einnahmen/Abschlüsse. Zwei getrennte Spezialisierungen bei Seed 42: Thermodynamik 1+2 bzw. Geologie 1+2, exakt konfigurierte Faktoren bis Rang 2 und inaktive andere Zweige. Das ist zunächst ein **Faktor- und Wallet-Nachweis**, keine gemessene reale Schmelzrate oder Wirtschaftszeit. E113 Standard und kompakt: alle 15 Knoten topologisch durch echte Kauftransaktion erreichbar und endlich positiv bepreist; künstlichen Zyklus ablehnen. Parallelkauf, Retry, wiederverwendete Order-ID aus anderem Fachbereich, Zielrangsprung, fehlendes Geld, nicht verbundener Gast, Guest-Rolle. Snapshot-Roundtrip, unpassendes Profil/unmögliche Stufe/Prämisse/Version abweisen und neue Gastsequenz nach Übergabe prüfen.

Konkrete offene Abnahme: E114 angeschlossene produktive Save/Load- und Rejoin-Prüfung, E120 Lunex-Ansicht und Eingaben, reale verwendete Faktoren und tatsächlicher Spielzeitvergleich auf demselben Seed. E194 Langzeitbalancing ohne erfundene Metriken. Keine visuelle oder Koop-Abnahme aus Modul-CPU-Tests ableiten.
