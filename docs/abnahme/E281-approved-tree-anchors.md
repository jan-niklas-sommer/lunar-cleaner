# E281 approved original woodland tree anchors / collision audit

**Status: CPU-Geometrieprüfung bestanden. Bevy-/GPU-Abnahme bleibt separat.**

Der Benutzer hat die in der Nacht erstellten, eigenständigen Originalmodelle aus `art/vegetation/` gewählt, nicht die als Claude-Paket generierten Alternativmodelle. Die alte lokale `TREES`-Tabelle in `preview_layout.rs` stützte sich ausdrücklich auf deren andere Geometrie. Die vorliegende Änderung berührt weder die Original-GLBs/Assets noch die getrennt bearbeitete Pfadregistrierung, den prozeduralen globalen Wald oder globale Spielautorität.

## Reproduzierbare Messung

`python -B tools/test_forest_tree_anchors.py` liest die **echten 21 Original-GLBs** (7 bestehende lokale Baumfamilien × LOD0/1/2), prüft ihre SHA-256 gegen die jeweilige Originalmanifest-Datei, Node-/Ground-Identität, Material- und Index-Puffer. Keine externen Python-Pakete, keine Boundingbox-Ersatzgeometrie. Die Original-GLBs enthalten ausschließlich den Ground-/Mesh-Node, keine eigenen Eiszapfen-Anker. Die echten Nadel-/Blatt-Flächenmaterialnamen stammen aus den jeweiligen ursprünglichen Generatoren (Birch-Shade und Oak-Tip sind Holz, nicht Blatt).

- Alter Anker: 10/18 originale XZ-Positionen treffen überhaupt keine tatsächliche Blatt-/Nadelfläche; **18/18** scheitern am vollständigen gemessenen Basis-Support. Einige bisherige Positionen liegen mehr als einen Meter unter der gewählten Originalkrone. Das ist keine stilistische Änderung, sondern ein reproduzierbarer Geometriefehler.
- Der deterministische Suchraster reproduziert die bisher gewünschten radialen Sektoren/Positionen als Präferenz, erfindet aber keine Oberflächenhöhe: echte baryzentrische Vertikalstrahlen bestimmen den tiefsten Kontakt. Die gewählte Eisbasis liegt in der geschlossenen Geometrie (orientierte Ein-/Austrittsflächen); Mitte und zwei Kreisringe mit je zwölf Stützpunkten prüfen den tatsächlichen Kegelbasisradius. Eine konservative Zylinderprobe findet keine Holzfläche oder Holzvolumen im herunterhängenden Bereich unterhalb der zulässigen Embed-Tiefe von 0,055 m. Die Originalmaße erlauben bei 17 Ankern einen Radius von 0,039 m; ein Birch-A-Anker benötigt eine tatsächlich unterstützte schmalere 0,030-m-Basis. Die gemessene Y-Koordinate ist direkt der Eisbasisursprung, ohne pauschale +0,03-m-Verschiebung. Alle 18 Anker werden mit den tatsächlichen f32-Runtimewerten und der Kegelbasis-Skalierung erneut validiert.
- Die drei Koniferen besitzen jeweils drei validierte, gemeinsam unterstützte Kontaktstellen über **alle drei LODs**. Die neu konstruierten Laubbaum-LOD-Flächen haben für ihre ausgewählten Sektoren keinen entsprechenden gemeinsamen 0,039-m-Kontakt. Für diese neun Eiszapfen wird nur der nachgewiesene LOD0 angezeigt. Eine separate untergeordnete `CanopyIceSupport`-Visibility-Gruppe bleibt bis zur aktiven/abgeleiteten Baumgeometrie verborgen und beim jeweiligen nicht unterstützten LOD geschlossen. Sie greift nicht in den bestehenden `LocalIcicle`-Melt-Anker oder seine Sichtbarkeit ein; eine geschmolzene Eisspitze wird nicht durch LOD-Umschalten wieder sichtbar. Vererbte Sichtbarkeit wird vor der vorhandenen Bevy-Visibility-Propagation gesetzt (LOD-Auswahl bereits vor Transform-Propagation). Der SceneContact-Ray ignoriert dadurch versteckte Geometrie. Die neue Gruppe erhält dieselbe Baumtransformation. Anzahl und Ziehung der drei Eiszapfen-Längen bleiben pro Familie erhalten, damit kein zusätzlicher RNG-Strom entsteht.
- Kollision: echte verbundene Hauptstamm-Dreiecke über Materialgrenzen mit Ground-Vertex am Root-Ursprung, plus alle nicht übersteigbaren unteren Wurzel-/Stammkontaktflächen. Die Szene verwendet eine einfache skalierte Stammkreis-Kollision, nicht die gesamte weiche Kronenbreite; die Messung verwendet den physischen Spielerbereich `LOW_STEP=0,20 m`, `BODY_HEIGHT=1,74 m` und bisherige Baumskalierung 0,90–1,50. Radius ist das Maximum über alle 3 LODs, auf den nächsten Zentimeter **aufgerundet**; Spieler-Radius 0,30 m und Zufallsskalierung bleiben unverändert. Separate höhere seitliche Äste werden nicht zu einem vollen hohen Stammkreis verbreitert. Diese konservative Stammkorrektur kann geringfügig bestehende Abstand-/Platzierungsergebnisse verändern; keine neue Verteilungsregel.

| Baumfamilie | bisheriger Radius m | gemessenes Maximum m | neuer Radius m | Eiszapfen |
| --- | ---: | ---: | ---: | --- |
| pine_a | 0,24 | 0,15400 | 0,16 | 3, LOD0/1/2 |
| pine_b | 0,31 | 0,23067 | 0,24 | 3, LOD0/1/2 |
| pine_sparse | 0,24 | 0,16735 | 0,17 | 3, LOD0/1/2 |
| birch_a | 0,22 | 0,26290 | 0,27 | 3, LOD0 |
| birch_b | 0,27 | 0,40539 | 0,41 | 3, LOD0 |
| broadleaf_canopy | 0,38 | 0,52584 | 0,53 | 3, LOD0 |
| dead_tree | 0,31 | 0,43204 | 0,44 | keine (blattlos) |

## Ergebnis

```
E281_APPROVED_TREE_ANCHORS species=7 source_glbs=21 anchors=18 all_lod=9 lod0_only=9 old_center_misses=10 old_disk_failures=18 max_embed_m=0.053363 min_ground_clearance_m=0.310070 manifest_hashes=true runtime_table_exact=true no_sampled_wood_clip=true
```

Die aus den tatsächlich geladenen GLB-Daten deterministisch abgeleitete Tabelle entspricht exakt der getrackten Rust-Tabelle. Geringste modellbezogene Hangfreiheit nach Auswertung der maximalen 0,45-m-Eisspitze, kleinster Wurzelskalierung und 0,025-m-Erdversatz: 0,31 m über dem eigenen Ground-Root (kein Beweis für jeden schrägen Terrainpunkt). Die Stütz- und Freiraumprüfung ist eine dichte diskrete Geometrieprobe, kein erschöpfender kontinuierlicher Volumen-SAT-Test. Aktive Bevy-Szene, LOD-Visibility-Reihenfolge/Materialshader und visuelle Beurteilung im tatsächlichen Spiel wurden hier nicht ausgeführt. Native Abnahme/Integration bleibt beim zentralen Team.

**Zusätzlicher realer Entry-Typecheck bestanden:** Auf origin/main `51eaa38f` einschließlich der genehmigten Originalpfad-Registrierung `forest/nature/...`, normal in den isolierten Test-Worktree integriert, wurde `cargo check --locked --offline --example forest_planet_play -j1` mit vorhandenem E-Drive-Target, Dev-Debug=0 und Incremental=false erfolgreich ausgeführt (9,26 s, 23 bestehende Warnungen, Exit 0). Ein zunächst im Sparse-Checkout fehlendes getracktes Compile-Time-Artefakt `assets/studio/ground/detail.bin` wurde materialisiert; keine Code- oder Assetkorrektur war dafür nötig. Damit ist auch die tatsächliche Bevy-Scheduler-Registrierung typgeprüft, nicht jedoch ein GPU-/Spielfenster ausgeführt.
