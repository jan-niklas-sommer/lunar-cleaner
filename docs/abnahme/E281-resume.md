# E281 - Wiederaufnahme: Baumkronen, Budget und HD-Bank

Basis `3e54a64d`, 29.12.2026. Nur der bestehende Checkout, keine neuen Builds/Testpakete. Bestehende [lokale E281-Belege](E281.md) und [globale Eiszapfenprobe](E281-global-tree-icicles.md) bleiben erhalten und gelten für den jeweils dokumentierten Stand/Assetbank.

## Konkrete noch offene Integrationsgrenzen

- Die tatsächlichen globalen Baumkappen werden aus der sichtbaren GLB-Geometrie und bestätigten Objektmarken abgeleitet. Sichtbarer Schnee auf Stamm/Ästen als Teil des GLB-Materials ist global noch nicht wie eine echte lokale Schneefläche abtragbar; bloße Umdeklaration des trockenen Holzmeshes als Schnee ist falsch. Das lokale Modell bindet `TreeSurface::Branch` und eigenen Frostzustand ein. Der globale Anschluss muss dieselbe bestätigte Objektmarke und echte Deckung verwenden, ohne zusätzliche Flächen-/Geldgutschriften und ohne Durchgriff durch massives Holz.
- Im globalen LOD-Wechsel wird die alte Kappe entfernt, bevor die budgetierte neue Kappe generiert ist. Niemals das alte Colliderobjekt in der neuen Szene behalten. Eine spätere vollständig atomare LOD-/Kappenübergabe erfordert einen Vorbereitungsplatz für die noch versteckte neue Szene; nicht mit einer zweiten Frost-/Simulationsinstanz lösen.
- Die freigegebene 18:23-HD-Bank (`0f0f728d`) verwendet dieselben kanonischen Modellpfade wie die alte Bank, aber andere Geometrie und `Ground/Holz/Laub`-Knoten. Eine alte, per Pfad ausgewählte Eiszapfentabelle beweist deshalb keine physische Auflage auf neuen Bäumen. Auch Autor-Kandidaten aus dem GLB-Manifest sind nur Suchpunkte. Tatsächliche ausgewählte Dreiecke/Auflageflächen, Holzkontakt, Stamm- und Wurzelradius pro LOD prüfen. Tote Bäume ohne Laub erhalten nicht einfach erfundene Kronenzapfen.
- Der lokale `TREES`-Artenpool, seine Reihenfolge und der Zufallsstrom bleiben stabil; neue kollisions-/auflagegebundene Bankdaten dürfen keinen neuen Platzierungsplan oder neue DecorIds verursachen. Globale Spieler-/Fahrzeugblocker sind derzeit pauschal; die gemessenen Collider-Radien und ihre gemeinsame Einbindung sind getrennte Arbeit, nicht als erledigt ausgeben. Bankidentität einmal aus exakt verifiziertem Paket lesen, nicht Dateiname oder neuer Pfad. Vor produktivem Wechsel E244-Stage/Verify und E281-Anker gemeinsam anschließen; keine automatische Save-Migration oder doppelte Objektmarke.

Die verbleibende native Probe (Laub-/Nadelbaum, gezielte lokale Schmelze, LOD, Rückkehr, Dach/Boden unverändert, Koop-Rejoin) wird in [der gemeinsamen Prüfliste](aufgeschobene-pruefungen.md) gebündelt. E281 bleibt offen.

## Quellfix dieser Runde

`vegetation_cap_geometry.rs::refine_progress` meldet, ob aufgrund des Budgets noch nicht alle vom Treffer betroffenen Dreiecke fein genug aufgelöst sind. `GlobalVegetationCaps` hält diese Restarbeit getrennt vom bereits übernommenen Objektmarken-Cache und wiederholt sie bei freiem globalem/Frame-/Kappenbudget. Bei ausgeschöpfter Kappengrenze erfolgt keine wiederholte Geometriesuche. Ein bereits bestätigter kleiner Treffer darf nicht unbemerkt an groben Dreiecksecken hängen bleiben. Zusätzlich erhält höchstens eine geeignete, bereits vorher vorhandene Ersatzkappe pro Frame Vorrang (maximal die Hälfte des Buildbudgets); alte Szene/Kappe wird wie zuvor entfernt, nie als fremder Trefferproxy behalten. Budget-/LOD-Wartezeit bleibt sichtbar in `CapStats`; eine völlig nahtlose atomare Neuzuordnung ist damit noch nicht nachgewiesen.

Regression `deferred_cap_refines_after_budget_returns` (0 -> 1 -> 4096 Vertices, danach idempotent) geschrieben, nicht ausgeführt. Nur Quellprüfung/Diff; keine neue CPU- oder native Abnahme.

## Vorbereitete HD-Bank-Vermessung

`tools/forest_owner_tree_geometry.py` liest die Git-Blobs aus dem exakten Pin, prüft zusätzlich die Manifest-SHA, klassifiziert die echte Holz-/Laub-Hierarchie, nutzt begrenzte Kandidatensuche und vorhandene E281-Auflage-/Holzprüfung. Drei stabile Slotnummern, tatsächliche LOD0-Basis in LOD1/2 unveränderlich, nicht unterstützte Slots explizit. Stammradius separat als statische Diagnose; keine Runtime- oder Collider-Abnahme. Der neue synthetische Test `tools/test_forest_owner_tree_geometry.py` ist geschrieben, nicht ausgeführt. Nur AST geprüft. Keine konkrete Geometriezahl ohne Ausführung behaupten; keine produktive Bank umgestellt.
