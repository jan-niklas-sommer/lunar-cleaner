# E269 – aktuelle bedingte Career-Prognosen (Quellstand, keine Abnahme)

Der bisherige `forest-career-forecast/1` mit seinen vier historischen Modi,
Standardstrategien und den 42.000 konditionierten Läufen aus
`E250-20261229-economy.md` bleibt unverändert interpretierbar. Der neue additive
`current_conditional_profiles`-Abschnitt (`forest-career-current/1`) ist eine
**separate Quellprognose**, kein neuer gemessener Receipt, kein Balancing-Patch.
Diese Erweiterung wurde noch nicht ausgeführt. Preise/Leistungen aus dem
getrackten `assets/balancing.toml` werden nur gelesen, nicht verändert.

## Tatsächlich ausgewählte Verträge

- `combined_station_v7`: Normal+HD+Station+Industry+Storage und separat
  gewähltes lokales Solo-Jetpack. Genau ein m²-Konto, eine Flotte, keine
  Gastrolle. Maschinenbau: Kapazität und Verbrauch, nicht Tempo/Breite.
  Robotik: nur Anfahrt vor `reached_route`, nicht m²/s auf der Arbeitsbahn.
- `compact_host_v15`: tatsächlich nicht-HD Compact Extended Host mit
  konfigurierter Wärme und verpflichtender Topologie; 1P heißt Host **vor**
  Gastbeitritt, nicht Solo. 2P heißt von Anfang an verbundener Gast. Neue
  Topologie (auch die Entdeckung des Gasfelds) im verbundenen Modus gesperrt.
  `compact_host_fleet_v15` modelliert zusätzlich die explizite V6-Host-Flotte,
  keinen Gastfahrer. Maschinenbau und Robotik bleiben Host-seitig gesperrt;
  Geologie und Plasma beachten Voraussetzungen/echte Verbraucher.
- Beide aktuellen Verträge wählen `ResearchProfileSource::Balancing`, nicht
  die historische Standalone-Kampagne. `playtest_kompakt` ist kein anderer
  Name für den Compact-Weltraster-Modus, und seine Tageslänge ist nicht die
  akzeptierte eingefrorene Standard-Industrieumgebung. Andere Kampagnen werden
  in den aktuellen Modi ausdrücklich blockiert. Historischer Vergleich bleibt.
- Gäste erhalten als ausdrückliche **Modellpolitik** `hauch`, `v9` (direkt) oder
  `v10` (alle 14), nie automatisch den stärksten Host-Wert: je eigener
  maximaler zugelassener, gemeinsam bezahlter Besitz; keine simulierte
  Equip-Generation, ACK-Freigabe, Schuss-/Kontakt- oder Netzlaufzeit.

## Endliche Ressourcen und Arbeit

- Kein kostenloser passiver Geldstrom. Ein Euro pro tatsächlich neuer
  Modell-m² gemäß Quelle, keine wiederholte Gutschrift des Altflächenanteils,
  einmalige Kaufereignisse, dasselbe Teamkonto, keine Storyboni, kein altes m³.
- Pro kleinem/großem Roboter höchstens ein bezahltes Exemplar und explizit
  0–64 manuell neu zugewiesene Aufgaben je Typ. `RobotScene::make_route`
  verwendet ein 7×7-Muster mit Halbbreiten-Abstand. Das Modell nimmt nur
  einen ausdrücklich frischen/disjunkten Anteil der nominellen 4w×4w-
  Hüllfläche an. Tatsächlicher Boden, kollisionsfreie Position, Geometrie,
  kontinuierliche Überlappung und Berechtigung werden nicht vorgetäuscht.
  Anfahrt hat keine m², danach Arbeit aus Breite×Tempo×Permit×Fresh,
  endliche Neubefehlszeit, keine unbegrenzte Arbeit auf derselben Patchfläche;
  bei Fahrt/Laden bleibt der Roboter stehen. Kein erfundener Energiepreis.
- Speicher/Jards nur unter explizit angenommenem echten physischen Standort;
  ein bezahlter leerer Speicher, ein später angekoppeltes bezahltes Panel,
  realer Mindestabstand und gekappte 16m native Linklänge. Die stetig
  integrierte bedingte Sonneneinstrahlung folgt `daylight_core.rs` mit
  tatsächlicher eingefrorener Periode, Phase und Deklination. Breiten- und
  Längengrad sind ausdrückliche Annahmen, **nicht** aus Seed oder Grafik
  gemessen. Eingelagertes kWh und Überlauf getrennt, nie über Quellkapazität.
- Stromabgabe nur beim ausgewählten Solo-Storage-Vertrag, unter angenommenem
  echt unterstütztem Rückkehrstandort im Versorgungsradius, geparkt/ausgestiegen.
  Nur schon am Zeitpunkt der Rückkehr verfügbarer Speicherstrom; maximal
  Quelle/Fahrzeug-LadekW, danach seriell fehlende kWh zum echten Tarif.
  Kein paralleles Gratis-/Tarifladen, keine Zukunftsenergie, keine Cash-Gutschrift.
  Fahrzeugkauf lädt echte Basiskapazität; Maschinenbau-Kapazitätszuwachs ist
  zunächst leer und wird erst bei tatsächlicher Modell-Ladung nutzbar.
- E275 `waldflotte.route` diskrete Pulse, realer Rückkehr-Energiereserve und
  aktuellem Ladezustand; nur vollständige Einsatz-/Rückkehr-/Ladezyklen,
  max. 2048 je Verlauf, danach Handarbeit (im Bericht sichtbar). Bei
  unvollständigem Horizont kein erfundener Teilertrag. Lade-Wallet darf erst
  mit Modellarbeitsgutschrift bezahlt werden, sonst keine Route. Kaufzeit,
  Partnerfahrt und Bedienung sind bedingte Durchschnittsszenarien, keine
  zeitgenaue Spielsitzung. Keine zwei gleichzeitig steuerbaren Fahrzeuge.
- Gas: nur ausdrückliche hypothetische bekannte, erreichbare Quelle nach
  tatsächlicher Scannerreichweite/Rang, ein bezahlter Anschluss und optional
  eine bezahlte Pipeline in m; Nennkapazität L/s, **null simulierte Abgabe**,
  kein erfundener Verbraucher/Kraftstofferlös. Jetpack nur bezahlter
  Transport-Meilenstein nach einem weiteren Werkzeug, keine zusätzliche Wärme.

## Reproduzierbare spätere Prüfungen – nicht auf Jans PC gestartet

1. `python -B tools/simulation/test_forest_career.py` (alte und neue
   Quellregressionen; bisherige Discovery-Importfalle des Altmoduls vermeiden).
2. `python -B tools/simulation/forest_career.py --campaign balancing --mode combined_station_v7 --mode compact_host_v15 --mode compact_host_fleet_v15 --guest-equipment v10 --seeds 1000 --html <gewünschter-Bericht.html>`
   ergibt bewusst **nur** gepaarte Bedingungsvergleiche. Hauch/V9 separat
   mit den gleichen Seeds wiederholen. Keine neuen historischen Messbelege.
3. Ziel-/Horizon-/Standort-Stresstest mit begrenzten Aufgaben und tatsächlichen
   Speicher-/Ladeszenarien, Gas optional, identische Seeds; Guthaben, Kosten,
   m², Energie und alle Sperren im JSON/HTML prüfen. Ohne Standort keine
   Robot-/Bau-/Flottenarbeit; bei verbundenem V15 kein neuer Topologiekauf.
   Reale E250-Prüfung mit aktuellem Solo-V7 und zwei PCs V15: echte aktuelle
   Story-/Wallet-/Receipt-/Garage-/Storage-/Robot-/Equip-Frontier liefern;
   ungeklärte native Ergebnisse bleiben offen. Historisches Receipt `/1`
   ist für die neuen Rollen absichtlich nicht zulässig. Keine empirische
   Kalibrierung ohne neue, genaue Quellen-/Rollen-/Capability-Belege.
