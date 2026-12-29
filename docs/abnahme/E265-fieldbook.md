# E265 – bestehendes Lunex-Feldbuch für Waldplanet (Quellstand)

Kein zweites Menü und kein Legacy-MenuPlugin. `FieldbookPlugin` bleibt opt-in;
ohne `ForestBookAccess` funktioniert die alte Studio-Vorschau wie bisher.
Der echte native Session-Owner kann die Ressource aus bestätigtem Status
setzen: Fortsetzen, Speichern, Verlassen, private Join-Datei und Busy.
Die UI selbst startet keine Welten, schreibt keine Saves, gibt kein Geld aus.

- StartSolo/Host/Resume/Purchase und ReducedMotion bleiben bestehende FieldIntent.
- ForestBookIntent: Continue, Pause, Save, Leave, JoinPrivateFile. Join im
  produktiven Pfad nimmt ausschließlich eine private Ticket-Datei als Pfad,
  nicht den 128-bit Zugangscode im Bild. Konkrete Dateilesung/Scope-Validierung
  liegt beim bestehenden Session-Own­er, keine tokenhaltigen Logs.
- `hide_for_gameplay()` erst nach tatsächlicher Start-/Resume-Bestätigung;
  UI-Root wird entfernt und Fokus freigegeben. Escape sendet Pause; nativer Owner
  präsentiert erst nach tatsächlichem Pausen-Gate `Page::Pause`. Speichern/Verlassen
  niemals lokale Fake-Erfolgsmeldung, Host repliziert auch bei pausierter Bedienung.
- Access-Ressource nur bei geänderten bestätigten Flags setzen; Buttons bei
  nicht verfügbaren Aktionen deaktiviert, keine Wahl über Tastatur. Andere
  native HUD-Buttons werden nicht von der Fieldbook-Button-Farbgebung erfasst.
- Noch offen: native Einbindung (`examples/forest_planet_global_play.rs`), echte
  Slotwahl / Seed-Erstellung, Host/Join-Felder, internationale Texte, echte
  Save-/Rückkehr-/Kontrollereignisse, UI-Fokus/720p/Ultrawide/Controller und
  tatsächliche Asset-Staging-Prüfung. Kein Umschalten des alten Standardstarts
  vor Freigabe und gemeinsamer End-to-End-Abnahme. Kein Test-/Build-/GPU-Lauf.

Statische QA: Busy rendert bewusst nur Wartehinweis ohne Eingabeelemente; deaktivierte Shop-Aktionen sind keine Fokuskandidaten. Keine Token in der Join-UI, privater Dateipfad wird durch Session-Owner erneut validiert.
