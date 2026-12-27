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
