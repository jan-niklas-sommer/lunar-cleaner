# E267 – tatsächlicher Native-Adapter für Extended Solo

**Status: Native-Quellcode-Übergabe, Endabnahme offen.** Kein Build,
keine CPU-/GPU-Ausführung in dieser schnellen Arbeitsphase. Die Aktivierung
im zentralen Entry erfolgt über dessen einzigen verantwortlichen Writer.
Kein neues Fahrzeug-/Schmelz-/Zeit-/Wallet-System und keine alte 32768-Welt.

## Tatsächlich implementiert

`examples/support/forest_session_fleet.rs` bindet die vorhandene `Fleet` an
`NativeSessionPlay.bridge` und den echten `ExtendedSessionOwner`. Die
nicht serialisierbare `GroundDisc` aus dem echten Fleet-Kontaktpfad ist ein
`ConsumedLocalGroundOffer` mit festem `LocalFleet`-Ursprung. Kein freier
Clientbetrag oder Ray-Hint wird dadurch freigeschaltet. Die autorisierte
Solo-Bridge ist alleiniger Besitzer von `FrostSurface`, Economy, Marks,
Story, Quelle und Zeit. Der echte `apply_external_ground` nimmt den
konsumierten Auftrag; er meldet die echte geänderte Fläche, `BeforeTiles`,
Delta und Quittung an die bestehende Story/Autorisierung, dann synchron an
die vorhandene native Render-Historie, optional echten Wetness-Owner und
`ExtendedSessionOwner::note_external_ground(frame, &read)`. Kein neuer
Frame in diesem Callback, keine zusätzliche Auszahlung oder Statistik-
Erfolgsbehauptung. Fehler nach tatsächlicher Quittung faulten die Sitzung,
stoppen weitere Pulse, Kamera und Save-Pfad; kein Replay. Objektdach-
und Baumkontakte nehmen den echten `accept_extended_object`-Pfad, keine
Bodenvergütung. Der feine breite Cap bleibt der aktuelle echte E267-Fix.

Garage benutzt unveränderte `Garage`/Batterie und tatsächliches Konto.
Bei einem echten neuen gültigen Tier an der erlaubten Basis reserviert
`FleetAuthority::begin_vehicle_purchase` den echten lokalen Auftrag über
`owner.begin_local_garage_purchase`. Auch eine Vorstufen-/Geld-Ablehnung
schließt die eine Admission (keine spätere Wiederverwendung desselben
Requests). Bereits besessenes Fahrzeug besteigt sich ohne zweite Zahlung.
`pay_vehicle` delegiert den tatsächlichen nicht-kopierbaren `GarageSpend`
und aktuelle Garage an `owner.debit_local_garage`; es gibt keinen
arbiträren numerischen Wallet-Debit an der nativen Kante. Laden erhält
exakt den bereits bestätigten positiven `ConfirmedWorldFrame`, bedient nur
die tatsächliche Ladeleistung und denselben Verbrauch/Akku wie Legacy.
Sandbox oder alte/Host/Gast-Autorität erhalten hier keinen Fake-Geld-/
Fahrzeugweg: keine Aktivierung ohne echte passende Extended-Solo-Identität.

## Exakter zentraler Anschluss

1. `#[path="support/forest_session_fleet.rs"] mod native_fleet;` im einzigen
   Native-Entry. `native_fleet::install(app, asset_root, home, heading)` einmal
   vor Startup nach existierender Lunex-Registrierung. Liefert den echten
   feinen unveränderten Katalog nur für die bestehende Darstellung. Solange
   kein Session-Owner aktiv ist, bleiben diese leeren, **nicht besessenen**
   Präsentationszustände vollkommen ohne Fahrzeug-Rig, Input oder Auszahlung.
   Kein neuer Scene-Controller, Legacy-Slot oder Schattenkonto.
2. Beim echten `PreparedExtendedSession` mit `fleet=true` nur für den neuen
   Extended-Solo-Start: `let mut fleet = native_fleet::prepare_for_profile(
   prepared.fleet_profile().ok_or(..)?, home, heading)?;` Danach
   `let (bridge, owner)=prepared.finish(Some(&mut fleet))?;`, damit der
   bereits zusammen geprüfte Garage-/Wallet-Beleg **genau einmal** auf die
   frische tatsächliche Garage kommt. Erst dann echte Session und Owner
   einfügen und `native_fleet::attach_prepared(world, fleet, identity)`.
   Kein `restore_unified_garage` zusätzlich. `attach` vergleicht tatsächlich
   installierte Bridge-Rolle, Identity und gesamte exakte eingefrorene
   Flottenprofilserialisierung. Bei Fehler keine halbe neue Sitzung zeigen.
   Host-/Guest-Extended-Auswahl vorerst `fleet=false`, alte Saves bleiben
   wie bisher unberührt (keine stillschweigende Migration). Bei Session-
   Ende `native_fleet::detach(world)` am existierenden Close-Owner (nach
   normalem Save-Freigabevertrag), verwirft ausschließlich den lokalen
   bestätigten Sitz-/Garage-Zustand der wirklich geschlossenen Runde. Leer-
   Darstellung bleibt für nächsten Start nutzbar; kein Ghost-Fahrzeug. Bei jedem Attach/Detach auch den bisherigen
   FirstGround-Renderbeleg durch neue Ack-Arc ersetzen; alte Renderantworten
   duerfen die neue Welt niemals vorzeitig freigeben.
3. Native Input: vor Übergabe des einen `ControlFrame` an den Bridge-Owner
   `NativeFleetFrame::reserve_input(&play, &mut fleet, &pilot, &keys,
   accepted_pad, modal_clear, scene_ready)`. `modal_clear` aus echten
   Fieldbook-/Map-/Fokus-Regeln, `accepted_pad` nur die tatsaechlich bereits
   selektierte, neutralgepruefte lokale `Option<(Entity,&Gamepad)>` (sonst
   `None`), `scene_ready` aus derselben bestehenden
   aktuellen Frost-/Scene-/Objekt-Stamp-Validierung. Auch jeder Early-return
   Modalframe muss die Reservation mit false aktualisieren! True unterdrückt
   **alle** lokale Fußbewegung, Heat, Shop-Aktion; derselbe `tick_scene`
   wird trotzdem höchstens einmal ausgeführt. Fahrzeugsteuerung erfolgt erst
   danach aus dem tatsächlichen bestätigten positiven Ownerframe.
   Native Dispatch ruft `gate.record_confirmed(&tick)` ausschließlich nach
   diesem echten erfolgreichen Tick. Kein dt von der Renderuhr einreichen.
4. Beim echten aktiven Sitz (vor dem Tick: `gate.is_active(&play) &&
   fleet.seated()`) keinen alten Fuß-BodyPose für Pilot/Observer/Kamera
   reinstallen. Das echte vorhandene Fleet-Kameraverfahren schreibt nach der
   Fahrt denselben Pilot und **dieselbe** Kamera. Es verwendet immer den
   zuvor bestätigten Propagationsframe für erste Objekt-/Boden-Kontakte;
   keine neue Kontaktwelt. Beim realen Dismount/Recall nimmt die Bridge
   `replace_extended_foot_runtime` mit echter Terrain-/Supportprüfung an,
   dann installiert der Adapter die neue tatsächliche Fußpose direkt an
   dieselbe Kamera und setzt die Observer. Native Fuß-Toolansicht, Foot-
   Audio und Standavatar in Sitzframes unterdrücken, keine künstliche
   stehende Pose an einem alten Ort zeigen.
5. Die einmal registrierten Systeme `control_confirmed` →
   `dispatch_confirmed` laufen nach `native_session_dispatch`, vor dem
   bestehenden Stream. Beide konsumieren denselben realen
   `ConfirmedWorldFrame` höchstens einmal, reject bei stale Mark-/Scene-
   oder Authority-Frontier. `notice_delta_history` kann auch die bestehende
   native `notice_delta` aufrufen: exakt gleiche Render-Dirt-/Chunkmerge,
   keine zweite Frostfläche. Finaler `ExtendedSessionOwner`-Statistik-/
   Industrieabschluss erst **nach** `native_fleet::dispatch_confirmed` und
   allen echten weiteren Receipts; nur dieser einmalige Owner-Finalizer
   ruft `bridge.end_extended_frame(world, frame.frame)` auf. Kein weiterer
   positiver Tick oder neuer Bodenauftrag danach.

## Grenzen / Restnachweise

- Aktuelle echte Solo-Flotte erlaubt fünf vorhandene Profile, tatsächliche
  Legacy-Fahrkontakte und Originalrigs. Cessna derzeit unverändert Transport
  (E283 Aufrüstung separat), kein Fake-Heat; G-Klasse nur Transport; E284/
  E285 echte Ausstattung und Wirkung folgen jeweiligen Tickets. Jetpack ist
  keine sechste Flottenklasse und bleibt eigenes tatsächliches Feature.
- Host/Gast nicht mit einem stehen gebliebenen falschen Fuß-BodyPose oder
  lokaler unbestätigter Garage aktivieren. Benötigt echte Sitz-/Fahrzeug-
  Replication und klare Seat-/Peer-Authority, eigener Beleg (E249/E250).
  Garage-Checkpoint enthält gekauftes Eigentum, Beträge und Ladungen,
  derzeit nicht echte Fahrt-/Parkposition bzw. Sitzrejoin. Kein Save im
  besetzten Sitz ohne tatsächliche neue Sitzpersistenz; beim Schreiben
  außerdem `fatal_visual`/Bridge-Fault und offene Admission/Frame blockieren.
- Native Feldbuch-/UI-/Render-Anschluss und gesamter Source-Build noch zu
  überprüfen; kein Test bestanden behauptet. Repräsentative echte
  Kauf/Laden/Fahren/Einstieg/Ausstieg/Arbeitsprobe für die aktuellen Profile,
  echte Clip-/Kontakt-/Audio-/VFX-Qualität und FPS/Region-Receipt-/Dirty-
  Kosten auf dem feinen Raster gezielt zusammen abnehmen. Insbesondere die
  echte UFO-Lastprobe und die noch kommende Host/Gast-Seat-Replication sind
  keine optionalen Kosmetik-Abnahmen. Keine numerische Flächenvergütung
  aus einem Objektkontakt, Miss oder abgeschnittenen Arbeitspuls.

### Audio und echte Stationsgrenze

- Der langlebige eigene `SeatSource`-Sink folgt der aktuellen `GlobalVolume`
  direkt und absolut, auch beim Stummschalten und Fortsetzen; vorhandene
  Decoder-Layer bleiben unveraendert. Bevy multipliziert neue Quellen bereits
  bei Erstellung; keine doppelte Pegelskalierung und keine fremden Sinks.
- E267 nutzt die **bestehende Home-/Service-Radius-Pruefung** der echten
  Fleet (`arc(home, pos) <= service_radius_m`) fuer Kauf/Wechsel/Laden.
  Diese ist ein Startbasis-Naehevertrag, kein Nachweis einer modellierten
  Werkstatt-/Garagentor-/Servicebuchten-Geometrie. Spaetere echte
  Stations-Assets und Anker benoetigen darueber hinaus ihren eigenen
  Anschlussnachweis. Kein Sandbox- oder Fernkauf-Fallback im Extended Solo.
- Ein wirklicher ExtendedOwner-Fehler stoppt weitere Fleet-Eingaben und
  Arbeit, setzt die vorhandene native Fatal-/Sichtbarriere; nicht als
  gewoehnlich abgelehnter Kauf oder fehlender Kontakt herunterstufen.

### Tatsachlicher Feldservice statt erfundener Garage (Folgearbeit)

- Header- und Quellinspektion: `art/claude-cozy/infrastructure/base/models/homebase_lod0.glb`
  hat 333 Nodes, aber keinen Service-/Lade-/Garagen-/Landeanker; nur
  `Model_Ramp_Toe` aus dieser Namensgruppe. Die vorhandenen Hangar-Originale
  besitzen z.B. `Berth_StoreLeft`, `Bay_Aircraft_DoorSweep_Min/Max`, `Exit_Aircraft`;
  keine aktive, autoritative E249-Wald-Hangar-Registrierung. Das explizite
  `--gesamtprobe`-Homebase-Asset ist kein Service-Beleg des normalen Starts.
- `fleet/service.rs`: Der bisherige Feldservice muss exakt an den echten,
  zur Home-Village verbundenen Startweg und dasselbe Terrain gebunden sein.
  Vor einem Kauf wird ein trockener, live gestreamter, aktuell freier
  Stellplatz mit realem Bodensupport und begrenzter Schaerfe der
  Hang-/Hindernispruefung gesucht. Kein genereller Bodenradius als
  Ersatz fuer autorisierte Werkstattflaeche. Fuenf deterministische
  Stellplatzkandidaten (am Originalstart oder +/-5/10 m auf demselben Weg),
  neun echte Bodensamples pro Kandidat und Baumcheck ueber die ganze
  ruhende Modellgrundflaeche. Das ist keine Voll-Hull-/Door-Sweep-Abnahme.
  Kein Kauf-/Ladegeld bei physisch abgelehntem Zugang. Echte Kaufversuche
  nach Platzfreigabe verbrauchen weiter auch bei abgelehnten Konten/Vorstufen
  den zentralen Auftragsserial.
- Statische Originalmesh-Huellen (15 GLB-Header, alle LODs, `POSITION`-Bounds
  ueber Szene-Node-Hierarchie): G-Klasse x +/-1.202m, z -2.561..+2.540m;
  Cessna +/-5.495m, -3.530..+4.950m; Unimog +/-1.429m,
  -3.319..+3.090m; Hovercraft +/-2.630m, -3.930..+4.044m;
  UFO +/-5.200m, -5.200..+5.200m. Als aufgerundete konservative
  Ruhestellungshuellen hinterlegt; bei Asset-Aenderung neu messen. Nicht
  mit Heizbreite (UFO 40m) oder schmaler Cessna-Nase verwechseln.
- Native Unified-Solo-Kauf/Wechsel spawnt auf dem geprueften Platz am Boden;
  Nachladen nur dort bzw. auf einem echten freien trockenen Feldplatz im
  bisherigen Service-Radius, im Stillstand und am Boden. Bei Verlust des
  Nachweises wird laufendes Laden beendet. Cessna/UFO sinken im Unified-
  Pfad nicht auf Wasser oder belegte Landeflaeche; leerer Akku kann nicht
  diese Schranke umgehen. Hovercraft behält vorhandene echte Wasserhoehe,
  keine Ladefreigabe auf Wasser. Dismount/Reboard benutzen die gemessene
  Klassenhuelle mit trockenem Fuss-Support statt Eintritt im Zentrum.
  Bestehende Not-Rueckkehr an den exakt zuvor live geprueften Feldplatz,
  erneute Terrain-/Road-Identitaet und aktuelle Samples wenn resident.
  Falsche aktuelle Fernkollektions-/Door-Sweep-Abnahme wird nicht behauptet;
  der vorhandene neue Scene-Stamp-Gate sperrt Arbeit nach Rueckkehr.
- `native_fleet::availability(&World)` gibt nur bei echter aktiver
  Extended-Solo-Identitaet aktuelle `FleetAvailability` zurueck:
  Feldservice/ausgewaehlter Platz, echte Besitz-/Vorstufen-/Guthaben-/
  Preis-/Akku-Daten, Ladegrund und **NoRegisteredStation** fuer die
  authored Garage. Native bestehende Lunex-Karte benennt Feldservice
  und zeigt aktuelle Verfuegbarkeit, nicht fiktive Werkstatt. Keine
  neue Kaufquelle oder zweite Besitzliste; Legacy-Verhalten bleibt bestehen.
- Restgates: alle tatsaechlichen nativen Seed-/Klassen-/Lade-/Landefahrten,
  Seitenfreiheit und echte Geometrie, ganzes animiertes Fahrzeughull,
  E129/E130 Hangar-/Garagenasset-Registrierung und physische Servicebuchten,
  Cessna-/Hovercraft-Rampen/Ufer und gegenseitige Sitzpersistenz. Keine
  Builds, Tests, GPU-Lauf oder visuelle Belege in diesem beauftragten Pass.

- Native Feldservice-Freigabe verlangt die **tatsaechlich zertifizierte**
  lokale Dekor-Bereitschaft `FIELD_SERVICE_READY_RADIUS_M = 40 m` vom
  aktuellen `WorldView.center`; 140m globaler Dekor-Budgetradius ist
  keine Zusage fuer residenten Support. Eigentlicher native Decor-Owner
  muss diese Mindestbereitschaft fuer die aktive Flotte anwenden; die
  weitere echte Werkzeug-/Fahrzeugreichweite wird getrennt geprueft.
  Fusskauf und Wieder-Einstieg brauchen zudem den tatsaechlichen
  kanonischen `movement().grounded()`-Zustand. Ein Terrain-Sample unterhalb
  eines fallenden/springenden Spielers ist kein Besitz-/Sitzbeleg.
