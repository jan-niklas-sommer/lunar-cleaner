# E267 - Analytischer Vollkachel-Receipt fuer E248

Der bestehende Autoritaetsadapter gibt nun die tatsaechliche gepaarte
E243-BeforeTiles-Aufnahme an PreviewStory / RegionPartition weiter. Nur wenn
diese Aufnahme den konkreten Tile-Key als pristine (vorher kein gespeicherter
Tile) belegt, das Delta den Tile als Clear meldet, der aktuelle autoritative
Frost denselben Tile wirklich als Clear bestaetigt und die vorhandene exakte
Block-Owner-Pruefung einen einheitlichen RegionOwner beweist, wird analytisch
aggregiert: E243s exakte sphaerische Kachelflaeche, edge^2 veraenderte Zellen und
FULL_FROST * edge^2 entfernte Skalarstufen. Gemischte Vorzustaende, unklare
Regionsgrenzen und fehlende Belege bleiben im bisherigen zellweisen Pfad.
Delta-Raster, doppelte Keys, Flaechen-/Zell-/Skalarbilanz, Kapazitaeten, direkte
Auszahlung, Quellenfrontier und Milestone-Ledger bleiben unveraendert geprueft.
Der alte generische Callback besitzt keine Vollkachel-Berechtigung.

Die Berechnung und Abrechnung bleiben ein einziger bereits bestaetigter
Receipt, kein neuer Waermeauftrag. Nur exakte Latest-Replays werden akzeptiert:
bei aelteren gespeicherten zellweisen Summen kann der echte gepaarte Zeuge
noch einmal in den originalen zellweisen Rechenpfad gehen, ohne unscharfen
Vergleich oder erneute Buchung. Das bestehende Story-Snapshotformat bleibt
unveraendert. Keine Aenderung an Welt, Mechanik, Ticketstatus oder Balancing.

Quellregressionen (nicht ausgefuehrt): `paired_pristine_uniform_tiles_match_cell_partition_and_require_real_witness`
belegt den schnellen Pfad ueber die tatsaechlich gepaarten Vollkacheln sowie
Mixed-/Regions-Fallback, vergleicht exakte Skalarschritte und numerische
Flaechen mit der alten Zellauswertung und verwirft falschen Nachzustand,
fremden Vorzeugen und manipulierte Zellzahl.
`paired_full_tile_receipt_replays_exact_old_or_new_latest_ledger` deckt
alte Snapshot-Replays, neue Replays und keine doppelte Progression ab.

Offen: gemeinsame CPU-/Native-Abnahme E267/E250, reale breite feine
Fahrzeugquittungen, die E256-Laufzeit-/Speicherwerte und vollstaendige
Host/Gast-Replikation. Keine Tests, Builds oder GPU-Laeufe ausgefuehrt.
