# E249 / E248: V12 Compact-Frost-Netzwerk

## Phase A - isolierter Quellcodec

V12 bleibt ausserhalb des bisherigen V1--11-Postcard-Parsers und ist
noch von keinem echten PreviewCoopHost/Gast ausgewaehlt. Der feste
FSTNET01-Header behaelt die echten WorldIdentity/Peer/Session-Felder,
die getrennte Version 12, Richtungs-/Reserved-/Laengenpruefungen und
eine Checksumme. Authentifizierung bleibt Aufgabe der tatsaechlichen
bestehenden Verbindung; der Codec erteilt keine Berechtigung.
Hello/Welcome und Resync verwenden die vorhandene bounded FRCREP01-
Darstellung des einen echten Compact FrostHost mit exakt gemessener
Frostflaeche, Peer-Frontier und beiden kompensierten Paid-Bits. Die
aktuelle Bindung muss im echten gespeicherten Peer-Frontier enthalten
sein; neue Session muss die vorherige uebersteigen. Die Byteobergrenze
bleibt 64 MiB inklusive existierendem Verbindungsheader. Eine volle
feine Kugel aus sechs ClearRuns wird nicht in Einzeltiles expandiert.

V12 Recovery fordert aus dem tatsaechlichen aktuellen FrostGuest genau
seine bestaetigte Source-Sequence und Paid-Bits. Der Host akzeptiert
keine zukuenftige Frontier und bei gleicher Source keine anderen
Paid-Bits; er liefert den einen aktuellen bounded Compact-Snapshot.
Keine Wiederholung alter bezahlter Aktionen und kein Replay ohne echte
historische Korrektur. FrostGuest::resync_compact prueft Monotonie,
einschliesslich gleicher physischer Maske und exakt gleicher Paid-Bits.

Neue V12-Deltas enthalten die bestehenden echten Leaf-Zustandszeilen,
den autoritativen akzeptierten Command und exakte vorher/nachher
Paid-Value-/Correction-Bits. Der echte FrostHost haelt nur einen
schwachen Pointer auf den unmittelbar zuletzt akzeptierten
Arc<ReplicaDelta> sowie genau dessen korrekte vor/nach-Werte. Kein
zweiter Frostzustand, keine zusaetzlich gehaltene grosse Delta-
Allokation, keine durch Replay/Restore/ACK erfundene Quittung. Nur der
aktuelle echte Arc kann als V12-Delta kodiert werden; gleichwertige
Kopien und superseded Deltas sind keine aktuelle Quittungsquelle.

Dynamische Row-Laengen/Tags/Sortierung/Koordinaten/Skalare werden
geborgt vor jeder Allokation validiert, maximal 400000 Leaf-Zeilen
und 4 Mio wirklich gescannte partielle Zellen. Vollstaendig bisher
unberuehrte Clear-Tiles verwenden dieselbe analytische Flachenregel,
kein pro-Clear-Leaf Zellumlauf. Aktueller Guest prueft exakt das
vorherige kompensierte Paid-Paar, naechste Source, physische
Vorher/Nachher-Skalare, echte Zahl geaenderter Zellen und deren
kanonische Flache (E248-Quadrilateral-Rundungstoleranz) vor dem einen
vorhandenen FrostGuest::apply. Duplikate allokieren kein Delta,
aendern weder Frost noch Paid-Frontier. Snapshot/ACK zahlt nichts.

Quellregressionen enthalten echte akzeptierte Compact-Quittung,
Nullquittung, manipulierte korrigierte Paid-Bits mit neuer Checksumme,
Duplikat und Source-Gap, echte Compact-Resync sowie physisch volle
feine sechs-Run-Checkpoint-Bootstrap-Fixture. Keine Ausfuehrung,
kein Build/CPU-/GPU-/Netzlauf in diesem Schritt.

## Noch offen (Phase B und danach)

Explizite separate Compact-Network-Profilauswahl (nicht die lokale
Compact-Extended-Station-Auswahl), tatsaechlicher PreviewCoopHost/
Guest-Handshake/Recovery mit diesem Codec, echte einzige Host-Wallet-
Gutschrift aus AreaReceipt plus kompensierten vorher/nachher-Bits,
kein Legacy-Snapshot im Compact-Netz-Owner. Authentifizierter optionaler
FRSTORC1-StoryView erst am wirklich akzeptierten Compact-FrostGuest-
Frontier. Historische V1--11-Varianten und die bestehenden lokalen
V5/Compact-Station-Profile bleiben unveraendert. Keine Netzaktivierung
oder Freigabe mit diesem Commit; E249/E250 bleiben offen.

### Phase B: actual selected socket/replica owner

Source candidate only; the two-computer build, authenticated welcome/resync,
native selected launch/save/rejoin and visual/CPU acceptance have not run here.

- Explicit GlobalCoopWorld fresh_compact_with_story / for_compact_network_with_story
  select the independently frozen compact-checkpoint world profile, only Normal
  direct tool-only/no-reward story. Old constructors retain the historical
  profile and leaf protocol. Mere packet contents never select compact.
- Actual Host owns the same FrostHost and ForestEconomy, restores the exact
  already validated compact state with renewed local/guest session frontiers,
  and consumes each positive accepted compensated AreaReceipt exactly once.
  Zero commands, bootstrap, resync, duplicates and ACK never pay. Compact
  wallet/source checks precede socket start and each authoritative mutation.
- Host connection sends V12 actual compact Welcome; actual authenticated
  guest recovery asks with its own sequence and both paid bits; current Host
  replies with one reliable bounded compact snapshot, not historical replay.
  Existing socket authentication and reliable queue are reused; no extra
  network owner. The guest binds only after fully validated expected world,
  session and shape, consumes actual V12 deltas with same renderer/proof event,
  and rejects old leaf/replay before postcard allocation. Existing fixed
  control movement/pose/time/ack frames remain valid.
- GlobalCoopHost::compact_authority is the actual borrowed selected authority
  for subsequent bridge checkpoint capture. Historical snapshot/restore
  entrypoints are not the compact mode. Native/bridge selector still separate;
  compact Extended/V5 remains Solo-only, compact story view not activated.

### Phase C: actual bridge/controls and bounded story demand

The existing GlobalSessionBridge/GlobalSessionControls construct explicit
fresh_compact_host_scoped, resume_compact_host_scoped and join_compact_guest
using the same runtime/scene, one actual Host or authenticated read-only Guest.
The selected compact token is exact and immutable across Solo/Host/Guest.
No separate native game mode or legacy leaf materialization. Explicit compact
Host capture passes the borrowed actual FrostHost (with exact peer/source and
paid correction frontier) to the same typed atomic compact writer. Guests
cannot save; cold Host resume preserves actual epoch and renews sessions.
Select a separate Host slot from Solo in the native chooser despite the same
typed suffix: no role promotion or implicit migration.

Optional read-only story now uses the same bounded existing request queue in
explicit V12 worlds, selected FRSTORC1 response only. Both magics have raw
optional routing/size bounds independently of reliable paid messages; actual
selected Host/Guest only accepts its own magic, exact authenticated binding
and current source. The V7 request stays fixed and exact, never sent to an old
Host by this distinct compact world selection. Bridge verifies current actual
profile/shape and real compact physical region buckets, and never reconstructs
a global leaf snapshot. Same-source cache and demand coalescing remain; missing
or stale Guest presentation unavailable, not fabricated. Existing historical
extended V7 and all prior paid protocol encodings unchanged. No native launch
flag, no compact Extended Host, no tests/builds executed; central fieldbook
and real two-computer validation remain separate.

### Phase D: actual native selected fieldbook V12

Source candidate, not the normal released default. Select on matching builds:
FOREST_FIELDBOOK=1, FOREST_FIELDBOOK_COMPACT_NETWORK=1, EXTENDED unset/0,
COMPACT_SOLO unset/0, NORMAL_WORLD/Sandbox and prior optional V8--11 off.
The existing Solo/Host/Join/Continue menu chooses one actual role. No new
visible game mode or automatic fallback. For local or Host durable roles
provide separate private FOREST_BOOK_COMPACT_SOLO_SLOT and
FOREST_BOOK_COMPACT_HOST_SLOT, each extension forest-globe-compact-checkpoint;
normal foreign/legacy slot variables fail closed, matching private paths and
roles are checked before start/resume and every save. The private Host invite
output and actual configured local/private-LAN scope remain the sole existing
transport workflow. Guest copies only the authenticated invitation; no local
slot or economy. Old COMPACT_SOLO remains explicitly Solo-only.

Guest Map/visit demand now uses the authenticated selected compact world and
FRSTORC1 view automatically only under V12. Extended V7 still needs explicit
old compatible opt-in. Pending map, post-poll stale close and actual confirmed
body/frost/story proof unchanged. A local mouse click on the real displayed
map image can place a single body-space ping using the pinned Bevy physical
viewport/computed UI node inverse and actual current raster/world/source;
right click clears. No paid/network/story effect, no second map. See
E265-local-map-ping.md. Native test matrix, real two-PC session, cold Host
resume, Guest reconnection and DPI/input visual proof still deferred.
