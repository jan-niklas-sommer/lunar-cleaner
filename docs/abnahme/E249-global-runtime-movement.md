# E249 – Gemeinsamer Solo-/Session-Bewegungsruntime

## Übergabe

`GlobalGameplayRuntime::step_movement_only(&mut self, terrain: &ForestTerrain, support: &WorldSupport, movement: MovementInput, dt_s: f64, obstacle: impl FnMut(DVec3,f64)->bool) -> Result<MovementStep,String>`

Optional `step_movement_only_with_evidence` mit identischer Eingabe, Rückgabe `MovementOnlyTick { movement, camera, grounded_distance_m }`. Kamerapose und Fußschrittentfernung kommen aus tatsächlich akzeptierter Bewegung, nicht aus Tastenstatus oder Netzpose. Beide Methoden verwenden das bereits vorhandene Player-Objekt und die Einstellungen; keine neue persistente oder replizierte Physik. Die Variante mit Belege ist die interne Implementierung der einfachen Methode.

Host- oder Session-Aufrufer liefert bereits gefilterte Eingabe, seine vertrauenswürdige Zeit und read-only Hindernisabfrage (true = blockiert). Fokus-/Shop-/Fahrzeugentscheidung bleiben beim Aufrufer. Separate Heat-/Shop-/Frost-/Economy-Autorität wird weder übergeben noch aufgerufen. Bewegungsfehler verwerfen in dieser Variante den ganzen Frame; Solo behält wie vorher bereits akzeptierte Bewegung/Heat-Belege bei späterem Fehler.

Gemeinsame Frameaufteilung, max. 4096 äußere Slices, bestehende innere Distanz-/Vertikal-/Zeitbegrenzung von GlobalMovement, Einmal-Auswertung von Blick- und Sprungdelta und ground-to-ground Akkumulation. Solo-Reihenfolge (Bewegung vor Heat, Heat-Clock, Shop am Ende) unverändert. Kein Eingriff in native Fahrzeug-Hooks.

## Fokusnachweis

`examples/forest_global_runtime_movement_cpu.rs`, direkt rustc mit vorhandenen Bevy-Artefakten, ohne GPU: **72/72 erfolgreich**, 51,81 s.

- Reale Försterhütte Seed 42: durch authored Portal zur Innenposition und zurück, 24,76424524 m Gesamtweg. Authored Wand blockiert; identische vollständige Bewegung/Kamera und Ground-Travel in Solo-/Sessionpfad bei jedem Frame.
- Reales Gelände Seed 95: 7 s Eingabezeit auf 0,2 s simuliert; exakt 1,20000000 m akzeptierte Bewegung und grounded distance; 0,43 m gebückte Augenhöhe. Sprung, Luftweg ohne Schrittentfernung, Landung und blockiertes natives Hindernis bei 0,08750000 m. Auch Nullzeit-Blick und beide API-Varianten verglichen.
- Seed 237: NaN/negative Zeit, ungültiger Blick und fremde Terraininstanz abgelehnt, unveränderte vollständige Player-Pose, kein Hinderniscallback.
- Kein Shopresultat, Heat-Receipt oder Raycast in Bewegungsframes; Frostsnapshot, Guthaben, Fläche und Toolauswahl unverändert. Die Bewegung-only API übernimmt gar keine Frost-/Economy-Referenz.
- Bestehender Solo-Test weiterhin erfolgreich: 44,700 m Bewegung, 31 echte Receipts, 0,309286178 m², 309286 Fortschrittseinheiten, Upgrade 1. Bestehende Fokus-/Shop-/Hindernis- und 288 Gebäude-Tests ebenfalls grün.

Rest-Gate: Aufnahme in tatsächliche globale Session-/Wire-Runner, Host-/Gast-Playtest mit Fahrzeugzustand, Schritt-Audio/Remote-Avatar und Integration der bestehenden Autoritäten. Kein GPU-, Audio- oder Mehrfenster-Nachweis behauptet.
