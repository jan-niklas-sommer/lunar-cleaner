# E250 / E247 / E289 — native Homebase start regression, 2026-12-30

## Actual failed build and launches

- Source `1eaea12c`, actual native Cargo build Exit 0 after 945.01 s.
- Executable SHA256 `BC1CA061076AED15ED7F2AF3F6F184706D7BD74EF4273F8A7B2A5B74A78279B4`; staged at `E:/lunar-cleaner-playtests/Frostspuren-5713ae5e`.
- Actual selected Small, Medium, Large and legacy Normal/HD launches, seed 42, all failed at `examples/forest_planet_global_play.rs:1923`, `NormalHomebasePlan::place`: `no fully verified normal Homebase + dry coherent side-wing yard on frozen seed`.
- Same exact executable started a separate Compact Solo fallback, standard original bank (762 files verified), private home save, responding window (PID 14956). This is only evidence that the fallback opens; it does not demonstrate a working Normal/HD launch, Homebase, Frostspuren or native acceptance.

## Candidate correction (not yet verified by Cargo/runtime)

The original search can stop after its 128 broad witnesses even if none passes the additional Normal dry-yard, road and vegetation criteria. It also examines only seven headings facing the existing settlement and rejects any plot whose nearest road cannot serve the ramp. The candidate runs the exact old order and witness cap first and only on failure searches the wider finite set: 64 azimuths, sampled full-circle headings and ring centres 24–148 m from the Home village (inside the existing local source radius). Previously accepted selections retain their exact prior frozen bytes. The vegetation precheck rejects only a frame that already fails the exact base/ramp gate or both opposite-wing pairs. Existing clearance, support, terrain heights, maximum slopes, dry route and toe gates remain authoritative; alternate access still uses actual existing roads and the same measured route tests. The final placement error includes witness failure counts. No terrain reshaping, vegetation removal, invented route, or reduced-yard substitute was introduced.

## Required repeat

1. Once the other teams' compilation and current user playtest finish, build the CPU fixture with the shared cache, e.g. `cargo build --offline --locked --example forest_global_homebase_cpu -j1`.
2. Run `forest_global_homebase_cpu.exe --normal-start=all` in the isolated checkout. The fixture uses seed 42, the real profile table and actual connected road spawn heading, validates both yard ranges/relief, exact world/spawn identity, existing ramp support and deterministic repeated frozen selection bytes. It prints a per-profile result and elapsed time, and exits nonzero for any failure. The extended search is more expensive than the original first pass; measure elapsed time before native launch, not merely a type check. If a valid candidate still cannot be found, retain the failure and diagnose the exact limiting witness rather than weakening a gate.
3. Run original legacy fixture (no argument) and existing normal Homebase unit tests. Verify additional representative seeds before broader acceptance.
4. Rebuild and actually run the native Normal/HD product on all four profiles with the verified HD bank and current assets. Capture real in-game Homebase, wing yard, accessible road, walking/vehicle/support behavior and startup latency. Verify old selection identity/save compatibility and subsequent E250 Save/Koop/graphics/audio/performance gates. Reopen any genuine failure; no ticket closure based on this source candidate or Compact fallback.

Rust syntax parsing and git whitespace checks passed in the isolated feature checkout. Cargo and CPU/native candidate verification deliberately not executed because external builds and the user playtest were active.
