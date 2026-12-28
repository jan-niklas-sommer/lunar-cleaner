# E249 bestätigte Host- und Gast-Pose (optionaler Wire v3)

**Status: CPU-Quellcode/Prüfpfad vorbereitet. Keine native Zwei-Fenster-Abnahme.**

## Protokoll und Autorität

- Kein neuer Welt-/Save-/Economy-Besitzer. Der Gast sendet weiterhin ausschließlich authentifizierte Input-/Heat-Hinweise. `BodyPose` besteht aus tatsächlichem Body-Space-Fußpunkt, Heading, Kameraursprung/Forward/Up/Right und Grounded/Crouched. `HostPoseSnapshot` enthält beide Körper (Host und Gast), eine unabhängige positive Pose-Sequenz, monotonen Host-Tick und nur den bereits autorisierten/simulierten Gast-Inputfrontier. Keine Position oder dt aus einem Gastpaket. Keine Auszahlung, kein Frost-Delta, kein Save-Schemawechsel.
- `GuestRequest::EnablePoseReplication` ist ein expliziter opt-in nach geprüftem Welcome; nur dieser Request und `HostPacket::PoseSnapshot` verwenden Wire-Version 3. Bestehende v1-Frost-/Recovery-/Heat-/ACK-Nachrichten und v2-Movement-/ACK behalten unverändert ihren Header und Enum-Index. Ein alter Client bekommt nie v3, solange er nicht optiert. Ein neuer Client, der bei einem alten Host v3 aktiviert, wird dort wegen unbekannter Version explizit getrennt; kein stiller unsicherer Fallback. Der v3-Snapshot ist auf 512 Bytes inklusive Header begrenzt; Welt/Epoch/Peer/Session werden vor Body-Dekodierung geprüft. Nicht endliche Vektoren, nicht normalisierte Basis, unstimmiger radialer Fuß-/Kameraoffset, unmögliche Frontiers und geometrisch fremde Planetenradien werden abgewiesen. Die Pose-Sequenz startet bei jedem neuen authentifizierten Sessionbinding bei 1; Lücke, Replay, falscher Hosttick oder Rückschritt des Gastfrontiers trennen den Gast und verwerfen alte Darstellung. Kein Pose-Replay über Rejoin oder in einem Checkpoint.
- `PreviewCoopHost::publish_pose(binding,snapshot)` begrenzt auf 10 Hz echter Host-Simulationszeit. Ein separater Einzelslot mit eigener Byte-Reservation für optionale Pose-Darstellung belegt keine zuverlässigen Frost-/Receipt-/ACK-/Recovery-Slots. Der Worker leert zuerst die zuverlässige Queue. Wenn der optionale Slot voll ist, wird der Versuch übersprungen und keine Sequenz verbraucht. Unvermeidbare reale Socketfehler trennen wie bisher; bereits autoritativ bezahlte Receipts bleiben davon unberührt.

## Integration

- `global_coop_adapter::{body_pose_from_movement,body_pose_from_peer,body_pose_camera}` konvertieren vorhandene tatsächliche Host-/Peer-Bewegung bzw. bestätigte Kamera in das visuelle Datenformat. `GlobalCoopHost::publish_pose(host_tick, host:BodyPose, guest:PeerPoseSnapshot)` akzeptiert nur den gegenwärtig authentifizierten Peer und exakt dessen simulierten Hosttick. `GlobalCoopGuest::{enable_pose_replication,pose_replication_enabled,confirmed_pose}` bieten opt-in/read-only-Zugriff. Der Native-Session-Bridge delegiert diese Funktionen, verfügt nicht über eigenen Pose-/Frost-Payout.
- `GlobalSessionControls` publiziert nach `GlobalSessionBridge::tick` und der geordneten Movement-Dispatch die echte lokale Hostpose sowie Peer-Snapshot. `SessionHud::{confirmed_local_pose,confirmed_remote_pose,confirmed_pose_sequence}` liefert dem Einstieg den tatsächlichen Körper für beide Avatare und Kamera. `presentation_camera(&bridge)->Option<CameraPose>` ist die Quelle für Gastdarstellung, kein vorhergesagter Rückfall. Bestehendes hostseitiges `authoritative_remote_pose` bleibt erhalten. Bei Disconnect, Rejoin, Fault oder 0,5 s ohne neue Pose werden ehemalige Gast-Darstellungskörper und Kamera ausgeblendet. Host bleibt einzige Autorität; Gast-Hint wird erst bei frischem bestätigtem Körper angestoßen und unabhängig vom Host geprüft. Der zentrale native Renderer kann bestätigte Fuß-/Heading-Position in vorhandenes Body-Space-Rebase umrechnen und einen Remote-Avatar visuell binden. Keine erfundene Gastposition und keine zweite Bewegungs-/Kollisionsautorität. Smooth/interpolierte Präsentation und volle Gastwallet-/Shopreplikation sind separate Gates.

## Prüfbefehl

`cargo test --locked --offline --example forest_global_pose_wire_cpu global_pose_wire_tests -- --nocapture --test-threads=1`

Die zweite integrierte Protokollprobe `pose_opt_in_and_discontinuous_lane_fail_closed_actual_socket` deckt zusätzlich den echten v3 Opt-in und Abbruch einer tatsächlich übertragenen Sequenzlücke ab. Reale TCP-Controller-Probe fährt beide Figuren, vergleicht bestätigte Gastposition exakt mit Host-Peer und bestätigten Remote-Avatar exakt mit Host-Runtime, prüft Kamerabasis, Rate, Stale-Ausblendung, neue Session-Sequenz 1 und unveränderte Receipt-/Wallet-Autorität. Native GPU-/Zwei-Fenster-Abnahme bleibt separat.

**CPU-Abnahme: 2/2 fokussierte tatsächliche TCP-Tests erfolgreich** (7,81 s und 0,16 s, 132 übrige Tests nicht erneut ausgeführt). Gekoppelte Main-Basis 5298e722 plus echte Bridge-Weiterleitungen (982e5a10), vorhandener E-Drive-Cache, kein GPU-Lauf. Die Position und der Kameraursprung des stationären Peer-/Hostkörpers sind bitgenau gleich; die Basis darf bei späteren zusätzlichen Idle-Normalisierungsticks höchstens 1e-12 abweichen (beobachtet ~2e-16). Wire-Encode/Decode des eigentlichen bestätigten Snapshots ist exakt wertgleich.

```
E249_HOST_POSE_WIRE bytes=349 pose_sequence=13 host_peer_distance=0.540000 exact_guest_body=true exact_host_avatar=true stale_hidden=true rejoin_sequence=1 epoch_session_version_rejected=true no_receipt=true
E249_POSE_WIRE_COMPAT opt_in_required=true discontinuity_closed=true stale_pose_hidden=true no_receipt=true
```

## E249 Erweiterung: opt-in v4 Host-Objektfrost-Replikationskanal

**Status:** isolierter, echter Host-/Gast-Transportvertrag, 4/4 fokussierte tatsächliche TCP-/Codec-Tests bestanden. Kein neuer Host-Markierungs-/Frost-/Receipt-/Wallet-Besitzer. Der produktive Session-Bridge-/Globe-Einbau bleibt beim dortigen Eigentümer. Keine Änderung an `global_checkpoint`, Save-Schema, Ground-Replica oder Input-/Pose-Autorität.

- `GuestRequest::EnableObjectReplication` ist der einzige neue Gastrequest, explizit nach dem authentifizierten Welcome. Er ist eine appended, datenlose v4-Variante (bestehende Enum-Indizes und v1–3 Postcard-Body/Header bleiben identisch). Ein v1/v2/v3-Client ohne Opt-in empfängt keine v4-Objektpakete; neuer Gast aktiviert nur bei bekannt unterstützendem Host. Es gibt keinen Gast-Objektmarkierungsbefehl, keine Gastposition oder Radius-/Flächen-Autorität.
- `ObjectHostPacket` ist bewusst **separat** vom bestehenden Postcard-`HostPacket` (kein neuer unbeschränkter Vec-Zweig bei Legacy-Decode). V4 nutzt den vorhandenen 52-Byte-Identitätsheader, Host-Rolle, geprüfte Welt/Epoch/Peer/Session, feste Little-Endian-Zeilen: Snapshot 21-Byte-Bodyheader und 30 Bytes/Mark, Delta 29-Byte-Bodyheader und 32 Bytes/Edit. Typisierte `ObjectWireId` (Vegetation oder Building seed/village/slot, keine Straße/Entity) und bitgetreue f32-Meter/Radius. Count und exakte Nachrichtenlänge werden **vor** Vec-Allokation geprüft; Snapshot cap 262.144 Marks/7.864.393 Bytes inklusive Header, Delta cap 4.096 Edits/131.153 Bytes, jeweils die bestehenden kanonischen Grenzen. Ungültige Typ-/reservierte Felder, float NaN/Inf, Größen-, Reihenfolge-, Index- und Frontierfehler scheitern geschlossen. Tatsächliche prozedurale ID- und Mark-Growth-Validierung bleibt beim bereits geprüften `GuestObjectReplica`.
- `PreviewCoopHost`/`GlobalCoopHost` halten einen eigenen object sent frontier `(sequence, revision)` pro **genau authentifizierter** Session. Erst nach Opt-in genau ein vollständiger Snapshot mit seq0; weitere absolut zuverlässige, zusammenhängende Deltas mit base_revision==letzter enqueued Revision. Der vorhandene byte-accounted `Link` (80 Nachrichten/65 MiB, bestehendes Poll-Budget) trägt diese Updates über die **zuverlässige Queue**; sie verwenden nie den lossy Pose-Einzelslot. Bei Backpressure/Queuefehler erfolgt die bestehende Verbindungstrennung, kein stilles Truncation/Skip, keine Frontierfortschreibung bei gescheitertem Enqueue. Neue Session setzt ausschließlich object lane zurück; Ground- und Movementfrontiers bleiben unabhängig. Kein Object-receipt oder Ground-Frost-Delta wird dadurch erzeugt.
- `PreviewCoopGuest`/`GlobalCoopGuest` prüfen opt-in, tatsächliches Hostbinding, Snapshot seq0 bzw. exakt nächste Sequenz/Base-Revision. Eine Lücke, Rücksprung, duplicate, falsche Version, Fremd-Session oder unsolicited Objektframe bricht wie bisher die Verbindung ab. `GuestEvent::ObjectPacket { binding, packet }` ist **nur transport-verifiziert**, nicht schon visuell akzeptiert; bei Disconnect werden noch nicht verarbeitete v4-Ereignisse dieses Polls entfernt. Der Caller übernimmt den Paketinhalt geordnet in `GuestObjectReplica`; kanonische Validierungsfehler müssen zu Disconnect und Hide führen, nicht zu einem partiellen Darstellungsschritt. `GlobalCoopGuest::object_received_frontier()` meldet nur den Transportfrontier.

### Native Handoff (Bridge/Eintritt separat)

```rust
// Nur nach authentifiziertem Welcome, wenn Host v4 unterstützt:
guest.enable_object_replication()?;
// Host liest vorhandene GlobalObjectMarks; niemals Guest-Hit als Mark akzeptieren.
if host.object_replication_requested() && host.object_sent_frontier().is_none() {
    host.publish_object_snapshot(binding, &host_marks.snapshot())?;
}
// Caller behält genau den letzten erfolgreich enqueued kanonischen Snapshot.
if let Some(d) = ObjectReplicaDelta::between(&last_sent, &host_marks.snapshot())? {
    let wire = object_delta_to_wire(d.base_revision, d.revision, d.edits.into_iter().map(|e|
       (e.index, ObjectMarkEntry { id:e.id, point_m:e.point_m, radius_m:e.radius_m })))?;
    host.publish_object_delta(binding, wire)?;
}
// Geordnete Gast-Events: GuestObjectReplica vom bestehenden Objekt-Owner.
// ControlsTick::received_object_packets() liefert binding + packet.
match packet {
    ObjectHostPacket::Snapshot { sequence, snapshot } =>
        replica.install_snapshot(binding, sequence, object_snapshot_from_wire(snapshot))?,
    ObjectHostPacket::Delta { sequence, delta } => replica.apply_delta(binding, sequence,
        ObjectReplicaDelta { base_revision:delta.base_revision, revision:delta.revision,
            edits:delta.edits.into_iter().map(|e| { let m=object_mark_from_wire(e.mark);
               ObjectMarkEdit { id:m.id,index:e.index,point_m:m.point_m,radius_m:m.radius_m } }).collect() })?,
}
```

`object_snapshot_to/from_wire` und `object_mark_to/from_wire` sind bitgenaue Umsetzungen der kanonischen Typen; kein neues Wachstumsmodell. Bei Rejoin zuerst `GuestObjectReplica::begin_session(new_binding)` und Reader bis exaktem Snapshot ausblenden. Bei jeder fehlgeschlagenen kanonischen Anwendung `GlobalCoopGuest::disconnect`, Reader verstecken und neue authentifizierte Session mit vollständigem Snapshot verlangen. Host darf den letzten enqueued Mark-Snapshot nur nach `Ok(true)` vorrücken; bei zu großem sparse Delta neue Session/Bounded Snapshot, kein Truncation. Guest `generation()`/kanonische Revision sind der Darstellungs-Invalidierungsschlüssel, nicht der bloße Transportfrontier. Die native Bridge/Globe-Darstellung hat dieses Opt-in und diese Anwendung noch nicht registriert; v4-Tests nutzen den echten lokalen Host/Gast-Link und tatsächliche `GuestObjectReplica` ohne zweite Autorität.

### Fokussierte Prüfungen

`cargo test --locked --offline --example forest_global_pose_wire_cpu -j 1 global_pose_wire_tests:: -- --test-threads=1 --nocapture` über den bestehenden E:-Cache mit Debug=0/incremental=false. Enthält bisherigen tatsächlichen v3-Controller-Test sowie drei neue v4-Prüfungen: bitexakter Codec mit Oversize-/Count-/Session-/Role-/Legacy-Mismatch; echter authentifizierter TCP-Opt-in, exakte Snapshot-/Sparse-Delta-Anwendung durch `GuestObjectReplica`, Rejoin mit neuem Sessionfrontier und unverändertem Ground-Frontier/Area; tatsächlich authentifizierter Guest versucht Host-Objektframe auf dem Socket, Host muss ihn ablehnen und trennen. Kein GPU-Lauf.


**Finale kombinierte CPU-Abnahme:** 4/4 bestanden, 21,36 s, 132 weitere Tests ausgefiltert. Kompilierung ausschließlich E:-Cache, 2m18s, ein Job. Der frühere v3-Stale-Test war beim ersten kombinierten Lauf abhängig von der Ankunft eines letzten bereits gequeue-ten TCP-Posepakets; isolierter unveränderter Test danach bestanden. Nur die Testlogik wurde stabilisiert: >0,5 s simulierte Gastzeit seit dem letzten **tatsächlich empfangenen** PoseConfirmed zählen und dieselbe weiterhin bestehende Session bestätigen. Kein Gameplay-/Pose-Timeout geändert. Finaler v3-Körper/Kamera/Avatar, Stale-Ausblendung und Rejoin erfolgreich; drei neue v4-Prüfungen ebenfalls erfolgreich.

```text
E249_HOST_POSE_WIRE bytes=349 pose_sequence=12 host_peer_distance=0.465000 exact_guest_body=true exact_host_avatar=true stale_hidden=true rejoin_sequence=1 epoch_session_version_rejected=true no_receipt=true
E249_OBJECT_TCP guest_host_frame_rejected=true no_receipt=true
E249_OBJECT_TCP optin=true actual_snapshot_delta=true rejoin_session=2 object_frontier=0,4 ground_frontier=0 wallet_area=0
E249_OBJECT_V4_CODEC snapshot_bytes=133 delta_bytes=145 exact_bits=true bounds_before_records=true legacy_optin_versions=1,3,4
```

## Host-eigene Scene-Pulse-Routing Schnittstelle (Ground/Object)

`GlobalCoopHost::tick_routed_observed(terrain, RoutedHostFrameInput, dt, owner, observe)` ist eine alternative Registrierung des vorhandenen Host-Takts; entweder diese Methode oder die bisherige Ground-Only-Methode pro Frame aufrufen, niemals beide. Host und authentifizierter Gast benutzen ihre schon bestehenden Host-Cooldowns und die vorhandene exakte FrostHost-Sequenz und Wallet. `RoutedHostView` enthaelt die wirkliche host-bestaetigte Kamera und Augenhoehe; `RoutedGuestView` enthaelt dieselben serverseitigen Daten plus exakte SessionBinding und serverseitig erlaubten Tool-Index. Keine Gast-Pose oder Objekt-ID wird zur Autorisierung angenommen. Die einzige Gasteingabe bleibt der bisherige normalisierte radiale Hint via `GlobalCoopGuest::request_routed_heat_hint(direction)`.

Der Session-Owner implementiert `GlobalRoutedHeat::resolve(query, frost, tool) -> Result<Option<RoutedHeatContact>, String>` per existierendem `resolve_heat_target` auf der vollen auftretenden Szene; Ground und Object werden weitergegeben, Blocked oder Miss nicht. Ground wird zusaetzlich gegen den aktuellen kanonischen Frost/Boden-Schnittpunkt geprueft. Fuer Object gilt der unveraenderte reale Werkzeug-Reach, niemals die Ground-Standing-Erweiterung. Objekt-Hit wird mit `live_body_point` an der aktuellen sichtbaren Geometrie gegen Kamera, Distanz und radialen Hint geprueft; `site` bleibt kanonischer unverformter Markierungsort. Ein Gueltigkeitsfehler erzeugt keine positive Area oder Objektmarke.

`GlobalRoutedHeat::commit_object(query, accepted, contact, frost) -> Result<bool, String>` ist ausschliesslich nach einem neu akzeptierten bestehenden Null-Area-Hostkommando und konsumiertem Clock-Gate erreichbar. Der private Witness `AcceptedObjectPulse` liefert exact binding, sequence, aim und pulse, aber kein mutables Frost/Economy. Der Owner re-pickt die aktuelle echte Szene mit strikt unveraenderter Werkzeugreichweite, prueft denselben kanonischen stabilen Site und nutzt den bestehenden `GlobalObjectMarks::confirm_reachable` Owner. Rueckgabe true nur bei echter Markierungs-Aenderung. Duplikat-ACKs rufen nie den Markierungs-Commit auf. Markierung ist rein visuell und erzeugt keinen zweiten Receipt, kein zweites Wallet oder zweite Heat-Cadence; bestehender vorgebundener Snapshot-/Delta-Owner bleibt unveraendert. Keine neue Wire-Version oder Object-Write-Anfrage. Ein Fehler im Commit nach autorisierter Null-Area-Operation ist kein Rollback und darf vom Session-Owner nicht als erneute Markierungs-Erlaubnis interpretiert werden.

Die Registrierung im echten nativen Session-Owner und kombinierte Zwei-PC-/sichtbare Szenenabnahme bleiben eigener Integrationsschritt. Das fokussierte CPU-Beispiel benutzt das bestehende GLB-Dorf, echte SceneContactQuery/Roof-Markierung und authentifizierte TCP-Pakete, nicht die native GPU-Darstellung.

**Kombinierte CPU-Abnahme mit Live-Hit-Korrektur a432ad66:** 5/5 bestanden, 21,02 s (132 weitere gefiltert), Build 2m02s, ein Job und shared E:-Cache. Einschliesslich v3/Legacy-Codec, v4 authentifizierter Rollenschutz, Snapshot/Delta/Rejoin und echte Seed42-GLB-Dachkontakte ueber TCP. Die Dublette wurde absichtlich bei nun fehlerhaftem read-only Szenenresolver wiederholt: identischer autoritativer ACK, keine zweite Markierung, keine Area. Zwei echte Objektmarkierungen (Host/Gast), ein exakter Ground-Receipt, derselbe Host/Gast-Cooldown je Peer, Fernziel/falscher Hint/fremde Session alle fail closed. Native GPU-/Zwei-PC-Abnahme und dauerhafter Session-Owner bleiben offen.

```text
E249_ROUTED_PULSE actual_roof=Building(PlacementId { seed: 42, village: VillageId(353), slot: 1 }) accepted_objects=2 exact_ground_area=0.009975696 duplicate_no_change=true cooldown_shared=true far_wrong_stale_denied=true
```
