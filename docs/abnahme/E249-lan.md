# E249 — development-only explicitly scoped Forest transport

**Source implementation only.** No Build, listener, socket test, native game, two-computer test or private ticket file was executed/created during development. Existing loopback and CPU evidence remains evidence for its old revision only.

## Scope and authorization

- Default `LocalOnly`: bind and join exactly `127.0.0.1` (port 0 allowed only for host binding; issued ticket uses actual nonzero listener port). Existing host construction APIs retain their original default.
- Explicit `TrustedLan`: only RFC1918 IPv4 literals on a specified interface (10/8, 172.16/12, 192.168/16). No wildcard, unspecified, public, IPv6, CGNAT, link-local, multicast, hostname or implicit interface discovery. Listener actual address and connected peer/local addresses are checked before WebSocket handshake.
- Existing random 128-bit bearer token and exact world epoch/profile authentication remain unchanged. The host publishes Connected only after valid auth; the guest still waits for confirmed binding and snapshot. Guest reconnect cannot silently switch scope. The service uses **unencrypted WebSockets** on a trusted LAN: no confidentiality against LAN observers, Internet security, tunnel, port forwarding or legacy transport integration. Do not expose it to untrusted networks. Existing one-peer/authority/receipt limits are unchanged.

- Tungstenite 0.30 traces complete binary frames. Both dedicated socket workers therefore install Bevy's reexported thread-local `tracing::subscriber::NoSubscriber` before handshaking and retain it until exit. Bevy 0.20.1 uses `tracing_log::LogTracer`, which checks the current thread dispatcher; frame traces are never emitted through that logger even with `RUST_LOG=trace`. Explicit `NetEvent` diagnostics remain available, and no global/game log level is changed. No external alternate logger is configured by this project. Deferred runtime check must capture trace-enabled host/guest logs and verify the private token is absent.

## Explicit native development invocation (later, not run)

Host selects `FOREST_SESSION_ROLE=host`, `FOREST_SESSION_NETWORK_SCOPE=trusted-lan`, and a specific private `FOREST_SESSION_ADDR=<host-private-ip>:<port>`; or leave scope unset for LocalOnly. An optional `FOREST_SESSION_TICKET_OUT=<absolute fresh file inside user's private home directory>` writes one private capability with `create_new`, never overwrites an existing file. Parent directory must exist. Unix mode is 0600; Windows inherits the parent ACL, so choose an unsynced accessible-to-owner-only directory. This is explicit user-controlled file delivery, not log output, menu rendering or network forwarding.

Guest selects `FOREST_SESSION_ROLE=guest`, same explicitly chosen network scope, and `FOREST_SESSION_TICKET_IN=<absolute private ticket file inside own home>` OR the existing four private JOIN fields (address, epoch, profile, token). An input file cannot select a more permissive scope implicitly. Transfer only through a private channel or manually; never paste tokens into public chat, console logs, images, Git or cloud-synced folders. Do not expose a firewall port to the public Internet. Explicit `FOREST_SESSION_RESUME` host checkpoint continues validating frozen world and last source sequence; no automatic save or legacy migration.

## Deferred proof

Source endpoint regression covers allowed/denied address ranges, ephemeral versus join port, default LocalOnly, explicit private ticket, Debug redaction and peer rejection; not executed. Required consolidated verification: typecheck affected examples; existing local CPU/wire tests; invalid scope/port/file/auth cases; two actual Windows native processes on trusted private LAN with explicit fresh private token, snapshot, current poses, simultaneous heat, no double payout, disconnect/rejoin and protected saves. Private ticket file non-overwrite and ACL behavior should be checked on the actual user OS. Native host scene remains development-bounded; full remote observer streaming, native save writing, UI and other E249 end-to-end gates remain open.

Statische QA: beide Socket-Worker verwenden einen lokalen NoSubscriber-Guard vor Handshake; Tungstenite-TRACE soll keine Capability-Frames ausgeben. Andere Logs und explizite NetEvents unveraendert. Trace-Negativtest und zwei reale private Rechner bleiben offen.
