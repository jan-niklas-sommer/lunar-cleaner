# E238 evidence triage: E225–E237

Read-only review of coordinated origin/main ca5530fa1747d32d74e9e7832d330bfeb30bcb27 (27 Dec 2026).
No ticket, source, asset, save, or dependency edits; no Cargo/GPU/audio audition
in this assignment. Existing historical receipts and new read-only verification
are distinguished. A = all original gates; B = real productive feature and
local technical gates, residual only shared final gate; C = substantive feature
or specifically required local witness missing/rejected. An unmerged branch,
ignored test, or standalone scene is not evidence that a production feature passed.

| Ticket | Current | Class | Exact outstanding |
|---|---|---|---|
| E225 | offen | B | Shared actual in-game blind/partner/rejoin mix plus E50/E68. |
| E226 | offen | C | Actual weak/rejected image; full cohesive representative native art scene missing. |
| E227 | offen | C | R5 visual rejection and 3/4 motion, opt-in and specific local gates missing. |
| E228 | offen | B | Shared E112/actual two-PC large-world load, network and rejoin route. |
| E229 | offen | C | Local 2×2 corner and crowded water visibility proof missing. |
| E230 | offen | B | Shared simultaneous native scaling/performance and Save/Rejoin route. |
| E231 | offen | C | Required actual local pipe, ship and two-placement visual gate missing. |
| E232 | erledigt | A | Combined simulator + real UI/Host/profil checks fulfilled already. |
| E233 | offen | B | Shared real mix, movement/observer/perf/package/two-PC gates. |
| E234 | offen | C | Original E197 test-context adoption absent, final current release smoke. |
| E235 | offen | C | Actual core sky present; local campaign moods/transition/flight absent. |
| E236 | offen | C | 18 integrated/registered and visible statically; local movement/anchor/LOD/actual Volume gate missing. |
| E237 | offen | C | New menu branch not on audited Main; actual local route/layout/mode/visual matrix missing. |

## B: specific shared acceptance checklist (not passed yet)

**E225 – audio.** Ticket and docs/audio/E225.md, E225-Runde2.md,
E225-Spieltest.txt, Klangvergleich.html. Main audio commits f3c9387 (47
effects), 3abfa75 (20 reworked), e4e5387 (9 more and lighter-wheel event).
Actual generation reproducible byte-for-byte, 48 kHz PCM16 mono, no
clipping, loop edge measured; published source/spectra/seeds. Five native
Solo actual event runs, 16 audio regression tests and 94 decoded gallery
clips. Offline audition documented; no actual in-game blind result, previous
system recording contained unrelated audio. Finish within shared actual
E50/E68/E110/E225/E233 audio run: process-isolated level-matched before/after
recordings, randomized same-scene cue recognition and confusion table
(fictional melt/work onset/end, vehicle), drive/load/perspective, audible
warnings beside second working player, after Rejoin. No invented listening.

**E228 – networking/save correctness.** E228-host-save.md,
E228-E231-independent-cpu.md, E228-pose-stream.md, E228-purchase-identity.md,
E228-golden-v4.md. Central actual 48f768f: 567/0/12 incl real pending
terrain delta at capture tick3, 7509 bytes; active peers continued to tick5
without replacement snapshot, stale/cancelled save target and exit guard
passed. Actual 778fc1ff 3 purchase+3 worker tests passed, full570/0/12.
Actual complete pose+order+worker 579/0/13, target E228 11/0/1 (ignored
one-time exporter independently really run); combined model-stage bec2770
580/0/13. Actual host/guest via Localhost WebSocket, withheld paid depth
ACK; 285-byte pose frame, guest terrain tick2 while poses moved, late exact
paid terrain tick3, subsequent exact convergence6, old frame ignored on
fresh Rejoin. Golden normal EISPLAN1 f517633 70877 bytes
D7B110A9EDF11BC0400CE3AD93792FC304AC9B1C4402FD8565D7688396C5ABE0,
explicit export/load pass, no rebooking, 40 fields/9 complete/11 residual.
Production worker, Protocol6 pose stream, exact order+retry guards on Main.
Shared E112/E228 actual two playable processes on both PCs, simultaneous
work/movement + real lag/pending ACK while saving; same item twice/delayed
exact order retry/drop/Rejoin with normal UI+wallet/snapshot. Small+R2000
endgame actual network bytes, pose-age P50/95/99, tick/frame time,
save duration and join duration. No throughput guarantee inferred.

**E230 – scaling.** E229-E231-cpu.md actual 9a43410 539/0/12:
7/7 common statistic/nature regressions. Real E97 volume canonical
incremental statistic and validated V4/replay/delta reconstruction, shared
HUD/first-steps value; nature revision/selection removes repeated stable
sort, tracks counters. E228-E231-independent-cpu.md 48f768f later
567/0/12 total, focused E230 9/9 actual: eight bought robots, 12 stable
ticks zero refits and write changes, unrelated same-patch heat zero
refits, true rim updates only Robot0, full settle 0.070000000m, Host/Gast
real E97+Robots replica pose equal; natural 1.163890043m support drop,
first tick 0.066666666m, no stale cache while settling. Productive paths
on Main. Remaining native robot-view and LOD/no pop-in portions belong
to the shared measured scaling route: stationary camera then fast flight
through dense forest (actual ~6k candidate case, not little 191-model
Studio), many unchanged parked bots plus localized support change,
old/new worlds save/load/rejoin exact statistics. On same seed/hardware/
camera/quality CPU/GPU and RAM/VRAM P50/95/99, sort/candidate cost,
drawcalls, support/view refits, serialization and actual network bytes
separately. Verify visible grounding and continuity on that actual route;
no speed-up claimed before measurement.

**E233 – UI/Audio/Visor/Overlay.** Production E233.md (7df7c29
491/0/11) actual six typed previews in main and Pause, real PCM/gain,
muted stops, gate/replace and warning keep; no speaker audition inferred.
Actual production VisorWorldAnchor mirrored to AbsolutePosition in
src/fx/studio_bridge.rs; 3 Core regressions. Native Studio visor rebase
A/B original 1000.102m error corrected to max 0.00000003m, one confirmed
event; overlay12 formats for12 samples/192 updates,0 hidden,5760 native
measured frames (standalone, not production perf). Later actual native
E191 pair ab41a87: docs/review/e191/ab41a87-pair/README.md and
E191-native-pair.md, 2 exits0, 7 independently inspected originals,
real epochs2,3,4, three TCP relay connections; settings modal preserved
on actual native reconnect and real Retry lifecycle. One genuine Join
request queued deliberately under settings by test-only adapter, not
claimed normal Retry control. Remaining E191/E233 final isolated heard
six previews main/pause/mute/parent levels/replacement, six ambience
loops and actual L/R in exact release, no residual/double audio;
high-speed flight/recenter active Visor no jump/repeat, observer/4Hz
performance, controller/keyboard and actual two physical PCs/host/guest
settings/back/save/rejoin. Studio native alone is not real in-game flight.

## C: local defects or missing gates

**E226** actual Rim A/B 326bfc4 same camera, seed and true paid
360.152527m³, 0.8090m real water, released pine; sky friendlier but
angular ice, thin dark nature, muted water. e3b4204 A/B moved water
saturation .0612→.1135 accepted opt-in only. Later actual snow
candidate ab41a87 rejected; foreground HSV saturation .0111 vs .0177
previous B, still almost grey, reverted narrowly. Current static sky
default and Cozy HUD do not close whole art ticket; need genuinely
cohesive representative frozen→thawed scene and native close/flight/
movement water/nature/base, then shared comparison. See E226.md and
docs/review/e226/{326bfc4,e3b4204,ab41a87}/README.md.

**E227** actual 94613cc binary 795/0/13 CPU. Same-camera R5 native
before/thin/released mechanical pass but visual shape/seam explicitly
rejected: thin mean abs RGB difference .002, >10 diff only .00768%;
released .0012/.0063%. R4/R5 opt-in, not ordinary completed behavior.
Actual native R4 motion same build3/4: walking lip, vehicle lip, walking
wall passed; vehicle near-wall strict witness failed, quiet peak
progress1.6681m (no missing-contact/jump/teleport, but required expected
witness absent). No complete closed orbit/start sphere/multi-seed/LOD
seams/object optics/motion suite. E227-r5-native-doti.md and
docs/review/e227/94613cc. Scoped R6 diagnostic 0218252 not in audited
base; no declaration of PASS. Diagonal selection separate from dark
interior facets, actual submitted geometric witness needed.

**E229** E108 genuinely wet tile against104 closer dry; two camera
positions coarse/fine CPU13/13 on195e2ef, actual E97 diagonal+chart
normal dependency2/2 on9a43410; current production halo/staged
atomic publish. Existing older E108/E109 native scenes do not prove
new crowded-water and 2×2 corner native picture. Mesh builds still
per complete synchronous job behind 5-ms outer budget; requirement to
change job scheduling depends on measurements. Need targeted actual
corner full/incremental comparison and two-view visible water local
proof. Shared route afterwards measures P95/99 remesh/upload/queues,
RAM/VRAM and unchanged payment/save/rejoin; E227 visible issues not
passed from CPU halo test.

**E231** 9a43410 real 12/12: true two robot buys with same pose
reserve distinct valid positions before exact order debit, receipt and
Replication; source/request budgets, actual built pipe axis, true
confirmed in-game feedback. 48f768f later 14/14 actual gas/power
callers rotate multi ticks legacy/Volume, independent sources retain
service, finite resource not overdrawn. Not a general proportional
fairness claim. E231-feedback.md states actual pipe surface opaque;
separate surface light strip + interior bounded path tested CPU only.
Specifically required local actual native pipe effect across depression/
slope, visible ship feedback and two actual purchase placements
missing. Shared Host/Gast/Rejoin follows; later E136/E213/E214 allocator
contracts documented, not falsely equated with future batching.

**E234** current isolation implemented in main.rs bootstrap before state,
test_world.rs, save.rs/campaign.rs and guarded developer console/replay;
protocol separation, lease, valid EISPLAN1/EISTEST1 envelope, explicit
allowed target, no official progress for test contexts. tools/soak exists
and calls existing test_world.ps1/QA (E196). Package rule/negative and
CPU Save/Load isolation regression present; actual local native
Host/Gast test across marked profiles in ab41a87 known. E234.md,
E191-E234-paketvorbereitung.md. New authentic release verification below.
Original "Fertig, wenn" explicitly says E115/E195/E196/E197 use same test
context. E197 src/dev/live_balance.rs not in inspected Main, so this
future adapter requirement is not merely an unperformed shared test.
Keep original C until actual adoption or coordinator explicitly separates
that piece as dependency. No claim old normal save corruption. Latest
current source still needs exact release fresh extraction/normal start/
marked intentional fixture proof, regular synthetic bytes/official
progress protected. No personal saves read.

**E235** Studio reference and actual standalone 4 motifs, 11 720p,
pixelidentical, one pass/cubemap; native Core326bfc4 clear and 4384a40
actual ordinary static Volume photo isolated Sandbox1600x900 real
F10/F12 callback. Source newer than ticket text: aa8d062 E126, 3932b73
E127 productive feed in src/e226_sky_preview.rs from FrozenCampaignProfile,
actual volume tick/bed radius, same SunKey/ambient and sky, weather/
painted mood, no new clock. CPU tests exercise local E126/E127; actual
integrated native 4 moods/transition/flight still absent, real core
static-only proof. E126/E127 docs explicitly still lack native local
campaign land/weather/time, E126 actual station-light fixture also
missing. Need integrated day/night/weather+orbit/drive lighting evidence,
then shared graphics profiles, physical rejoin, release/perf. Studio
reference not gameplay visual gate.

**E236** actual all 18 originals/54 derived GLBs on Main. Initial3
actual native before/after/contact sheets/LOD changes, all15 remaining
static visible in7f99403 (E236-doti-native/15-models-visible.jpg and
receipts.json). Native Legacy-Solo (no --volume), some tools from
synthetic partner after readiness frame900; no missing active registry.
Combined49f4fc4 592/0/13 CPU; 678 transform checks, actual registry and
package paths/negative passed. E236-qa-doti.md retains actual local
own-hand contact/grip, cockpit/instrument, motion suspension/ground,
slow bidirectional LOD/joint transitions/grazing Z-fighting, actual 3D
Volume and real partner/rejoin. Specific local model quality witnesses
not fulfilled; not only shared perf. Release verifies packaged availability.

**E237** at ca5530f, git merge-base --is-ancestor 7a35835 HEAD exits1.
Actual branch navigation delta not on audited Main. Existing core
locale/settings/controller/pause/production routes do not imply new
multi-mode world selection or all six native E237 screens with real
save state+DE/EN720p/ultrawide focus/keyboard/controller semantics.
Require integrated routes and local witnesses, then E33/E191/E158
shared gates. Do not promote solely because branch exists.

**E232 already A:** ticket done. 2,976 old-area-model rows reproducible,
20/20 tool tests,16 synthetic initial-pause A/B pairs; actual combined
Rust7ec1fa3 suite504/0/11,9 real UI/host/catalog boundaries including
149999.99995 vs150000 and actual order receipt; exact geodesic rounded
profile limits, unchanged4842 standard fields. No balance change and
not a substitute for E194 real volume calibration.

## New actual local read-only release check (older authentic build)

Inspected Jan's designated E236-Testversion-20261227 package, no normal
player profile. Authentic local release folder and ZIP named
Eisplanet-0.1.0-4a63e4aa1c5e-win-x64-20261227T162159Z-4d771a69.

- Actual ZIP SHA256 13CA963BB7C5124BE119F21CDBB73FFB613D0C195CD655189C0C8D778F865581,
  byte length100158102; actual manifest SHA256
  1918E554503CFAFA1C7F49A68879DC7311D0E3EEFCA6EC61439A9F52D760D70C,
  both exactly match LATEST.json.
- Actual shipped Verify-Playtest.ps1 -Directory <existing extracted directory>
  exit0: 2,564 actual files SHA256 fully checked, commit
  4a63e4aa1c5ea8b7e2e32e262368053644fd767c. Manifest release/locked,
  1,357 runtime assets; 415 dependency notices.
- Current repo Python verifier
  python -B tools/verify_e191_package.py --verify <same directory> --ambience
  exit0: exact467 Studio files actual byte/SHA. No writes or game process.
- It is the real earlier build, unlike simulated fixture EXEs in package
  rule tests. Not a fresh export/extraction/native startup of ca5530f
  or proof of later campaign. Substantive E234 requirement and final
  shared current release must not be waved away. No upload/file change.
