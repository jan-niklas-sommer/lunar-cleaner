# E265/E271 - one normal product bootstrap contract (source preparation)

**No registered product startup, not approved, and not a second playable mode.**
The current native example/Fieldbook entry and all candidate scripts/slots
keep their existing behavior. The native source now declares the isolated
typed product prerequisite and shares its existing private file owners with
future approved typed calls; those calls are not currently selected.
Normal ForestSurfaceV1 is the one future sole product. The selected compact
normal HD V7 tracked Solo and actual same-bank HD V16 on-foot Host/Guest remain
separate review profiles, not an equal complete gameplay cohort. V16 is not a
Fleet/Station/Industry/Storage/Jetpack/robot-track network profile.
Do not enable the normal startup before genuine same-world feature completion,
actual E250 acceptance, E271 package and reproducibility/license verification
and protected documented remote Legacy archive. No save migration at all in
this phase; any later migration is a separately decided post-feature project.

`src/forest_planet/product_startup.rs` is the isolated std-only typed path and
role contract for the future actual single entry. `ProductStartup::prepare`
first checks the **compiled** approval record (`None` now); no filesystem,
launch flags, user folders or writes are accessed when it is absent. Only the
future actual reviewed product cohort may supply the compiled source commit,
exact asset-manifest and balancing bytes, and distinct actual authoritative
Solo and Host checkpoint/profile terms. The read-only `ProductCapabilities`
values include the real verified tree tag, optional Fleet bank tag, exact
optional frozen robot-track support profile bytes, configured heat, Station,
Industry, Storage Power, Jetpack, research, progress statistics and world time.
Incomplete roles can be represented honestly (the V16 on-foot role has no
Fleet/robot terms), but compiled product approval requires both complete and
equal capability readbacks, including nonzero verified Fleet/HD tags and the
same bounded exact original robot-track terms. Each role still has its own
actual frozen owner profile and own checkpoint extension; there is no invented
shared profile hash or old save migration. Guest matches only the exact Host
profile/capability read, not a second wallet/world/slot. A
candidate descriptor, environment setting, JSON `release_approved` value or
renaming the example cannot produce that approval. Actual owner/peer profile
and original bank readback must pass `check_actual_role`; it is not an owner
factory or authority proof in place of the real E249/HD constructors.

- Actual `current_exe` must be the installed `eisplanet.exe`; asset root is its
  sibling `runtime-assets`, never cwd, `FOREST_ASSET_ROOT` or a dev override.
  The actual directory/ancestor/file paths must be plain/non-reparse, the
  package must not have a candidate descriptor, and the bounded asset-manifest
  and balancing file bytes must exactly match the compiled cohort. No invented
  digest, no claim of full installed asset hash verification by this small
  read. Existing build/offline SHA256 inventory, licenses, and the actual
  native original asset bank verifiers still have to establish and bind the
  full source closure to this root. `ProductStartup::asset_inputs()` now
  returns a borrowed opaque approved root/common original tree tag. The real
  native bank must verify this exact root and compare its current verified
  root/tag read with `check_hd_bank_read`; a root string or a marker is not
  an owner/bank proof. The current development wrapper's environment readers
  cannot be used to configure the future normal entry.
- Private product files are under the actual OS platform LocalAppData folder
  in the actual user profile, `Eisplanet/ForestSurfaceV1/ProductData-v1/`.
  The isolated `product_platform_folders.rs` uses the real Windows shell
  `SHGetKnownFolderPath` with the exact current-user `FOLDERID_Profile` and
  `FOLDERID_LocalAppData` GUIDs, zero flags (no create/default-path override),
  null current-user token, bounded NUL-terminated UTF-16 read and matching
  `CoTaskMemFree` on every returned allocation. No dependency, externally
  injected folder path, environment fallback, other-user query or enumeration.
  Non-Windows fails closed. `ProductStartup::prepare()` calls the private
  provider only after compiled approval, developer-switch rejection and exact
  installed package input checks. Approval is still `None`, so this code has
  not queried or touched any user folders. Stable
  namespace is not package/commit dependent, contains only its fixed new
  `solo.<approved checkpoint extension>`, `host.<approved extension>`,
  existing native preference names `language.forest-language` and
  `audio.forest-audio`. Guest has no checkpoint path and does not resolve any
  owner slot. UI preferences are not a checkpoint.
- Only dedicated directory components are created, after approval and exact
  package-root checks. No discovery, import, reset, deletion, enumeration or
  overwrite of old `spielstand*.eis`, `einstellungen.toml`, candidate saves,
  or any other personal file. An empty, redirected or nonregular selected
  file is a hard error, never a fresh slot. Existing regular selected file
  yields a Continue path, still requiring the existing actual typed loader;
  Fresh is only an absent path, with the actual E249 no-clobber create-new
  writer. The exact approved private data root can mint typed future Host invitation
  targets and selected private Join/preference paths, but this preparation
  creates/reads no token or invitation and writes no checkpoint/preference
  contents.

Future remaining actual integration after full compatible authority: pass this
one typed start configuration to existing fieldbook, asset server, verified
bank constructors, local preferences and explicit private Host/Join controls
instead of mutating any environment key or adding a launcher/gameplay owner.
Preserve the exact role/frozen world/checkpoint proof and private invite path
contract. The actual Known Folder provider is now implemented and isolated;
its real future call remains gated by approval. Add typed actual product
entry/role selection and complete shared capability integration, full native
display/input settings, E271 immutable build identity/package and cutover in
the normal entry only after the real proof. Refuse all old dev/proof arguments and do
not register legacy gameplay or a mode-selection UI. This source is not a
product PASS, compilation, native run, test, build or save migration.


Static preparation only: no Cargo target/active central entry/default change, no
Windows folder/API invocation, real file read, test, build, game start, user
save or installation action. E250 still requires actual approved same-bank
full Solo and Host/Guest capabilities/physics, no stale/incomplete peer
release, real m2/economy/Save/Continue/Rejoin, full original asset/UI/audio
and performance proof, and E271 actual archive and verified sole product
entry. This contract does not make the current V16 near-only network a complete
product or enable the distinct selected track candidate by itself.


### Typed original bank and one actual runtime root (source prerequisite)

`VerifiedOwnerTreeBank::verify_selected(root,explicit_fieldbook,explicit)` is
now the shared exact immutable source verifier. The existing development
`requested()` env adapter delegates to it and keeps its strict 0/1 selection;
ordinary selection still refuses HD markers/aliases, explicit HD still checks
all existing 147 original pinned payloads and the same exact manifest and
actual root. `verified_root()` disappears with invalidation just like the
profile tag. No second loader, activation, geometry, save or wire authority.
The unapproved future product may pass its exact `ProductAssetInputs::root()`
only after real approval and independently compare the actual verified
root/tag; this prerequisite itself cannot approve or activate it.

The existing native example's one development entry resolves its historically
selected `FOREST_ASSET_ROOT` or current-dir `runtime-assets` to one actual
canonical directory before any Profile/MovementSettings consumption, and
passes that exact root to the existing AssetServer, bank and session paths.
The shared `swim_profile()` no longer makes a hidden second environment read
or silently opens compile-time repository `assets`; it lazily consumes only
the one bound actual root and refuses a different subsequent binding. Legacy
review/gameplay routes use their same selected runtime root; unrelated
visual-only proof paths do not gain an eager swim-file read. Only `cfg(test)`
unit fixtures retain their historical explicit env-or-repo assets source,
including the two existing direct native fixture economy readers. No source
profile default changed. Existing real production authorization remains
absent; neither Cargo targets, menu role selection nor the normal product
entry/default were changed or executed. No OS personal folder call, build,
test, launch, asset staging or save operation.

### Typed private preferences and invite prerequisites

`ProductStartup::private_root()` mints the opaque `ProductPrivateRoot` from
only the actual approved Known Folder profile and fixed private product root,
along with the actual expected Host profile. No env or candidate descriptor
can mint that token. `preferences()` selects only the two exact local files
as `ProductPreferenceFile` with the immutable `Language`/`Audio` kind; every
use revalidates the actual plain directories, exact filename/type, and the
regular-or-absent target (including canonical nonredirected occupied leaf).
The existing one `ForestBookLanguage` and native audio groups/GlobalVolume
owners now have typed `native_book::install_product` and
`native_audio::install_product` wrappers, reusing their exact marker readers,
unchanged compare-before-publication/pending-file/durable readback writers,
and actual presentation system registrations. The current explicit env
candidate path and no-file default stay unchanged. No product file or state
is selected by these additions unless a future actual approved entry calls
the typed wrappers; language/audio remain local preferences, not world state.

`new_invite_target()` generates at most 16 cryptographically random names of
the exact `invite-<32 lowercase hexadecimal>.forest-join` form in that same
fixed product root. It does not create, discover, enumerate or read any
invitation/token; it is an opaque create-new target only. The actual existing
Host writer accepts a typed target via `write_product_join_ticket`, checks
its exact expected Host profile, revalidates the absent target and uses the
same original create-new (no overwrite) writer, returning only the actual
successfully created file path for the future explicit sharing UI. Guest selection is one
explicit existing regular `.forest-join` file within the actual Known Folder
profile, no symlink/reparse/alternate-stream or parent alias. The typed
`read_product_join_ticket` wrapper revalidates the selected file and bounded
regular opened source (Windows open-reparse-point flag), checks its metadata
before/after the shared existing bounded V1/scope/token parser and checks the
actual Host profile. No logs contain the token or file contents. Authenticated
connection/real role admission remain the existing session owner's task.
The current native typed role request/launch/pending world path is deliberately
unchanged until actual same-world full capability is available. `APPROVED_PRODUCT`
remains `None`; no private data, OS folders, invitations, preference files or
saves have been accessed, created or changed by this source-only handoff. No
build, compile, test or native run was performed.


### Shared native registration and approved role/source preparation

The existing native candidate now calls the same `world_source()` for its
actual seed42, ForestLayoutSettings, existing home-connected road and 10-metre
spawn. Historical explicit swim/proof start overrides are still applied only
by their old adapter. `install_fieldbook_session` is the actual common
Fieldbook registration, called by today's candidate with its unchanged
explicit preference route: same native audio, visuals/configured FX, Story,
Fieldbook, selected Jetpack and original Fleet/industry/robot consumers in the
same order, and the same one actual timed Extended finalizer. The bare E249
development session keeps only its old audio/Story consumers, the older proof
and fleet branches remain separate, and no new App, camera or authority is
constructed.

`ProductStartup::role_profiles()` exposes only the immutable **expected**
approved Solo and Host/Guest role terms, not an actual owner or peer. Approval
requires complete/equal capabilities, distinct exact role profile digests and
distinct owner codec extensions. `NativeProductSources::prepare` is an
unselected prerequisite: immutable approval first, then the actual existing
compact tracked Station V7 Solo codec and original combined-HD V17 compact
Host codec are compared to those expected terms. Guest matches only the Host
role; no Guest owner codec/slot. The actual verified HD tree, Fleet and original
robot-track support banks are constructed once from that approved install root,
including exact frozen robot terms, and compared to both role cohorts. One
actual shared deterministic layout/Homebase plan, spawn frame/heading and the
same immutable bank tokens are retained; the same already shared lazy native
movement asset root is bound only after approval and source checks, **not** an owner, connected peer, save, second authority
or prepared live world. No `ForestEconomy` or bridge is created to guess the
role profile hash. The existing actual detached/peer owner must eventually
present its exact role identity and selected capability readback to
`check_actual_role` before release.

The shared native consumer install supports the typed product language/audio
preferences and moves the actual preverified original Fleet bank into the one
existing original-art installer (no repeat hash verification or duplicate
loader; inexpensive original file stamps rechecked before asset request). The verified original robot token is consumed by the existing
controller/industry registration; current candidate verification remains once
and unchanged. Product wrapper refuses the currently incomplete on-foot
presentation. It does not construct a product controller or select, release
or advertise any new role: the actual complete V17 native role, topology,
dynamic collision/replication and authenticated release plus the actual
role-specific fieldbook/pending/save/teardown wiring still have to exist.
Do not call this wrapper with a candidate-only controller or infer an active
mode by unioning candidate flags. Typed fieldbook role choices and typed
visual/weather settings remain future actual integration work. The currently
compiled approval remains None; no product startup/private file/folder access,
asset verification, socket, compilation, build, launch or test performed for
this source prerequisite.


### Dormant shared typed role controller (source preparation only)

The existing native example now has `run_approved_product()` feeding its same
`run_native` app setup, original world/banks, Fieldbook, renderer, audio,
preferences and single authority/finalizer. `main()` still calls the
historical candidate route `run_native(None)`. Neither Cargo/default targets
nor legacy mode packaging were switched. `APPROVED_PRODUCT` is still `None`;
this entry fails before filesystem/user-folder access without the genuine
reviewed approval. No product binary or direct launch was built or tested.

`forest_session_product_roles.rs` retains the opaque approved `ProductStartup`,
its exact immutable role profile and one-use invitation target. The same
`NativeBookController` has a typed product constructor, fixed private
Solo/Host slot metadata, existing Fresh/Continue role choice, and actual
role-specific `start`/wait/clear/save handlers. Guest reads only an explicitly
selected typed private invitation, receives its existing authenticated
read-only V17 terms, and never reads a Guest checkpoint or owns a wallet.
Host invitation is written through the typed no-clobber product target only
after real release and actual cohort/profile check. Slot path/state and
actual owner profile are revalidated before saving; no old file scan/import.

The approved cohort now additionally requires identical bounded exact
frozen gas-generator terms in both role profiles, and compares actual owner
and Guest immutable terms, original model tags and actual installed domain
switches; it cannot represent missing V17 generator capability as present.
The current native Solo route selects the actual original compact V7 Tracks
Generator, but current V17 constructors explicitly deny a generator. Therefore
this source remains deliberately unavailable as a complete normal product;
actual matching generator/domain source and dynamic two-peer native proof
are still required. Product approval must not be filled from these source
changes. Existing candidate launch profiles remain unchanged.

The dedicated product role request accepts the existing vetted typed
`SocketAddrV4`/`TransportScope` contract, not arbitrary developer flags.
The current Fieldbook Host entry has a port-only form, so the dormant product
controller defaults to LocalOnly; a real explicit in-menu trusted private
LAN endpoint/scope choice is still required for final normal two-PC product
acceptance, not implicitly binding a public or guessed address. Candidate
trusted-LAN selectors remain independent and unchanged.

E271 cutover remains blocked on genuine complete equal role capabilities,
verified tested E250 normal play/Save/Load/Host/Join/Rejoin, immutable exact
asset/package provenance and approved role hashes, and a documented verified
remote last-startable Legacy archive. Existing local archive tags dated
2026-12-27 are not assumed to be that final verified startable ref. No
archive ref, personal save, release/default, external upload or migration
was changed here. No local builds, tests or runtime execution.
