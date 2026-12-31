# E341 · Feldbuch: der erste Blick in die Welt

**Stand: Quellpaket, keine native Abnahme.** Der Bildschirm und die Leseadapter sind implementiert; Registrierung, aufgeschobener Aufruf im bestehenden Start-Owner und der separate kalte Produktstart sind eigene Anschlussstellen. Ein vorhandenes Asset, eine statische Prüfung oder ein Foto aus einer anderen Version sind kein erfolgreicher Start.

## Schnittstelle und Gestaltung

* `src/studio/cozy_menu/loading.rs`: blickdichte, fenstergroße Abdeckung auf einer reinen UI-Kamera (keine 3D-Layer, kein Listener, kein zweiter Welt-Owner). Sie nutzt dasselbe Feldbuch, die Tauwetter-Postkarte, Glutchen, Schaltfläche und Schriften der bestehenden Cozy/Lunex-Präsentation. Ruhige, zweisprachige Phasen; Rückkehraktion; reduzierte Bewegung ohne Fade. Die Bildteile skalieren gemeinsam auf das tatsächliche logische Fenster. Der zweite Splitscreen-Viewport bleibt ebenfalls verdeckt.
* `examples/support/forest_session_loading.rs`: übernimmt keinen Auftrag und verändert keine Spiellogik. Abfrage nur während eines Ladevorgangs. Die sechs Balkensegmente zeigen die Anzahl **tatsächlich bestätigter Bedingungen**, keine Zeit- oder Byteprognose. Bei unbekannter Dauer verbleibt die Anzeige in der benannten Phase. Änderungen werden nicht monoton hochgeschätzt. Verliert eine Bedingung ihre Gültigkeit vor Ende der Überblendung, wird der Schirm wieder ganz deckend.
* Konkrete Belege: aktuelle Rolle, autorisierter Gastkörper und Sitzungszustand; lokale Streaming-Observer; Schnee inklusive Historie; nahes Dekor/Station/Türen mit `WorldView.center` und dem aktuellen Objekt-Stamp; aktuelle stationäre Körper-/Sitzprüfung; Kamera mit passender Pose und tatsächlich freigegebenem Welt-Layer. Splitscreen benötigt zusätzlich aktuellen Partner-Observer, Partnerkollision und aktive korrekte zweite Kamera. Ein allein wartender Host muss nicht auf einen entfernten Gast warten.
* `LoadingScreen::cover_submitted(epoch)` quittiert eine im Render-Frame extrahierte Hintergrundfläche und die Übergabe der Fenstertextur. Nicht gleichbedeutend mit Screenshot-/Pixelnachweis. Ein einmaliges, nicht klonbares `DeferredEntry<T>` hält den unveränderten Auftrag vor seiner Übergabe. Nach Abbruch kann eine ältere Quittung keinen neuen Auftrag starten. Private Einladungen/Dateipfade werden nicht dargestellt.

## Produktanschluss (Kernteam)

1. In der bestehenden nativen Beispielwurzel `#[path="support/forest_session_loading.rs"] mod native_loading;` einbinden. Im Feldbuchpfad nach der vorhandenen Registrierung einmal `native_loading::install(&mut app)`. Keine zweite Welt oder Simulation anlegen.
2. In `forest_fieldbook_session::start` zwischen tatsächlich validierter Absicht und Ausführung aufteilen: `DeferredEntry::enqueue(world, native_loading::route(&request), (request, slot, guest))` genau einmal beim Start/Weiter/Host/Gast/Split. Die vorhandenen unveränderten privaten Typen bleiben beim Owner. In `book_sync` (und vor dem Start neuer harter Arbeit) abbrechen, falls `take_back(world) || back_pressed(world)`; anderenfalls den Auftrag *einmal* mit `entry.take_when_covered(world)` entnehmen. Bereits vorhandene asynchrone Station-/Netzwerkphasen und deren Timeout weiterverwenden. Gast-Recovery mit neuem Epoch beginnen, nicht den alten Snapshot anzeigen.
3. Der zuständige Owner führt nach Abbruch das bestehende `clear_owner`, Cursor-/Fokusfreigabe und sichere Rückkehr zum Feldbuch durch; erst dann `cancel(world, epoch)`. Synchrone Startfehler über `fail(world, epoch)` in den bedienbaren Fehlerzustand überführen. Nicht einfach eine Einladung/Session hängen lassen. Eine laufende Solo-Runde beim Menüwechsel **nicht** als neuen Weltstart behandeln.
4. Echte Inputbarriere in **allen** Eingaberouten (beide Split-Geräte, Bewegung, Jetpack, Werkzeuge, Garage, Shop, Pause/Map) während `LoadingScreen::blocks_input()`. Vorhandene neutrale Lauf-/Netzwerk-/Ladepolls nicht anhalten, keine Eingabe puffern/nachholen. Das Feldbuch selbst muss seine eigenen tatsächlichen Übergänge `finish_started`/Guest-Readiness weiter ausführen: dauerhaft sichtbares Menü sperrt 3D-Layer und Partnerkamera.
5. Der kalte Produktpfad `src/forest_product_entry.rs::run_selected → NativeProductSources::prepare_selected → run_native` erzeugt Daten *vor* der nativen Spielschleife. Das alleinige Einschalten des Runtime-Overlays löst das nicht. Den tatsächlich gewählten privaten Auftrag im bestehenden Launcher halten, das deckende Feldbuch zuerst präsentieren und vorhandene teure I/O-/CPU-Vorbereitung anschließend asynchron bzw. in begrenzten Arbeitsschritten ausführen; keine künstliche Wartezeit, kein zweites Gelände, keine parallele Autorität. Frühe Fehler weiterhin bedienbar machen. Keine Aktivierung des unfreigegebenen Shipping-Einstiegs.
6. Ein echter erster Grafikframe ist durch statische Readiness allein nicht belegt. Bei der Integration müssen Pipelineanlauf, Nahmodell-Residency, konkrete Fenster-/Viewport-Größe, schnelle Cancel/Retry-Zyklen sowie möglicherweise restaurierte Sitz-/Flugpositionen auf dem tatsächlichen Kandidaten geprüft werden.

## Prüfung und offener Nachweis

`rustfmt --edition 2024 --emit stdout src/studio/cozy_menu/loading.rs` und derselbe Parse-Lauf für den nativen Adapter. **Kein** lokaler Build, Grafik- oder Spielstart. E250: Lasses tatsächlichen Kandidaten einmal gebündelt aufzeichnen: neues Spiel, Fortsetzen, Host allein, Join/Rejoin, lokaler Split, langsame/fehlende Assets, Fehler/Abbruch, DE/EN, Back mit Tastatur/Controller/Maus, reduzierte Bewegung, 720p/1080p/Ultrawide. Zeit bis erste Eingabe, Material/Geometrie/Schnee auf dem ersten sichtbaren Frame und keine vergessenen Start-/Käufeingaben prüfen. Ticket bis zu diesen Belegen offen lassen.


### Ergebnis der statischen Anschlussprüfung

Alle 14 Hunks wurden am exakten Stand 90e36bf54041b8ed130352b2027718d358329c72 **im Speicher** angewendet; alle vier resultierenden Rust-Dateien einzeln mit Rustfmt geparst. Git apply --check für den eingebetteten Diff akzeptierte zusätzlich den lokalen gemeinsamen Checkout. Kein Patch wurde auf Kernteam-Dateien angewendet, kein Build/Spieltest wurde ausgeführt.

**Render-Review (gepinntes Bevy 0.20.1), umgesetzt:** Die UI-Extraktion stellt ExtractedUiNodes nach MainEntity bereit, render_system übergibt die Fenstertextur nach dem RenderGraph, ExtractedWindow::present entnimmt sie mittels take(). Der Main-Thread liest in derselben Presentation-Epoch das tatsächliche Winit-Primärfenster inklusive Sichtbarkeit, Minimierung und unveränderter physischer Größe (bei nicht unterstützter OS-Abfrage nur ein fokussiertes Fenster). In ExtractSchedule wird ausschließlich dessen frische Epoch übernommen. Vor Render werden genau dessen SurfaceTexture **und** TextureView, die passende extrahierte Vollfensterkamera/UiCameraView/UiViewTarget und der vollflächige und opake UI-Root mit vorbereitetem Batch und kompiliertem Pipeline-Handle geprüft; nach Render muss dieselbe SurfaceTexture konsumiert sein. Ein verbliebener alter TextureView, fremdes Fenster, falsche Zielgröße, unverfügbarer RenderApp oder noch nicht kompilierte Pipeline quittieren keinen Start. Ohne RenderApp lehnt begin die neue Lifetime direkt ab; mit noch nicht darstellbarem Fenster bleibt der reale Auftrag ausstehend und Back bleibt möglich. Die Quittung ist bewusst **keine Monitor-/Screenshot-/Scanout-Garantie**: Pipeline und Submission sind überprüft, Pixelwirkung erst im echten Kandidaten. Langsamstart, Minimieren/Wiederherstellen und abgebrochene/erneut gewählte Session sind Pflichtfälle. Fünf reine Epoch-/Rückfall-/Watchdog-/Fade-Regressionsprüfungen liegen im Quellpaket, wurden hier nicht ausgeführt.

### Letzte statische QA-Härtung

* Ein während Split-Laden tatsächlich nicht mehr verfügbares zugewiesenes Gerät (`NativeSplitInput::devices_current(world)` im bereits vorhandenen Split-Session-Lifetime) wird nun als `Problem::SplitDevice` behandelt. Ein neu eingestecktes Gerät kann die bereits verworfene Mitgliedschaft nicht unbemerkt reaktivieren. Der dokumentierte Core-Patch invalidiert den Auftrag, räumt den tatsächlichen Owner einmalig auf und behält den bedienbaren Fehlerbildschirm bis Back; danach bewusste neue Controller-Auswahl. Keine neue P2-Position/Teilnahme simulieren.
* Watchdogs sind reine Fehlerbudgets: 30 Sekunden bis echter Cover-Submission, danach 180 Sekunden bis vollständiger Readiness (analog der vorhandenen Station-Wartefrist). Nur responsiv beobachtete, sichtbare, fokussierte Fensterframes zählen; ein minimiertes Fenster, Fokusverlust oder der erste Frame nach dem Fokuswechsel zählt nicht. Ein einzelner außergewöhnlich langer Tick wird auf höchstens eine Sekunde begrenzt. Es gibt niemals einen Timeout, der die Welt vorzeitig freigibt. Der bestehende Core-Owner beendet die reale Session bzw. verwirft den deferred privaten Auftrag auf Fehler; Back bleibt möglich. Eine synchron komplett blockierte Eventloop kann naturgemäß keinen eigenen Watchdog verarbeiten, daher weiter der separate Kaltstart- und Worker-Anschluss.
* Der erste Reveal-Tick verwendet **kein** Delta aus der teuren Aufbauphase; Folge-Ticks sind auf 50 ms für die visuelle Überblendung limitiert. Reduzierte Bewegung nimmt den unmittelbar bestätigten Übergang ohne Fade. Bei verlorener Gate-Gültigkeit deckt die Folgerunde wieder vollständig ab.

## Kalter Produktstart · konkret zu übernehmender Kernteam-Anschluss

Statische Rückverfolgung an 90e36bf5 und aktuellem gemeinsamen Checkout: `ProductPreWorldMenu` in `examples/support/forest_fieldbook_session.rs` ist **nur ein typisierter Datenträger und Intent-Validator**. `prepare`, `read`, `choose` und `take_bootstrap` sind vorhanden; es gibt keinen tatsächlich laufenden Pre-World-App-/Worker-Treiber. `run_approved_product_selected` ruft `src/forest_product_entry.rs::run_selected` und dieses synchron `select`, `NativeProductSources::prepare_selected` und `run_native` auf. `run_native` konstruiert erst danach die native App, bereitet weitere Originalbanken, Parameter, Feldbuchcontroller und Sessionprüfungen noch vor `app.run()` vor. Folglich würde nur ein Worker rund um `prepare_selected` zwar die Geometrie-Berechnungen verlagern, **aber die komplette Kaltstartabdeckung noch nicht erfüllen**.

Konkrete Schnittstelle zur Umsetzung, **Vorschlag, noch nicht installiert**:

1. Die bestehende geschützte `ProductBootstrap::prepare`/approval behält ihre Funktion. Die native Winit-Eventschleife muss anfangs dieselbe eine App mit DefaultPlugins, AssetServer, existierendem FieldbookPlugin, LoadingPlugin und einem einzigen UI-Kameraziel betreiben. Ein echter akzeptierter `ProductPreWorldAction::Launch(selection)` wird auf `Route` abgebildet; mit `LoadingScreen::begin` erhält er seine Epoch. Genau die akzeptierte `ProductLaunchSelection` und den privaten einmalig entnommenen `ProductBootstrap` im bisherigen Owner aufbewahren. Noch kein WorldView/NativeSessionPlay und keine Netzwerkverbindung erstellen.
2. Erst auf `cover_submitted(epoch)` EINEN Worker für die ausgewählte Vorbereitung starten. `src/forest_product_entry.rs` kann aus `run_selected` die Stufe `prepare_for_native(bootstrap, selection) -> Result<NativeProductSources, String>` extrahieren: erst `select(...)`, dann den bisherigen `prepare_selected`-Body. Letzterer prüft die HD-Modellbanken, Generator, Profil-/Slotidentität, baut EINE Layout-/Terrainquelle und Homebase-Plan und vergleicht den Gast-Hinweis mit der realen berechneten Welt. Den finalen `bind_native_asset_root(root)` aus der Worker-Stufe herausziehen (prozessweites OnceLock, auf Abbruch nicht rücksetzbar); identische Bindung unverändert auf Main **nach** Annahme der aktuellen, unveränderten Worker-Epoch. `ACTIVE_WORLD_GEOMETRY.set` ebenso ausschließlich bei wirklicher Hauptthread-Installation aus dem bereits bestätigten Profil. `ProductBootstrap::select_local` kann das exakte ausgewählte Weltverzeichnis anlegen; das ist keine Rollen-/Save-Freigabe. Kein geöffneter Listener, Slotdebit, Save-Migration oder Live-Frost-Owner im Worker.
3. Minimaler Worker-DTO, im Core-Owner (nicht im UI): `PendingPrepare { epoch, join: JoinHandle<()>, receiver: Receiver<Result<NativeProductSources,String>>, cancelled: bool }`. Rust muss `Send + 'static` für die tatsächlichen DTOs/Resultate bei Integration nachweisen; die statische Strukturprüfung zeigt Pfade, Arc<ForestTerrain/ForestLayout>, numerische Daten und verifizierte Dateistempel, aber keinen Compilerbeleg. Beispielschema:
   ```rust
   let (send, receive) = std::sync::mpsc::sync_channel(1);
   let worker = std::thread::Builder::new().name("forest-world-prepare".into())
       .spawn(move || {
           let actual = prepare_for_native(bootstrap, selection);
           let _ = send.send(actual);
       })?;
   // Kein join() auf dem Eventloop. Pro Update:
   // match receive.try_recv() { Ok(result) => ...,
   //    Err(TryRecvError::Empty) => ..., Err(Disconnected) => ... }
   ```
   Back markiert das Ergebnis dieser Epoch unverwendbar, löscht den nicht gestarteten Auftrag und stellt die Auswahl wieder her. Laufende synchrone I/O-/CPU-Funktionen können nicht sicher abgetötet werden; sie dürfen, nach tatsächlicher Kündigung des UI-Lifetimes, ihre reine Vorbereitung zu Ende rechnen. `JoinHandle::is_finished` pollend ausräumen (kein aktives Warten), einen veralteten DTO immer verwerfen, keinen zweiten Aufbau parallel starten. Fehler, Panic/Disconnected oder fehlender Worker liefern den typisierten Fehlerzustand und erlauben sichere Rückkehr. Nach Abbruch ist der konsumierte Bootstrap nicht wiederverwendbar: `ProductPreWorldMenu::prepare()` neu validieren, generation monoton fortführen und alte Auswahlmeldungen verwerfen. Ein erneuter Start ist erst möglich, wenn der alte Worker abgeschlossen und seine Daten verworfen wurden.
4. Nicht aus dem Bevy-Worker heraus `run_native(Some(sources))` aufrufen: Windows Winit muss auf dem Hauptthread bleiben und eine zweite Eventloop/World-App verletzt die einheitliche Produktregistrierung. Stattdessen aus `run_native` die Produkt-Source-Vorbereitung von der bereits bestehenden system-/plugin-Registration trennen. Alle statischen Plugin-/System-Definitionen einmal beim App-Bau installieren, world-abhängige Systeme über ein explizites readiness-Resource/State bis zur gebundenen Source-Installation sperren; bestehende Homebase-/Tree-/Fleet-/Industry-Asset-Installationsschritte als reale, bounded Startup-Phasen ausführen. Beim Installieren die tatsächlichen Objekte aus `NativeProductSources` übernehmen, nicht nach Rezept erneut bauen. Bestehende `NativeBookController::configured_product` und `install_fieldbook_session` benötigen konkrete Daten vor ihrer Registrierung; deren reine Registration vom datenabhängigen Einbau zu trennen ist Teil der Core-Umgestaltung, kein nur in E341 definierter Scheinstart. Die LoadingPlugin-Registrierung bleibt einmalig; `native_loading::install` entsprechend in reine sample-Registration für das bereits laufende UI und optionale historische Installation teilen. Derselbe Lade-Epoch bleibt bestehen, bis der tatsächliche Adapter die sechs Gates bestätigt. In diesem Moment erst Fade (oder sofortiger Übergang bei reduzierter Bewegung), danach Eingabe wieder neutral freigeben.
5. Native Prüfung muss zeigen, dass der Eventloop vor und während der Vorbereitung weiterläuft, auch die weiteren teuren Initialisierungsschritte nicht in einem sichtbaren blockierten Update passieren, Ausgabe auf der tatsächlich gewählten Anzeige, und dass Scene/Netz/Slot-Rechte bis zum echten Start unangetastet sind. Ursprüngliches Produktapproval bleibt unverändert. Kein aktiver neuer Produkt-/Releasepfad ist Bestandteil dieses Patches.

## Anwendbarer Runtime-Patch gegen `90e36bf5`

Dieser Text ist **nicht im Produktpfad angewendet**. Er wurde aus den genauen Git-Blobs von `90e36bf5` erzeugt; Hunk-Kontexte bleiben beim Kernteam nach Rebase zu prüfen. Nach Übernahme der Quellmodule den folgenden Block (ohne Markdown-Zaun) als Patch verwenden: erst `git apply --check <patch>`, dann `git apply <patch>`. Der Patch aktiviert **nur den nativen, bereits laufenden Feldbuchpfad**, nicht `prepare_selected` vor der ersten App-Schleife. Die vorhandenen Geräteregeln bleiben gültig: nur der primäre zugewiesene Pad-/Keyboard-Back bricht ab. Die echte P2-Mitgliedschaft/Anmeldung und der Gast-Handshake laufen weiter; nur Spieleingaben werden neutral. Alle bisherigen Startvalidierungen laufen an der tatsächlichen Übergabe erneut. Das visuelle Coating erteilt keine Befugnis.

```diff
--- a/examples/forest_planet_global_play.rs
+++ b/examples/forest_planet_global_play.rs
@@ -30,4 +30,6 @@
 #[path = "support/forest_session_language.rs"]
 mod native_language;
+#[path = "support/forest_session_loading.rs"]
+mod native_loading;
 #[path = "support/forest_fieldbook_session.rs"]
 mod native_book;
@@ -3370,7 +3372,7 @@
     mut fleet_gate:Option<ResMut<native_fleet::NativeFleetFrame>>,
     mut fleet:Option<ResMut<fleet::Fleet>>,
-    (pads,decor,bank,hd,model_bank,models,combined_static,split,settings,input_gate):(Query<(Entity,&Gamepad)>,Option<Res<GlobalDecorBridge>>,Option<Res<VerifiedOwnerTreeBank>>,
+    (pads,decor,bank,hd,model_bank,models,combined_static,split,settings,input_gate,loading):(Query<(Entity,&Gamepad)>,Option<Res<GlobalDecorBridge>>,Option<Res<VerifiedOwnerTreeBank>>,
         Option<Res<native_owner_trees::NativeOwnerTreeCollision>>,Option<Res<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>>,
-        Option<Res<native_fleet::NativeFleetOriginals>>,Option<Res<native_hd_combined_activation::CombinedStaticRead>>,Option<Res<native_split_input::NativeSplitInput>>,Option<Res<ControlSettings>>,Option<Res<NativeControlGate>>),
+        Option<Res<native_fleet::NativeFleetOriginals>>,Option<Res<native_hd_combined_activation::CombinedStaticRead>>,Option<Res<native_split_input::NativeSplitInput>>,Option<Res<ControlSettings>>,Option<Res<NativeControlGate>>,Option<Res<cozy_menu::loading::LoadingScreen>>),
 ) {
     // Never replay a physical E edge after a loading/modal/focus gap.
@@ -3399,5 +3401,6 @@
     use ControlAction as A;
     let local_split=play.bridge.local_split_selected();
-    let capture_block=settings.as_ref().is_some_and(|s|s.blocked())||input_gate.as_ref().is_some_and(|g|g.blocked());
+    let capture_block=settings.as_ref().is_some_and(|s|s.blocked())||input_gate.as_ref().is_some_and(|g|g.blocked())
+        ||loading.as_ref().is_some_and(|s|s.blocks_input());
     let use_keyboard=!capture_block&&if local_split{split.as_ref().is_some_and(|s|s.primary_keyboard_mouse_enabled())}else{settings.as_ref().is_none_or(|s|s.allows_keyboard())};
     let use_pad=!capture_block&&if local_split{split.as_ref().is_some_and(|s|!s.primary_keyboard_mouse_enabled())}else{settings.as_ref().is_none_or(|s|s.allows_pad())};
--- a/examples/support/forest_fieldbook_session.rs
+++ b/examples/support/forest_fieldbook_session.rs
@@ -71,4 +71,6 @@
     // art and native source are ready. No guessed Medium or slot migration.
     pending_product_launch:Option<forest_product_entry::NativeProductLaunch>,
+    loading_epoch:Option<u64>,
+    deferred_entry:Option<native_loading::DeferredEntry<(NativeSessionRequest,Option<OwnedSlot>,bool)>>,
     // One-use typed product Host continuation, never an inferred path or
     // automatically reused network selection. Only completed publication is
@@ -578,5 +580,5 @@
         let robot_track_profile=robot_track_source.as_ref().map(|s|s.profile().clone());
         let generator_terms=(gas_generator||hd_combined_generator).then(||global_extended_checkpoint::load_verified_generator_terms(root)).transpose()?;
-        let mut owner=Self {root:root.to_owned(),product:None,pending_product_launch:None,product_host_resume:None,product_host_generation:0,product_invitation_path:None,extended,industry,configured_heat,host_fleet,storage_power,robot_power,jetpack,robot_track_profile,generator_terms,robot_track_source,equipment_v9,equipment_v10,remote_breath_v11,remote_tools_v13,industry_view_v14,industry_topology_v15,normal_plan,normal_station,compact_station,combined_industry,station_wait:None,compact_solo,compact_network,compact_extended_network,hd_sandbox,hd_network,hd_combined_v17,hd_combined_generator,local_split,hd_remote_movement,paged_ground,hd_wait:None,direction,heading,spawn_frame,solo_slot,host_slot,continue_preference,
+        let mut owner=Self {root:root.to_owned(),product:None,pending_product_launch:None,loading_epoch:None,deferred_entry:None,product_host_resume:None,product_host_generation:0,product_invitation_path:None,extended,industry,configured_heat,host_fleet,storage_power,robot_power,jetpack,robot_track_profile,generator_terms,robot_track_source,equipment_v9,equipment_v10,remote_breath_v11,remote_tools_v13,industry_view_v14,industry_topology_v15,normal_plan,normal_station,compact_station,combined_industry,station_wait:None,compact_solo,compact_network,compact_extended_network,hd_sandbox,hd_network,hd_combined_v17,hd_combined_generator,local_split,hd_remote_movement,paged_ground,hd_wait:None,direction,heading,spawn_frame,solo_slot,host_slot,continue_preference,
             continue_candidate:None,continue_choice_available:false,continue_choice_generation:0,continue_choice_open:None,slot_checked_at:None,fresh_solo:ForestFreshRole::Unavailable,fresh_host:ForestFreshRole::Unavailable,host_ip,host_port,scope,ticket_out,issued_host_ticket:false,active_slot:None,waiting_guest:false,
             discard_confirm:false,suppress_input:true,purchase:None,purchase_in_flight:false,jetpack_queued:None,jetpack_in_flight:None,guest_queued:None,guest_pending:None,guest_queue_rejected:false,camera_layers:Some(None)};
@@ -852,5 +854,5 @@
         // input. Escape also releases local capture on its own frame.
         .add_systems(PreUpdate,book_intents.after(bevy::input::InputSystems))
-        .add_systems(Update,open_book_key.before(native_session_input))
+        .add_systems(Update,open_book_key.run_if(|s:Option<Res<cozy_menu::loading::LoadingScreen>>|s.is_none_or(|s|!s.blocks_input())).before(native_session_input))
         .add_systems(Update,book_sync.after(native_session_dispatch).after(finish_native_extended_frame).before(GlobalStreamingRenderSet))
         .add_systems(PostUpdate,book_visibility.in_set(NativeBookVisibilityReady).after(native_object_scene).after(native_owner_trees::NativeOwnerTreeReadReady)
@@ -863,4 +865,5 @@
     native_audio::sync_book_settings(app.world_mut());
     native_interface::install(app);
+    native_loading::install(app);
 }
 fn open_book_key(keys:Res<ButtonInput<KeyCode>>,mut state:ResMut<FieldState>,mut owner:ResMut<NativeBookController>,play:Option<Res<NativeSessionPlay>>,map:Res<native_interface::NativeMapFrame>,settings:Option<Res<control_settings::ControlSettings>>,mut cues:ResMut<native_audio::MenuQueue>,mut pad_lock:ResMut<cozy_menu::ForestPadTransitionLock>,fleet:Option<Res<fleet::Fleet>>,language:Res<cozy_menu::ForestBookLanguage>) {
@@ -930,4 +933,15 @@
 }
 fn start(world:&mut World,owner:&mut NativeBookController,request:NativeSessionRequest,slot:Option<OwnedSlot>,guest:bool) -> Result<(),String> {
+    if native_loading::input_blocked(world)||world.contains_resource::<NativeSessionPlay>()||owner.hd_wait.is_some()||owner.station_wait.is_some(){
+        return Err("A world is already running or loading".into());
+    }
+    let entry=native_loading::DeferredEntry::enqueue(world,native_loading::route(&request),(request,slot,guest))?;
+    owner.loading_epoch=Some(entry.epoch());
+    owner.deferred_entry=Some(entry);
+    owner.suppress_input=true;
+    release_capture(world);
+    Ok(())
+}
+fn start_after_cover(world:&mut World,owner:&mut NativeBookController,request:NativeSessionRequest,slot:Option<OwnedSlot>,guest:bool) -> Result<(),String> {
     let lang=native_language::selected(world);
     if world.contains_resource::<NativeSessionPlay>()||world.contains_resource::<global_extended_owner::ExtendedSessionOwner>()
@@ -1741,4 +1755,5 @@
     world.resource_scope(|world,mut owner:Mut<NativeBookController>| {
         for intent in intents {
+            if native_loading::input_blocked(world){break;} // these messages were drained; never replay
             let connection=matches!(&intent,Intent::Forest(ForestBookIntent::JoinPrivateFile{..}|ForestBookIntent::ProductHost{..}|ForestBookIntent::ProductJoinPrivateFile{..})|Intent::Field(FieldIntent::Host{..}));
             if let Err(e)=handle(world,&mut owner,intent) {
@@ -2192,4 +2207,30 @@
     let lang=native_language::selected(world);
     world.resource_scope(|world,mut owner:Mut<NativeBookController>|{
+        if let Some(epoch)=owner.loading_epoch{
+            if !native_loading::input_blocked(world){owner.loading_epoch=None;owner.suppress_input=true;}
+            else if native_loading::take_back(world)||native_loading::back_pressed(world){
+                owner.deferred_entry=None;
+                clear_owner(world,&mut owner);present(world,Page::Home,"");
+                native_loading::cancel(world,epoch);owner.loading_epoch=None;
+                native_audio::menu_cue(world,MenuCue::Back);return;
+            }else if !world.resource::<cozy_menu::loading::LoadingScreen>().pending(){
+                // Render/readiness/watchdog/device failure: discard and tear down the actual
+                // owner once. Keep the opaque typed error screen with its Back action.
+                // No save, purchase, or input replay.
+                let had_deferred=owner.deferred_entry.take().is_some();
+                if had_deferred||owner.hd_wait.is_some()||owner.station_wait.is_some()||world.contains_resource::<NativeSessionPlay>(){
+                    clear_owner(world,&mut owner);present(world,Page::Home,"");
+                    native_audio::menu_cue(world,MenuCue::Reject);
+                }
+                return;
+            }else if owner.deferred_entry.is_some(){
+                let Some((request,slot,guest))=owner.deferred_entry.as_mut().and_then(|e|e.take_when_covered(world))else{return;};
+                owner.deferred_entry=None;
+                if start_after_cover(world,&mut owner,request,slot,guest).is_err(){
+                    clear_owner(world,&mut owner);present(world,Page::Home,"");
+                    native_loading::fail(world,epoch);native_audio::menu_cue(world,MenuCue::Reject);return;
+                }
+            }
+        }
         // The approved pre-world selector supplies one choice. Consume it
         // through the existing canonical start/quarantine, never by creating
@@ -2237,4 +2278,10 @@
         if owner.hd_network&&owner.hd_wait.is_none()&&world.get_resource::<NativeSessionPlay>()
             .is_some_and(|p|p.bridge.role()==SessionRole::Guest&&p.bridge.hd_network_quarantined()){
+            if !native_loading::input_blocked(world){
+                match native_loading::begin(world,cozy_menu::loading::Route::Guest){
+                    Ok(epoch)=>owner.loading_epoch=Some(epoch),
+                    Err(_)=>{clear_owner(world,&mut owner);present(world,Page::Home,lang.text("Welt konnte nicht geladen werden.","Could not load world."));return;}
+                }
+            }
             owner.hd_wait=Some(HdNetworkWait{startup:None,slot:None,ticket_out:None,guest:true,recovery:true,deadline:Instant::now()+STATION_LOAD_LIMIT});
             owner.waiting_guest=true;owner.suppress_input=true;
@@ -2245,4 +2292,9 @@
             clear_owner(world,&mut owner);present(world,Page::Home,e);native_audio::menu_cue(world,MenuCue::Reject);}}
         if owner.station_wait.is_some(){if let Err(e)=advance_station_wait(world,&mut owner){clear_owner(world,&mut owner);present(world,Page::Home,e);native_audio::menu_cue(world,MenuCue::Reject);}}
+        if let Some(epoch)=owner.loading_epoch
+            &&owner.deferred_entry.is_none()&&owner.hd_wait.is_none()&&owner.station_wait.is_none()
+            &&!world.contains_resource::<NativeSessionPlay>(){
+            native_loading::fail(world,epoch);return;
+        }
         if let Some(play)=world.get_resource::<NativeSessionPlay>().filter(|p|!p.bridge.station_solo_pending()&&!p.bridge.hd_network_quarantined()) {
             let read=play.controls.hud(&play.bridge).ok();
--- a/examples/support/forest_session_interface.rs
+++ b/examples/support/forest_session_interface.rs
@@ -265,5 +265,5 @@
     let mapped=world.contains_resource::<ControlSettings>();
     let settings=world.get_resource::<ControlSettings>().cloned().unwrap_or_default();
-    let capture_block=settings.blocked()||world.get_resource::<NativeControlGate>().is_some_and(NativeControlGate::blocked);
+    let capture_block=settings.blocked()||world.get_resource::<NativeControlGate>().is_some_and(NativeControlGate::blocked)||native_loading::input_blocked(world);
     let hint=map_close_hint(lang,&settings,world.get_resource::<NativeSplitInput>());
     let already=world.resource::<NativeMapFrame>().applied_language==Some(lang)
--- a/examples/support/forest_session_split_input.rs
+++ b/examples/support/forest_session_split_input.rs
@@ -181,5 +181,5 @@
         input.pending=None;input.membership=None;
         let settings=world.get_resource::<ControlSettings>().cloned().unwrap_or_default();
-        let capture_block=settings.blocked()||world.get_resource::<NativeControlGate>().is_some_and(NativeControlGate::blocked);
+        let capture_block=settings.blocked()||world.get_resource::<NativeControlGate>().is_some_and(NativeControlGate::blocked)||native_loading::input_blocked(world);
         let mut pads=world.query::<(Entity,&Gamepad,Option<&Name>)>();
         let mut devices:Vec<_>=pads.iter(world).map(|(e,_,name)|(e,name.map_or("Controller",Name::as_str).chars()
```
