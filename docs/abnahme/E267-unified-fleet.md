# E267 – gemeinsame Fahrzeugautorität: Quellcode-Übergabe

**Status: Teilumsetzung, offen.** Kein nativer Lauf, kein GPU-/Cargo-Test und
keine Feature-complete-Abnahme in dieser schnellen Arbeitsphase. Insbesondere
nicht im aktuellen Fieldbook-Spiel einschalten, bevor die unten genannten
wahren Autoritäts- und Kapazitätsanschlüsse vorhanden sind.

## Gelieferter Teil

- `fleet/authority.rs`: eine nicht serialisierbare lokale Schnittstelle zu
  bestehender Frost-, Wirtschafts-, Objektmarken- und Laufzeitautorität.
  Kein zweiter `FrostSurface`, keine Kopie eines Wallets, keine erfundenen
  Gastzustände. Der bestehende historische `GlobePlay`-Adapter führt seine
  ursprüngliche `ground_disc`-Operation mit Vorzustand und `ThawDelta` durch,
  meldet sie synchron an `notice_vehicle_delta` und gibt ausschließlich die
  belegte neue Fläche aus. Er benutzt weiterhin dieselbe Objektkontaktprüfung.
- `fleet/mod.rs`, `drive`, `houses`, `trees`, `ufo_roofs`, `work`: **derselbe**
  reale Steuer-, Sitzwechsel-, Fahr-/Flug-, Ziel- und Kontaktcode benutzt
  die Schnittstelle. Bezahlt werden nur echte Bodenquittungen, Dach-/Baum-
  Markierungen bleiben optisch ohne Flächeneinnahme. Beide Auslässe und das
  UFO teilen weiterhin exakt ihren vorhandenen positiven Impulsbudgetanteil.
  Keine Änderungen an Originalmodellen oder bisherigen Fahrzeugwerten.
- Kauf/Laden: `GarageSpend` bindet Stufe, Kauf oder kWh + Ladezeit, Betrag und
  die reale Vorzustands-Garage an den Aufruf. `validate` prüft das normale
  Vorledger, freigeschaltete Vorstufen, exakte Preise, Batteriebedarf und
  Ladesatz; die echte Session muss zusätzlich ihr eingefrorenes Profil und
  Stations-/Sitzautorität bestätigen. Nach Erfolg wird die vorhandene lokale
  Garage genau einmal geändert, kein zweiter Preisweg. Legacy-API für die
  bestehenden Prüffälle unverändert, keine neuen Abbuchungen beim Restore.
- Die vorhandenen Originalrigs/LOD, Gelenke, Fahrzeug-SFX, HUD und VFX lesen
  unabhängig von der Autoritätsvariante direkt die aktive Frostoberfläche
  und Wirtschaft. Für die spätere native Session nur bestätigte Solo-/Host-
  Quelle, keine simulierte Gastwirtschaft; im fehlenden bestätigten Zustand
  keine Arbeitseffekte/kein Sitzklang. Bei gleichzeitig vorhandenen beiden
  Quellen gilt der Zugriff als ungültig. Historisches HUD-Verhalten erhalten;
  im gemeinsamen Pfad die Flottenkarten nur bei Garage bzw. aktivem Sitz.
- `FleetProfiles::load_for_global(root, existing_face_resolution)` assoziiert
  den unveränderten TOML-Katalog ausdrücklich mit der *bereits existierenden*
  feinen E249-Welt (262144). Kein neuer Raster und keine TOML-Änderung,
  `FleetProfiles::load` bleibt für den alten 32768-Fahrstand wie gehabt.
  Eine Felddiskrepanz verweigert Arbeit. `GarageLedgerRecord` speichert die
  alten Preise, Ladebedingungen, Eigentum und Ladezustand; Dekodierung über
  `validate` gegen passenden effektiven Katalog, nicht unkontrolliert.
- `global_fleet_checkpoint.rs`: beim kombinierten Restore wird die feine
  Katalogassoziation aus dem tatsächlich validierten Snapshot gewählt. Alter
  Raster und alter Garage-Nachweis bleiben inkompatibel. Kauf-/Ladekosten
  werden nur bei getrennter Restore-Rekonstruktion einmal gebucht, nicht ins
  bereits installierte Konto erneut eingezahlt. Neues `GarageLedgerRecord`
  ist der geeignete **unvertrauenswürdige** Payload für einen versionierten
  äußeren Session-Checkpoint, noch kein eigenständig registrierter Writer.

## Anschluss (E249 Owner + Native)

1. `Fleet::new_unified(FleetProfiles::load_for_global(root, real_surface.face_resolution())?, home, heading, sandbox)`;
   nur autorisierte lokale Fahrzeuge, noch kein Gast-Sitz oder Ownerwechsel.
   `Fleet::install_unified_presentation` für genau einen bestehenden App-
   Start mit bereits registriertem Lunex. Beim lazy Fieldbook-Start Setup der
   Flotten-Entitäten genau einmal an den Session-Lebenszyklus anschließen;
   alte UI/Modelle sauber entfernen bei neuer Session, keine weitere Kamera.
2. Implementiere `FleetAuthority` auf dem echten ausgeliehenen Session-Owner.
   `accept_ground` erhält den nur vom echten Flottenkontakt erzeugten
   `GroundDisc` (Richtung, Radius, positives konsumiertes Budget). In **einem**
   Vertrag die akzeptierte `BeforeTiles`+`ThawDelta` Reihenfolge synchron an
   dieselbe native Dirty-/Frosthistorie, Region/Story und bei Host an die
   autorisierte Netzwerksequenz leiten; erst danach die bestätigte Fläche
   zurückgeben. Fehler nach Zahlung stoppen alle weiteren Mutationen/Save,
   niemals den Impuls erneut anbieten. Kein `frost_mut()` oder frei
   angeforderter Betrag aus Clientmeldungen. `accept_object` verwendet die
   bestehende `confirm_object_reachable`-Autorität und denselben echten
   propagierten Frame, ohne Bodenquittung oder Auszahlung. Garage-`pay_vehicle`
   prüft den typisierten Auftrag und die echte Garage vor dem Debit gegen
   den **host-eigenen eingefrorenen** Katalog. Gast darf keine dieser Methoden
   lokal auslösen. Die Flottenentität, Sitzzuteilung, Pose, Batterie und
   Garage müssen entsprechend vom Host bestätigt/gespiegelt werden.
3. Native Dispatch: genau eine Eingabequelle. `Fleet::control_authority`
   darf nur aus dem kanonischen Owner-Ablauf in tatsächlich spielbarer Szene
   aufgerufen werden. Bereits konsumierter Sitz-/Garage-Frame blockiert
   Fuß-Wärme und Bewegung; Bridge läuft dennoch einmal für Host/Gast/
   Netzwerk/Clock. `tick_foot_held_off` ist nur beim Legacy-Adapter ein
   eigener Equipment-Tick; Unified **kein** zweiter Zeitschritt. Dismount/
   Recall über `replace_foot_runtime` nach bestehender Kollisionsprüfung.
   `Fleet::dispatch_work(authority, world, scene, published_frame,
   pilot.frame, &caps)` verbraucht die echte vorhandene Flotten-Pulsqueue.
   Vor Aufruf bestätigte Objektpräsentations-Stamp-/Kontaktbereitschaft wie
   im Session-Dispatcher prüfen. `manual_view` liefert ggf. die nach dem
   Kontakt aktualisierte Ansicht für **dieselbe** Kamera. Fokusverlust/
   Menü/Pause, Partner-Join und Session-Fault löschen offene Flottenpulse.
4. Kein separater `waldflotte-v1.bin`-Lader/Writer im gemeinsamen Pfad.
   `Fleet::garage_ledger()?.checkpoint_record()` aus derselben bestätigten
   Normal-Session und `global_fleet_checkpoint::{capture_global_with_garage,
   restore_global_with_garage}` mit dem äußeren echten Session-Checkpoint
   zusammenführen. Erst nach vollständigem Wallet-/Story-/Netz-/Marken-
   Seitenzustand auf frische Fleet per `restore_unified_garage` installieren.
   Keine historische Save-Migration oder halb installierte Garage.

## Fachliche/technische Gates

- **Bekannter konkreter Blocker:** aktueller feiner Frost begrenzt Teilcap-
  Scan auf `MAX_FINE_SCAN_CELLS = 4_000_000` (`thaw.rs::apply_budgeted_disc_inner`).
  Ein UFO-Fußabdruck r=20 m bei 262144 hat selbst am idealen Flächenzentrum
  ungefähr 5,4 Mio. Kandidaten; bei Randlagen mehr. Hovercraft r=9 m kann an
  Würfelecken ähnlich überschreiten. Das reale Budget liegt unter der
  ganzen Cap-Fläche. Mit dem aktuellen Algorithmus wird die gültige Aktion
  also abgewiesen, bevor ein Beleg entsteht. Vor Aktivierung deterministische
  beschränkte Teilcap-Arbeit mit echten Vorzuständen und exakt gleichem
  Energie-/Flächenbudget lösen und prüfen. Weder kleinerer falscher Radius,
  ungebundene CPU-Scan-Grenze noch verstecktes 32768-Zweitfeld einsetzen.
- Unimog/Hovercraft/UFO alte Gerätefunktion unverändert. Cessna derzeit im
  Originalkatalog klar Transport, passend zu aktuellem Bestandsnachweis;
  E283 muss den gewünschten Cessna-Anbau samt Hitbox/Anker und VFX (E284)
  separat konsistent liefern. Nicht vorweg behaupten, alle End-Tiers seien
  komplett. Jetpack, tatsächlicher Host/Gast-Sitz/Rejoin, gemeinsamer
  Checkpoint, tatsächliche Solo-Fahr-/Flug-, Lade-/Kauf-/Arbeitsproben und
  native Audio-/VFX-Qualität noch offen. E285-Klang, E269-Upgrade und E275-
  Kalibrierung bleiben eigene Tickets.
- Erst nach diesen Implementierungslücken die bekannten bestehenden CPU-
  Fleet-/Häuser-/Bäume-/Katalog-/Checkpoint-Tests gezielt gemeinsam laufen
  lassen. Neue Katalog-Testfunktion `fine_fleet_association_keeps_catalog_terms_and_rejects_legacy_ledger`
  wurde geschrieben, nicht ausgeführt. Native Sicht-/Hörprobe und echter
  Koop auf dem neuen Hauptspiel anschließend wie E250 gefordert; historische
  Belege nicht als neue Ingame-Abnahme ausgeben.

Statische QA: Rig-Read-Verlust entfernt nur eigene stale Rigs/Pending; Garage-Install verlangt tatsaechlich pristine und einmaligen Restore. Keine native Aktivierung; breite Fine-Cap-Arbeit und kanonische Owner-Hooks offen.
