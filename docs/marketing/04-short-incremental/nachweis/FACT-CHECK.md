# Internal fact check · A paid progression run

**What the footage supports.** One local ForestSurfaceV1 Solo career starts with breath, earns credit by exposing fresh ground and buys seven successive tools. At the final purchase, the player owns and has equipped the flamethrower. The purchase leaves the recorded area unchanged at 842.07837317 m². At this boundary 3.37837317 units of in-game currency remain.

The [full receipt chain](kette.md), [machine-readable balances](salden.csv) and [input digests](pruefsummen.csv) cover the same twelve takes. These takes use the approved `bots` asset bank on revision `cb18269055c43aba87b0616dcf756e516700c02a`. The two capture adapters are `bots` for the first two takes and `hofbau` for the remainder. Both are instrumented compatibility builds using the same game revision. These figures describe this particular recorded playthrough.

The English display names are taken from `tools/studio/locale/catalog.toml`. The data tables retain the internal identifiers `feuerstock` for Flint and steel and `doppel_unkrautbrenner` for Dual weed torch.

## What to check in the edit

| Take | Upgrade acquired | Price | Balance before | Balance after | Verified at world second | Picture evidence |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| eisern02 | Flint and steel | 0.30 | 0.31923355 | 0.01923355 | 39.875000 | Frames 360 and 384 bracket confirmation 372 |
| eisern03 | Lighter | 2.40 | 4.29417515 | 1.89417515 | 121.875000 | Frames 680 and 720 bracket confirmation 691 |
| eisern08 | Windproof lighter | 9.00 | 10.21898775 | 1.21898775 | 215.966667 | Frame 229 |
| eisern10 | Bunsen burner | 27.00 | 30.06376916 | 3.06376916 | 366.266667 | Frame 312 |
| eisern12 | Weed torch | 75.00 | 78.00424941 | 3.00424941 | 538.766666 | Frame 317 |
| eisern14b | Dual weed torch | 225.00 | 228.12889140 | 3.12889140 | 866.766666 | Frame 322 |
| eisern16 | Flamethrower | 500.00 | 503.37837317 | 3.37837317 | 1,429.366666 | Frame 327 |

The English names describe the tools for reviewers. The original interface is German. The times refer to confirmed ownership and selection. Ordering occurs earlier. The first two purchases have exact event records and a sparse image sequence. Only the last five confirmations have an original 1080 × 1920 image at the stated frame. Check legibility in the edited video separately.

## The arithmetic

- The opening 0.01 credit pays for breath. Each newly exposed square metre pays one unit. The starting equipment and seven purchases cost 838.71 in total.
- The verifier checks 7,828 sequential positive receipts across 3,057 distinct recording ticks. Some ticks include several payouts. Receipt 5,608 differs by one unit in its tenth decimal place when the individual area and individual credit are printed. Its credit exactly equals the difference between the two cumulative totals.
- The printed credits sum to 842.0783731669. The authoritative cumulative area is 842.0783731671 m². Using that cumulative area, the opening 0.01 credit and 838.71 of expenditure gives 3.3783731671. The game reports balances to eight decimal places.
- Every continuation names its immediate predecessor and uses its exact saved-file digest. All twelve archived Solo copies and 1,675 original images pass the digest and frame checks. The recorded sequence uses the successfully saved repeat `eisern14b`.

## Timing and limits

The last ownership check is at world second 1,429.366666. The final hold is at 1,429.533333 seconds, about 23 minutes and 50 seconds of game time. Between the first playable marker and the hold in each take, there are 8,462 fixed steps adding up to 1,409.158333 seconds. A further 314 world ticks, or 20.375 seconds, carry across the eleven handoffs as the prior game state advances before saving. Fixed simulation rates vary between 5, 8 and 30 ticks per second.

The twelve processes took a combined 1,844.086 seconds of wall time, about 30 minutes and 44 seconds. This includes startup, loading, capture, saving and shutdown within each process. Pauses between processes are excluded. The frozen records do not isolate loading time. Subtracting game time from wall time would mix rendering cost, fixed stepping and other overhead.

The short condenses the playthrough. Keep estimated tool ratings separate from earned area. The sequence through `eisern16` proves the purchase of the flamethrower. The two branches below verify its subsequent use. Vehicle purchases, robot work, power supply and co-op require their own recorded evidence.

## Two independent continuations

Both branches restore the same verified checkpoint from `eisern16`. Receipt 7,829 occurs independently on each branch. The first 12 takes are shared. Counting them once gives **20 distinct takes, 20 saved states and 2,012 checked images**. Each branch retains the equipped flamethrower and cumulative spending of 838.71. Never add the balances, ground totals or branch durations to present a single career.

| Branch | New positive receipts | Newly thawed area | Final cumulative area | Final balance | Added world time | Added process time |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Wallet through eisern17](anschluss/1503/kette.md) | 3,001 | 1,500.4992292670 m² | 2,342.5776024341 m² | 1,503.8776024341 | 1,059.333333 s | 1,151.984 s |
| [Village through angerdorf03b](anschluss/dorf/kette.md) | 1,088 | 541.6860065600 m² | 1,383.7643797271 m² | 545.0643797271 | 586.333333 s | 681.907 s |

**Wallet branch.** The player crosses 1,503 on receipt 10,828. Receipt 10,829 arrives in the same application frame, 5,335. The final hold is at frame 5,336 and world second 2,488.866666. The [financial events](anschluss/1503/buchungen.csv) and [threshold record](anschluss/1503/schwellen.csv) support this timing. There is no original image of the crossing. These amounts demonstrate purchasing power. A later purchase requires its own payment record.

**Village branch.** The seven new takes use the same fixed camera and hide the HUD. They provide 284 sampled images at 960 × 540. The [camera and input records](anschluss/dorf/dorf.csv) link each take to its actual predecessor. The [village receipts](anschluss/dorf/buchungen.csv) measure credited work over the full run. They cannot establish a percentage of the village or of the screen that turned green. The 3,000 additional world ticks include 563.800000 seconds within the seven measured segments and 22.533333 seconds of carryover. The final hold is at world second 2,015.866666.

To reproduce, run `python -B pruefen.py <02-capture>` from this folder against the frozen media package. The default checks the shared purchase history and both continuations. Use `--dorf` or `--ziele eisern17` to isolate a branch. Run `python -B tests.py <02-capture>` to check the rejection cases. The [German verification guide](README.md) explains the source files and how to verify future wallet targets.
