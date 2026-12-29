# E263 - optionaler Host-Werkzeug-Beobachtungskanal V13 (Phase A)

**Stand:** ausschliesslich begrenzter Codec als Source. Keine Aktivierung,
kein weiterer Gameplay-Owner, kein Test/Build/Netzwerk/GPU-Lauf. V11-Hauch,
V12-Compact und alle alten Wire-Formate bleiben unveraendert. Das Feldbuch
und die Verbindung verhandeln V13 erst nach dem realen Owner-Anschluss.

## Unveraenderte Autoritaet, getrennte Wire-Version

`global_remote_tools_wire.rs` definiert einen getrennten optionalen
`FSTNET01`-Header mit Version 13, bestehender verbindlicher Empfaenger-
SessionBinding, eindeutiger Richtung, exakt begrenzter Postcard-Huelle
(Gast <=128 B, Host <=1024 B inklusive Header). Nur Subscribe vom Gast;
Ready/Unsupported/Frame vom Host. Die generischen V1-5-Paketdecoder lehnen
V13 vor Body-Decode ab. V11 bleibt Hauch-only, V12 benutzt seinen bestehenden
separaten Compact-Frost-Codec. Keine Aenderung alter Discriminants, keine
Befehle, Ansprueche, Eingaben oder Wallet-Operationen in V13.

`RemoteHostToolStamp` nennt die echte Host-Session, tatsaechliche
Ausruestungsgeneration, Index optional (None = Hauch/nicht verfuegbar),
kanonische Source-Frontier und bestaetigten Owner-Frame. `RemoteHostToolsFrame`
traegt hoechstens vier zusammenhaengende feste `Option<RemoteHostToolEvent>`-
Slots. Keine beliebig grosse Liste, kein Replay-Archiv. Jedes sichtbare Event
nennt separat dieselbe echte Selection-Generation und denselben Index, damit
alter Launch nach Shopwechsel nicht als neues Werkzeug gelesen wird.
Index 0 ist dem bestehenden V11-Hauch exklusiv vorbehalten.

- Direct 1..9 benoetigt den echten akzeptierten Host-Command/Source und dessen
  vorhandenes Kamera-/Kontakt-Read. NoContact ist absichtlich nicht enthalten:
  der lokale Host-Direktpfad besitzt dafuer keinen akzeptierten kanonischen
  Befehl, und lokale Klangaktivitaet ist kein bezahlter oder sichtbarer Treffer.
- Configured 10..13 benoetigt Originallifecycle mit Launch-Command/Source,
  Serial, echter Mount-Generation und bestehender Owner-Zeit/Phase. ActivationOnly
  hat keine Position/keinen erfundenen Einfluss. Ground-Terminal muss den echten
  separaten Host-Receipt (Host-Session, Source, Command) nennen, Object-Terminal
  bestehende Source/Markrevision. Kein kuenftiger Source-Wert, kein falscher
  Empfaenger-/Initiator-Wechsel. Bereits vorhandene V9/V10-Shape-Checks werden
  ausschliesslich strukturell wiederverwendet, nie als Gast-Command oder
  Equipment-Grant. Ein Local-Host-Geraet wird nicht als Gast-Ausruestung gespeichert.
- Auswahlmismatch, mehrfacher Direct, widersprechende Launch-Serials und
  unkanonisch gelochte Slots lehnen ab. Ein Started und passendes Terminal im
  selben Frame duerfen nur in echter zeitlicher Reihenfolge erscheinen.
  Ein Terminal eines frueheren Launches benoetigt spaeter auf Empfaengerseite
  den echten zuvor beobachteten Started-Datensatz; der Codec erfindet ihn nicht.

## Reale Phase B/C - bewusst noch nicht aktiviert

- Separate begrenzte optionale Transportqueue, nur explizit verhandeltes V13,
  reale aktuelle Gast-Bindung. Nie bezahlte Daten/Control/Story/V11 verdraengen.
  Optische Frame-Stempelung nach realem Host-Shop/Owner-Frame, Fehler- und
  Selection-Recheck; Generation nur bei echter Auswahl aendern, None bei
  unbekanntem/ungeeignetem wirklichem Geraet. Kein zweiter Owner-Takt.
- Echter kanonisch akzeptierter Host Direct-Read und vorhandene configured
  Launch-/Terminal-Tokens, Ground-Due-Receipt und aktuelle Objektmarkrevision
  exakt binden. Die bis dahin reinen `HostConfiguredEffects`-Metadaten fuer
  Gaeste auch fuer tatsaechliche lokale Host-Owner-Lifecycles ableiten, kein
  geschaetztes Ereignis aus Delta oder Input. Kein neuer Command fuer
  Direct-NoContact. Nur aktuelle, einmalig verbrauchte Beobachtungen, kein
  Nachspielen alter/unsichtbarer Events nach Ausruestungswechsel oder Pause.
- Gast akzeptiert erst eigene echt angewandte autoritative Host-Delta-Tupel
  derselben Bindung (auch bei V12), aktuellen Welt-/Source-/Frame-/Equip-Stand,
  exakten Ground-/Object-Beweis und vorhandenen Started-Gate. Keine Bootstrap-/
  ACK-/Rejoin- oder Configuration-Paketverwechslung. Optische Selection-Lease
  und aktueller Original-Remote-Avatar/Tool/Outlets sind keine Gameplay-Uhr.
- Das eine bereits vorhandene Remote-Originalmodell und feste SharedToolEffects-
  Slots, Original-PCM und begrenzte Remote-Stimme erst mit dem gleichen
  authentifizierten Read anschliessen. Keine unsichtbare Art aus dem falschen
  Akteur, kein echtes Kontaktbild bei fehlendem aktuellem Read. V11 bleibt
  alleiniger Reverse-Hauch.

Unausgefuehrte Quellregressionen: die direkte erlaubte Indexmenge, kein Dry-
Fallback, falsche aktuelle Selection, doppelte/gelochte Slots; tatsaechlicher
struktureller configured Ground-Tuple, falsche Host-Session/Future-Source und
Started/Terminal-Reihenfolge; Wire-Version/Richtung/Binding/Bound und Trennung
von V11/V12/generischem Packet. Keine tatsaechliche Freigabe behauptet. E250
spaeter echte optische/nicht-opportunistische Zwei-PC-Probe, Upgrade/Shop/Swim/
LOD/Pause/Rejoin und Source-/Mark-Lifecycle-Gates mit vorhandenen Budgets.


## Phase B: actual owner / authenticated Guest source (static only)

- V13 now has an independent one-slot bounded ingress and egress on the
  existing authenticated websocket. Reliable Frost/object/command events are
  drained first. A full optional lane discards only that optical notice, not
  authority, V11 Hauch, V12 compact, story, pose, or equipment replies. Worker
  drops oversized V13 before copying into its queue. Subscribe/Ready is
  current-binding-specific; both sides explicitly enable before owner polling.
- `GlobalSessionBridge::enable_remote_host_tools_v13()` is available only on
  an unstarted real extended network owner with existing confirmed world time.
  Guest `remote_host_tools_v13_status()` and `remote_host_tool_stamp()` are the
  future native selector/read seam. No native flag or UI is enabled here.
  `GuestEvent::RemoteHostTools { binding, frame }` contains only verified current
  selection and surviving accepted observations; state expires at 650 ms.
- Host refreshes real supported/owned selected equipment before dispatch and
  after shop. Index zero is V11 only, no-source/unavailable is `None`. Exact
  generation and actual Host session plus canonical confirmed frame/source are
  repeated in each optical frame. Current original routed direct tools 1..9
  can enter only after the actual canonical accepted local receipt and object
  callback; no input prediction, no fake direct dry action, no guest/fleet/robot
  attribution. Existing V11 dispatch remains unchanged. Object events require
  the exact actually sent mark frontier. Idle stamps are bounded to 100 ms.
- Configured tools 10..13, only on the real configured capability, use separate
  read-only provenance attached to the existing accepted queue serial, actual
  command/source, mount generation, and observed owner time. Existing V10 Guest
  notices are preserved; their shared lifecycle shape conversion is unchanged.
  Terminal ground names the true due canonical receipt, object the actual mark
  revision. ActivationOnly is the genuine consumed no-contact offer; it does
  not spawn another simulated effect. No queue, clock, payout or ray owner is
  duplicated. Actual shop selection changes invalidate old-generation notices.
- Guest accepts direct/launch/ground due only against distinct actual applied
  HOST_PEER receipt tuples from its own canonical replica (old and compact),
  never welcome/recover/ACK/retry. Direct positive/empty and configured launch
  zero are checked; one proof can be consumed only once. Terminals require a
  known current Started identity, due time, and exact independent ground receipt
  or object revision. Current canonical object replica then independently
  filters object marks; only current binding/selection is exposed. Lower or
  conflicting selection/frame/source frontiers, repeated current-frame events,
  stale lease, lost scene/connection/recovery clear or reject presentation.
  Optional congestion never synthesizes/retries old effects.

Source fixture added for actual applied tuple requirement, exact first use and
replay rejection, configured start/due proof and selection rollback. No compile,
CPU fixture, game, network, GPU or audio run in this source-only lane. Native
V13 selector plus actual original current Host prop/outlet, bounded shared FX
pool/audio and visibility gate still required before activation; no native
claimed. Grouped colleague E250: build explicit both-peer V11/V13+V12 profile,
observe all14 with changing real selection, real contact/dry configured and
due effects, stale/hidden/disconnect/rejoin and optional lane backpressure,
no duplicate audio/impact or gameplay/paid/source changes.


### Exact configured owner clock for V13 presentation

V13 is not a V10 subscription and its confirmed WorldTime frame serial is not
an elapsed-time estimate. The current authenticated Host stamp now carries
`configured_owner_bits: Option<u64>` (canonical finite nonnegative f64 bits),
exactly when that real selected tool is configured. This is the existing
`PreviewCoopHost::configured_owner_now_s()` sample used by the same genuine
configured queue, not a second clock or a wall-clock extrapolation. Events
cannot claim a newer observed owner time than this current stamp. The Guest
rejects rollback even across selection changes or a direct-tool interlude in
that same Host/session binding; recovery clears presentation but retains the
frontier, actual new binding resets it. `stamp.configured_owner_s()` returns
that same actual lease-bound read to the native presenter. Direct/Hauch and
unknown selection never get a fake clock. Existing V11, V12 and other wire
formats unchanged; V13 is still not native enabled. Source fixtures extended
for missing, invalid, foreign/direct, future and rolled-back clock, not executed.
