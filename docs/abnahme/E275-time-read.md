# E275 actual work-time measurement (source-only)

The existing work loop checks each real vehicle substep against its current
mode, energy and work/altitude gate. The HUD is a confirmed rate, not the
frozen offer. Previously the loop reset elapsed when heating first became
active, but then added the entire render/owner frame `dt` after the loop.
If the UFO first became eligible mid-frame, previous travel was counted in
the denominator; a short confirmed pulse-rate window was understated.

The existing code now increments elapsed by the exact `h` only for those
actual substeps that passed the active work gate and incremented pulse carry.
Inactive work still clears the displayed rate; the existing counter reset on
new activation and `finish_receipts` logic (completed intervals = elapsed
minus carry) remain. Pulse timing, emitted area budget, paid receipts,
battery, movement, UI rate definition and all frozen profile/balance values
are unchanged. No independent clock or nominal-rate substitution.

## E275 source obligation matrix, rest proof E250

| Source obligation | Current actual source | Real proof still required |
|---|---|---|
| Five stable sequential earned tiers | Existing Garage predecessor check and actual canonical paid external ledger, frozen prices in `assets/balancing.toml` | Full native purchases incl. locked predecessor, insufficient funds and restore |
| Two distinct transport vehicles | Authoritative E282/E283 G-Klasse ground (18 m/s), Cessna flight (45 m/s), both 0 m2/s; actual movement/energy only | Ground/flight/landing/transport use and no heat payout |
| Three distinct escalating work tiers | Nominal Unimog 180, Hovercraft 360, UFO 1000 m2/s; existing front/aux/vertical original effects and actual single shared pulse budget | Native actual rate/obstacle/remaining snow, automatic/manual/off and late UFO improvement |
| Real energy/price/availability | Frozen drive/heat, capacity, charge rate/tariff and selected current physical field service, actual paid external ledger; optional verified storage power uses actual kWh | Solo/duo purchase/charge/energy and return route, no free or duplicate receipt |
| Honest confirmed work and progression read | Actual accepted newly cleared area only; existing nominal-vs-confirmed HUD and bounded real earnings ETA; actual active substep denominator fixed | UFO activation halfway in frame/blank substeps, repeated toggle, miss, partial/final area and real measured rates |
| Reproducible strategy comparison | Existing E275 Waldflotte profile simulator and E269 career tool, no new price assumptions | Compare real long normal Solo/Duo journeys incl. purchase sequence and real rates/earnings against model; E269/E250, not an earlier obsolete build |

No local tests, compile, game, network or GPU execution in this patch. Mandatory
real testing remains with the grouped colleague E250/E267/E269 acceptance. No
empirical rate claim or new acceptance PASS here.
