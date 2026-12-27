# E228/E230/E231 independent combined CPU acceptance, 27 Dec 2026

Exact test source 48f768fc0f0675cd9dc7c7084c953e99413aafee, build
cargo test --locked --offline --bin eisplanet with four test threads;
567 passed, 0 failed, 12 ignored (579 total), suite 11.30 seconds.
Existing warnings only; no GPU or performance benchmark.

* E228 host-save: 3/3 focused. Real localhost with pending terrain delta,
  captured tick 3 exactly 7509 bytes; both peers continued to tick 5
  without replacement snapshot. Actual stale/cancelled/changed E234
  target and exit intent guard passed. No final two-PC or large R2000
  timing claim. See E228-host-save.md.
* E230: 9/9 focused. Actual eight robots, twelve idle ticks zero support
  refits and no Robots change ticks; same-patch unrelated E97 heat zero
  refits, real rim only Robot0, full support settle 0.070000000 m;
  Host/Gast actual E97+Robots replica pose equal. Natural deep support
  drop 1.163890043 m, first step 0.066666666 m, no cache during settling.
  See E230-parked-robots.md.
* E231: 14/14 focused. Genuine gas and power callers rotate over
  multiple ticks in both legacy and Volume, both independent sources
  retain service, shared finite resource never overdrawn. See
  E231-supply-fair-callers.md. No equal per-tick or arbitrary starvation
  proof.
* Current actual E191 menu/HUD and package contract remain in tree; source
  changes only the assigned independent files. All three tickets remain
  open for required native/large scale/physical acceptance or other
  independently specified subfeatures. Performance deferred per owner.
