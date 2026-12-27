# E124 produktiver Produktionsbericht

## Berechnung und Spielanbindung

- Das bestehende E123-Volumen-/Geldjournal bleibt die einzige Quelle. Team- und
  persönliche (eigene Handarbeit + tatsächlich beim Beleg gesteuertes Fahrzeug)
  Zeitreihen besitzen bis zu 120 Sekunden sowie 120 aggregierte Minuten. Die
  persönliche Zeitleiste benutzt dieselbe Beobachtungszeit; deren separate
  Arbeits-/Stillstandszeit zählt nur tatsächlich anwesende Spieler. Persönliche
  Geldwerte bleiben echte E101-Receipt-Anteile, kein zweites Portemonnaie.
- Das genaue verbleibende Gesamtvolumen kommt nicht aus Feldprozent oder
  Hochrechnung. Ein einzelner kündbarer Hintergrundjob regeneriert für alle
  tatsächlichen geodätischen Felder die exakte E96-Materialbilanz in mm×Zellen
  mit `StrataBaseline::initial_field`. Der E97-Buchungsmaßstab ist genau
  `grid.area_m2(hex) / initial.cells`. Keine Welt-Voxelallokation, kein
  zusätzlicher Generatoralgorithmus, keine per-Frame-Gesamtberechnung.
- Der Hintergrundindex hält maximal 100.000 Felder (E97-Rastergrenze). Nach
  Fertigstellung werden vorhandene reale E101-PaidFields in maximal 256
  Feldschritten pro Tick abgeglichen; neue bestätigte Receipts aktualisieren
  die betroffenen Blätter eines Summenbaums in O(log n). Das Restvolumen je
  Feld entsteht aus ganzzahliger Restmasse, nicht durch Subtraktion zweier
  riesiger Gesamtwerte. Exakt Null nur bei tatsächlich keiner Restmasse in
  allen Feldern. Bei verpasstem Receipt: erneut bounded reconcile, bis dahin
  unbekannt. Epoch-Wechsel bricht alten Worker ab; alter Worker wird erst
  nach Ende eingesammelt, kein zweiter Worker parallel. Kein GPU-Lauf.
- Solange keine vollständige echte Bilanz vorliegt, keine ETA. Bei fehlender
  Messdauer, instabiler Leistung und Stillstand bleibt der bestehende
  geglättete 30s-Filter mit expliziter unbekannter Restzeit. Flächenlegacy
  bleibt im richtigen m²-Modus.
- Produktiv über vorhandene `ProductionStatsPlugin`-Registrierung:
  `production_report_v1` ist **transient**, niemals Savebestandteil.
  Pro bestätigter Simulationssekunde höchstens eine Veröffentlichung, zusätzlich
  bei erstmalig bekannter/ungültig gewordener globaler Restmenge. Bericht
  begrenzt auf 32 produktionsrelevante Maschinen, zwei Spieler, drei begrenzte
  Zeitverläufe, maximal 64 echte Ausrüstungs-/Ausbaumarker. Teamwerte und
  persönliche Summen bleiben vollständig; weitere Maschinen sind weiterhin
  als nicht einzeln sichtbar erkennbar. Eigene Deserialisierung verwirft
  unbekannte Version, nichtfinite/negative Werte und inkonsistente Bins.
- Gast nutzt ausschließlich den tatsächlich über die bestehende
  Replication-Vorpüfung eingebauten Hostbericht, keine lokale Produktion.
  Bindung an die lokale Snapshot-Epoche, exakte Host-Welt/Mode-Identität,
  tatsächlichen bestätigten Volumentick und Receipt-Sequenz; mehr als drei
  Simulationssekunden alter Bericht, falsche Welt, falsche lokale Epoche oder
  fehlende Verbindung zeigen unbekannt statt alte Zahlen. Kein paralleler
  Netzwerkkanal. Identische aktuelle Builds erforderlich.
- Native vorhandene Lunex-Buchseite zeigt jeweils echte Team- oder
  Personenhistorie; Team-Werkzeug-/Ausbaumarker sind als solche beschriftet.
  Gast-Tabsteuerung wird beim ersten bestätigten Bericht aufgebaut und bleibt
  bei späteren Berichtsupdates bestehen (kein Fokusverlust). Ohne gültigen
  Bericht fehlen diese Tabs. Bestehende Garage/Upgrade-Anzeigen nicht
  verändert. Deutsch/Englisch und kompakte Graphen nutzen die vorhandene
  E124-Renderstruktur.

## Regressionen

Neuer tatsächlicher CPU-Pfad
`stats::production::tests::e124_exact_generated_remaining_and_confirmed_transient_guest_report`:
Seed 44, echte E96-Basis, Vergleich aller echten initialen Feldmassen;
tatsächlicher E97/E101-Beleg, realer Hintergrundjob und paid-field
Abgleich; genaue unabhängige Summe der Restmassen. Tatsächlicher
`Replication::encode_all/prepare_changes/install_changes`-Transport eines
Transient-Reports, belastbare Grenze, kein Save-Tag, tatsächlich rekonstruierte
Gastvolumenbasis, gleiche Teamwerte, individueller Host-Abtrag und null
phantom guest contribution, veraltete/falsche lokale Epoche und ungültige
Version abgelehnt. Vorherige E123/E124-CPU- und native UI-Regressionen bleiben
bestehen.

Rustfmt-Parser, `git diff --check` und Cargo-Metadaten erfolgreich.
Der neue Rust-Pfad und die native Sichtprobe sind vor echter Abnahme zentral
auszuführen. Kein eigener Cargo-/GPU-Lauf; keine Aussage über native FPS oder
Dauer des vollständigen realen 2000m-Planetenindexes ohne Messung.

## E124/E123 â€“ Lesbares echtes Produktionsjournal (2026-12-27)

- Der reale bestÃ¤tigte Zeitverlauf steht unter dem Ãœberblick, noch vor
  Maschinen-, Garage- und Stationsdetails. Zwei native Zeitbereichstasten
  Ã¶ffnen jeweils das reale Sekundenfenster oder das vorhandene Minutenarchiv;
  Team/Host/Gast bleiben mit demselben Datenbesitzer verbunden. Kein neuer
  Simulations- oder Wire-State, nur der lesende `minute_history_for`-Zugang.
- SÃ¤ulen zeigen tatsÃ¤chlich gemessenen Abtrag pro realer Zeitspanne getrennt
  nach direkt und Restschmelzung. Variable Zeitspannen, echte MesslÃ¼cken
  (schraffiert/unbekannt, nicht Null), Null-Linie, verstÃ¤ndliche Achse und
  Vollzeitbreiten. Werkzeugwechsel und Ausbau erhalten unabhÃ¤ngige Marker,
  deren Ãœberlagerung nicht einen davon verschluckt; nicht sichtbare frÃ¼here
  Marker werden ausdrÃ¼cklich benannt. Minute und Sekunde verwenden die
  tatsÃ¤chlichen Bins, keine interpolierten Forecast-Daten.
- Restmenge und geschÃ¤tzte Zeit basieren weiterhin auf der vorhandenen exakten
  bestÃ¤tigten globalen Restmasse und dem bisherigen stabilen Teamtempo;
  Spieler- bzw. Archivwahl verÃ¤ndert diesen Nenner nicht. Unbekannte oder
  unstabile Werte bleiben sichtbar unbekannt. Maschinen ohne SchmelzgerÃ¤t
  (GelÃ¤ndewagen/Cessna) sind nicht als leere HeizgerÃ¤te gekennzeichnet.
- Deutsche/englische Zahlendarstellung, echte responsive native Chart-Nodes
  und unverÃ¤nderte TastenentitÃ¤ten bei regelmÃ¤ÃŸigen Werten/Sprachwechseln;
  Tab-Fokus, native Tasten und bestehende Garage-/Stationsfunktion bleiben.

Gezielte CPU-Regressionen: `e124_real_chart_gap_width_axis_markers_and_archive_minutes`,
`e124_native_filter_focus_language_and_chart_nodes_at_narrow_and_ultrawide`,
`e124_transport_vehicle_is_not_mislabeled_as_empty_melter`. Dazu die bisherigen
E123-/E124-Report- und produktiven Pause-/FokusprÃ¼fungen. Parser und Diff-Check
hier erfolgreich; zentrale Cargo-AusfÃ¼hrung und echte Native-Sichtabnahme
noch erforderlich, keine behauptete native Pixel-/FPS-Abnahme.

Sichtpfad: getrennte markierte Review-Welt gemÃ¤ÃŸ E112-Nativfixture, regulÃ¤res
`--solo --volume --campaign` (kein Sandbox/Gratisbudget), zunÃ¤chst Produktion
mit echtem Abtrag und Stillstandsphase. Pause â†’ Produktion; in 1280Ã—720 und
3440Ã—1440, DE/EN, per Tab/Enter bzw. Controller beide Zeitbereiche und
Teamansicht prÃ¼fen. FÃ¼r echten Minutenverlauf >120 Sekunden bestÃ¤tigte
Simulation, sonst ehrlicher noch leerer Archivzustand. Sichtabnahme umfasst
Chart/Legende/Achsen, Scrollen zu Maschinen und Werkstatt, tatsÃ¤chliche
MesslÃ¼cke vs. gemessene Null, unverÃ¤nderte Team-Restmenge und Schaltfokus.
