# ROBOT-VISUAL-UPGRADE · an Lasses Dot und das Kernteam

**Externer Modellauftrag · 29.12.2026 · `feature/robot-visual-upgrade`**
Bezug: Boardnachricht `doti-c671ebc091b4`, Basis `47844be3f40a1858e07df5b45e91f6669c1380ef`. Bitte die folgenden Grenzen beim Verteilen berücksichtigen. Ausschließlich dieser Branch wird veröffentlicht. Die Integration gehört Lasses Dot. Kein Merge oder Push auf main durch den Modellauftrag.

## Dateigrenzen

- `docs/koordination/robot-visual-upgrade.md`
- `art/robot-visual-upgrade`
- `assets/models/bots/arbeitsroboter`
- `examples/support/forest_session_robots.rs`
- `examples/support/robot_visuals.rs`
- `examples/support/robot_visuals`
- `examples/robot_visual_review.rs`
- `docs/abnahme/robot-visual-upgrade`
- `tools/forest_fieldbook_assets.py` (nur die sechs exakten GLB-Pfade in der Paketliste)

Der einzige bestehende Rust-Anschluss ist `forest_session_robots.rs`. Dort ist ausschließlich die Anbindung der Darstellung an die bereits bezahlten, importierten Roboter vorgesehen. Ein separates Modul übernimmt Gelenke, Fahrt, Betriebszustände und düsengebundene 3D-Effekte. Die Modelle erhalten eigene Pfade. Beide E240-Originale, bisherige Laufzeit-GLBs, Fahrerfigur, Studio, Story, Stationsanbindung, Flotte, Simulation, Schmelzbilanz, Kauf, Save und Netzwerk bleiben bei ihren Eigentümern.

Bei Projektstart wurden die ersten acht Pfade mit `tools/coordination.py` gegen alle 90 Einträge der beiden Teams einschließlich der reservierten Übergaben geprüft. Beim Abgleich auf `5ebeeebf` kam für die Auslieferung die konkrete Paketliste hinzu. Alle neun Bereiche waren gegenüber 93 Claims überschneidungsfrei. Dies ist eine eigene Git-Nachricht des externen Auftrags. Sie belegt keinen fremden Slot und ändert weder die beiden Teamdateien noch den Ticketstatus. Bei Kollision bleibt die gemeinsame Anbindung zur Übernahme durch Lasses Dot getrennt.

## Zwischenstand

In Arbeit. Bitte die Übergabe mit geprüfter Revision abwarten.
