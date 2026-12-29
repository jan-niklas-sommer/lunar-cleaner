# E265 – Reale native Feldbuch-Session (Quellintegration)

**Stand:** Quellimplementierung in `examples/forest_planet_global_play.rs` und
`examples/support/forest_fieldbook_session.rs`. Keine Ausführung, kein Test,
kein Compilieren, kein Paketbau, keine GPU-Abnahme in diesem Arbeitsschritt.
E265 bleibt offen. Der normale Produktstart bleibt unverändert.

## Entwicklungsweg, bewusst isoliert

- Nur das bestehende native Wald-Example, ausdrücklich `FOREST_FIELDBOOK=1`.
  Nicht mit `FOREST_SESSION_ROLE`, Sandbox, Flotten-/Gesamtprobe oder historischen
  Proof-Modi kombinierbar. Der jetzige native Entwicklungswelt-Seed bleibt 42;
  keine zweite Welt und keine produktive Moduswahl.
- `FOREST_ASSET_ROOT` wie beim vorhandenen nativen Wald-Example. Eigenes neues
  Staging-Ziel mit `--fieldbook` (siehe E265-fieldbook-assets.md), 17 echte
  Original-Menü-PNGs, vorhandene Fonts, Manifest `forest-fieldbook-v1` und exakt
  markierte Datei `studio/cozy/menus/fieldbook-profile.txt`. Kein
  stiller Ersatz aus der Studio-Mockwelt. Für ein natives Beispiel sind auch
  die übrigen verpflichtenden Wald-Assets erforderlich.
- `FOREST_BOOK_SOLO_SLOT` und `FOREST_BOOK_HOST_SLOT` sind getrennte explizite
  absolute Privatpfade unter dem aktuellen Benutzerprofil, jeweils in einem
  bereits vorhandenen Verzeichnis, Dateiendung `.forest-globe-checkpoint`.
  Neuer Start verweigert bereits vorhandene Slots; Fortsetzen verwendet den
  echten E249-Checkpoint-Codec. Wenn beide Slots existieren, explizit
  `FOREST_BOOK_CONTINUE_ROLE=solo` oder `host` setzen, statt zu raten. Kein
  Legacy-Lesen/Migrieren, überschreibendes neues Speichern oder Dateisuche.
- Host muss `FOREST_BOOK_TICKET_OUT` als **neuen** privaten Einladungsdateipfad
  setzen. `FOREST_BOOK_HOST_IP` standardmäßig 127.0.0.1, optional
  `FOREST_BOOK_HOST_PORT` (0 bedeutet frei zugewiesener Port; UI erlaubt
  ausdrückliche Portwahl). `FOREST_SESSION_NETWORK_SCOPE` wie in E249-lan.md:
  Default LocalOnly, TrustedLan nur mit ausdrücklich freigegebener privater
  RFC1918-Adresse. Keine öffentliche Verbindung/kein Tunnel. Join benutzt
  ausschließlich den eingegebenen privaten Einladungspfad und gleichen Scope,
  kein sichtbares oder protokolliertes Zugangstoken. Bestehende Tickets werden
  nicht überschrieben. Nach einem erfolgreichen Host-Lebenszyklus im selben
  Prozess erhält ein weiterer Host im ausdrücklich konfigurierten privaten
  Ordner eine neue Einladungsdatei als Suffix `.join-01` bis `.join-64` (erste
  freie Datei, create_new); den neuesten Pfad dort bewusst mit dem Mitspieler
  austauschen. Außerhalb dieser Wiederholung wird der exakte angegebene Pfad
  verlangt. Einladungen dürfen keine Checkpoint-Endung oder Namensalias zu
  einem Save-Slot besitzen. Kein Einladungsinhalt in der UI/den Logs.
- `FOREST_VISUAL_PROFILE` bleibt unabhängiger expliziter Entwicklungs-Schalter
  (low/balanced/high). Reduzierte Bewegung wird an die vorhandene Wasseroptik
  weitergereicht, wenn sie freigeschaltet ist. Kein ungetesteter Standardwechsel.

## Reale Verbindungen statt Mock-Aktionen

- FieldbookPlugin, echte Lunex-Buttons und typed FieldIntent/ForestBookIntent.
  Ein gemeinsamer NativeSessionPlay-Owner wird nur nach erfolgreichem realen
  Start/Resume/Join eingerichtet. Er besitzt genau die bisherigen
  GlobalSessionControls/GlobalSessionBridge. Kein zweiter Frost-, Geld-,
  Kontakt- oder Markierungszustand. Normale direkte Example-Pfade bleiben.
- Ein bereits vorhandener GlobalCamera dient auch der Menü-UI; während des
  Menüs ohne 3D-Renderlayer, echtes UI-Fokusziel. HUD/Kreuz wird ausgeblendet.
  Beim Verlassen des Menüs alte Layer genau wiederherstellen und die echte
  native Camera-/Scene-Readiness verwenden. Gast bleibt bis zur bestätigten
  eigenen Pose und tatsächlichen aktuellen Schnee-/Objektdarstellung im Menü.
- Escape öffnet Pause; B öffnet auf Feldbuchpfad den bestehenden Feldbuch-
  Pausenbereich mit Werkbank (kein zweiter Textshop). Pause entkoppelt lokale
  Bewegung/Wärme, löst Cursorfang und pollt die einzige Session weiter. Der
  Host-Replikationspfad bleibt aktiv, soweit die vorhandenen Scene-/Snapshot-
  Gates dies erlauben. Die Entwicklungs-Host-Nahregion bleibt ausdrücklich
  auf den bisherigen gemeinsamen 10m-Bereich begrenzt.
- Werkbank-Liste stammt aus der echten ForestEconomy, Preis/Leistung/Besitz
  und Kaufbereitschaft aus dem tatsächlichen Tool-Katalog. ShopAction wird
  einmal durch denselben `tick_scene` an die Authority übergeben; ein
  Rückgabebeleg bestätigt oder verweigert den Kauf. Kein Gast-Geld/Shop-Mock.
- Speichern für aktiven Solo-/Host-Owner über `save_new_checkpoint` (atomar
  ohne Überschreiben des neuen Slots), danach bestehenden autorisierten
  `save_checkpoint`-Pfad. Leave speichert erst; bei Fehler muss der Spieler
  explizit erneut Verlassen wählen, um ungesicherten Fortschritt zu verwerfen.
  Gast speichert nie und trennt über denselben Session-Owner. Beim tatsächlichen
  Verlassen werden Session, Objekt-/Schnee-Presenter, MeltWetness und Pilot-
  Darstellung zurückgesetzt; der bestehende Stream wird zurückgeführt.

## Ausstehende reale Prüfung / Produktgrenze

- Alle vorgesehenen Asset-Stage-/Paketprüfungen, Compilation, echtes
  Solo/Host/Gast/Join-/Pause-/Fortsetzen-/Save-/Leave- und Kauf-Playthrough
  inkl. minimaler 720p/Ultrawide/Fokus-/Eingabeprüfung und No-Clobber-Fällen.
  Unter anderem Busy-Join-Abbruch/Timeout und geschützter privater Datei-
  Austausch auf zwei PCs. Keine bloße Quellprüfung als Ausführungsbeleg.
- Produktive Slot-/Seed-Auswahl, dauerhafte Einstellungen/Lokalisierung,
  Controller/Touch-/Tastaturprüfung, gemeinsame native HUD/Karte/Pings,
  Fahrzeug-/Forschungs-/Wetter-/Audioadapter und ihre realen bestätigten
  Rückgaben bleiben Teile der E265/E267/E269/E264/E270/E271-Abnahme.
  Der jetzige native Pfad bindet die reale Feldbuch-Lebensdauer an E249;
  er schaltet weder den normalen Hauptstart noch die Release-Pipeline um.
