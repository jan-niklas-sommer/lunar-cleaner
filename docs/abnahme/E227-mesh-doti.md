# E227: lokaler Schmelzrand und Schnittstelle des produktiven Eis-Materials

Basis `d3528ec`. Gilt nur zusammen mit den separaten E227-Natur- und Shaderpaketen. Das Ticket bleibt offen.

## Exakter Meshpfad

Die bisherige 40-cm-Ausschnittbeleuchtung galt nur den senkrechten Wänden. `exact_patch_mesh_with_plan` rekonstruiert jetzt an echten Abtragsgrenzen jeder betroffenen oberen Eisfläche einen geneigten Kragen. Vier gemeinsame E97-Säulen liefern die lokale Kontur; die bestehende weiträumigere Wandableitung glättet die Beleuchtung. Jeder betroffene Deckel wird durch eine einzige stratifizierte Dreiecksfächer-Fläche ersetzt, nicht überlagert. Das Zentrum bleibt auf seiner echten Höhe, die obere Lippe fällt um maximal 0,70 mm weich ab; alle Schichtwände benutzen dieselbe monoton höhenabhängige Randabbildung. Keine seitliche Verschiebung: selbst ein steiler Schacht darf durch die Darstellung einen radialen Treffer nicht meterweit auf den Boden umlenken. Feld-/LOD-Schnittkanten bleiben kanonisch, Höhen an asynchron gestagten Patch-Außenkanten bleiben fest. Kein neuer Nachbarjob, Speicherstand, Netz- oder Gewinnzustand, Collider, Skirt oder Owner. Unberührte Patches bekommen weder zusätzliche Dreiecke noch eine Randtabelle.

E229 Seed42 Hex0, vier Patches (33,11) bis (34,12), zwei echte E97-Receipts. Bestehende stufenweise Veröffentlichung und Vergleich gegen Vollaufbau bleiben; hinzu kommen echte Strahlen auf die benachbarte Schulternähe und die Mitte derselben hohen Säule. Erwartet: Schulterrückgang >0,20 mm; beide Kontaktabweichungen <1 mm.

## Materialadapter

Binding 101 bleibt Start/Anzahl pro Hex in **Markern**. 102 enthält 4 vec4 pro Marker: Grundposition+Freiradius, Farbwert+Stufe, Modellart+Autorenradius+Modellhöhe+cos(Yaw), Bodennormale+sin(Yaw). Unter-Eis-/Freigabezustand kommen aus dem E104-Manifest, nicht aus prozedural erfundenen Objekten. Obergrenzen unverändert 32 je Feld/4096 insgesamt. Binding 103: lokale Nahdistanz in Metern, Detailstufe, Optik aktiv, maximale Höhe der tatsächlich hochgeladenen verdeckten Modelle. Vorhandene lokale Sichtweiten 35/70/120 m steuern 8/16/26 m Nahoptik; E99-Cheap begrenzt auf 8 m. `EISPLANET_E227_LEGACY=1` deaktiviert Geometriekragen und E227-Materialoptik für den Vorher-/Nachher-Vergleich (getrennter Prozess, gleiche Kamera/Seed).

## Prüfung und Grenzen

`rustfmt --edition 2024 --check src/planet/volume_view.rs`, `git diff --check`. Zentrale Laufprüfung im **kombinierten** Candidate: `cargo test --locked --offline --bin eisplanet e229_real_incremental_corner_normal_halo_matches_full_rebuild -- --nocapture` und `cargo test --locked --offline --bin eisplanet e227_optics_records_are_bounded_and_stable_across_profiles`. Keine separaten parallelen GPU-Läufe. Eine native Schräg-/Bewegungsansicht, Modell-Sichtprobe und gemessene Frametime/VRAM sind damit nicht vorweggenommen. Keine neue Topologie an weit entfernten E96-Naturstufen und kein geglättetes Ersatzvolumen. Bei Feldgrenzen erhalten angrenzende Chartpolygone denselben optischen Datensatz nur, wenn der Radius die endliche gemeinsame Kante wirklich erreichen kann; eine gezielte CPU-Regression prüft das am Fünfeck. Native Kandidaten genießen Vorrang vor optischen Kopien, die bestehenden Caps bleiben absolut. Es entstehen keine zusätzlichen Weltobjekte.
