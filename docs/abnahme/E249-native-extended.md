# E249/E265/E267: gemeinsamer nativer erweiterter Besitzer (Quellintegration)

**Stand:** kein Compilerlauf, keine CPU-/GPU-Ausführung, keine Listener-,
Save- oder Paket-Ausführung. Nur Quellen und Schnittstellen zusammengeführt.
E249, E265, E267, E269, E270 und zugehörige Qualitätsgates bleiben offen.

## Bewusst expliziter Entwicklungsweg

- Bestehendes `forest_planet_global_play`-Example mit `FOREST_FIELDBOOK=1`
  und zusätzlichem `FOREST_FIELDBOOK_EXTENDED=1`. Die früheren Feldbuch-/
  Session-Routen und Flottenproben bleiben unverändert. Kein automatischer
  Wechsel beim normalen Produktstart. Originale Asset-Staging-Vorschriften
  (`--fieldbook`, ggf. `--weather`, Fahrzeug- und Waldassets) gelten weiter.
- Separate, absolute private Slotpfade `FOREST_BOOK_EXTENDED_SOLO_SLOT` und
  `FOREST_BOOK_EXTENDED_HOST_SLOT`, Endung `.forest-globe-checkpoint`.
  Echte ausgewählte Schema-3-Owner-Profile werden beim Fortsetzen vollständig
  validiert, nicht umgeschrieben/migriert. Erster Save nutzt `save_new`,
  danach `save` nur für den bereits eigenen Slot. Kein Gast-Save. Die
  bisherigen zwei Slotvariablen bleiben ausschließlich beim früheren
  Feldbuchpfad. Host-Einladung nach erfolgreicher Owner-/Controls-Assembly
  über den bereits vorhandenen privaten No-clobber-Dateipfad. LocalOnly
  bleibt Standard, TrustedLan nur im bereits definierten privaten Scope.
- Solo besitzt die echte zugelassene Flotten-Catalogue/Checkpoint-Rolle.
  Host und Gast haben heute ausdrücklich keine native Flottenberechtigung;
  Gast übernimmt nur echte bestätigte Session-Reads, keine zweite Economy.
  `ExtendedSelection` aktiviert bestehendes Balancing-Forschungsprofil,
  bestätigte Weltzeit und tatsächliche Fortschrittsquittungen. Forschung
  benötigt für kaufbare Aktionen noch den zugelassenen realen Zugriff.
  Industrie ist bis zur tatsächlichen Scene-/Stations-/Effekt-Bindung aus;
  keine erfundenen Gebäude oder Ressourcen. Configured Heat bleibt aus,
  der tatsächliche E263/E270-Ereignisadapter ist jedoch registriert.

## Ablauf und Grenzen

`native_session_input` reserviert genau einen echten Inputpfad. Der schon
neutralgeprüfte Gamepad-Entity der Fußsteuerung ist auch der einzige Pad für
Fahrzeuge; im Sitz-/Garagenkontext keine gleichzeitige Fuß-/Karten-/Shop-Aktion.
Tatsächliche Flottenhoheit unterdrückt Fußinput im bestehenden
`controls.tick_scene`, die Host-/Gast-Poll-Logik bleibt erhalten.

`native_session_dispatch` verwendet den einzigen Session-Owner, beobachtet
`note_direct_receipts` vor externer bestätigter Flottenarbeit, reicht reale
`ConfirmedWorldFrame` an den Flottenadapter weiter und hält bei Sitzhoheit
Kamera, Pilot und Observer des tatsächlichen Fahrzeugpfads. Die Flottenarbeit
nutzt den realen bestätigten Frame, keinen zweiten Clock/Wallet/Frost. Die
Finalisierung `finish_native_extended_frame` läuft nach dem tatsächlichen
Flottendispatch und vor dem Stream; `finish_confirmed_frame` beobachtet und
schließt exakt diesen Frame einmal. Fehler werden geschlossen gemeldet.

Die bestehende Decor-Readiness zertifiziert im tatsächlich gebundenen
Solo-Flottenpfad mindestens `FIELD_SERVICE_READY_RADIUS_M`, außerdem ggf.
den gewählten realen Fahrzeug-Tier-Nahbereich. Dies ist nur ein Ladebeleg,
kein Kontaktgewährung. Der Schneepresenter priorisiert im Sitz nicht den
alten Fußstrahl, Flottendeltas kommen aus realen akzeptierten Quittungen.
Keine parallele Fuß-VFX-/Hand-/Audio-Aktivierung im Sitz/Garage; die
Fahrzeugpräsentation bleibt der echte bestehende Fleet-Renderer.

Abnahme offen: Schema-3-Neustart/Save/Fortsetzen und alter Slot unverändert;
Solo Kauf/Laden/Fahren/Halt/Feldservice/Dismount und tatsächliche Kamera;
reale Kontakt-/Geld-/Quittungsordnung; Host/Gast Zwei-Rechner/privater Scope;
Gamepad-Fokus/Rearm/Modal-Kollision; Sound-/VFX- und Sichtprüfung. Keine
Aussage über erfolgreiches Kompilieren, Spielen oder Leistung in diesem Schritt.
