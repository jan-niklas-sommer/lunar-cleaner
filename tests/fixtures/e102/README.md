# E102 historical acceptance fixtures

These are byte-identical **isolated test saves**, not a user's live save slot. They were generated on 2026-12-26 by the existing game builds during E31/E90 migration and integration tests. They contain no connection information, invitation or private user files. Keep them immutable: V4 migration must accept the historical Postcard bytes rather than constructing a supposedly historical file with the latest structs.

| File | Provenance (test artifact name) | Header version / payload bytes |
|---|---|---|
| `legacy-v1.eis` | E31 isolated smoke `runde-ein.eis` | 1 / 46139 |
| `legacy-v2-radius1000.eis` | E90 `old-advanced.eis`, historical 1000m world | 2 / 46201 |
| `legacy-v2-radius2000.eis` | E90 `new-advanced.eis`, new 2000m world | 2 / 40271 |
| `legacy-v3.eis` | Quality-foundation conversion `v1-to-v3.eis` | 3 / 47219 |

The preparatory envelope test validates the complete header, payload checksum and size but does **not** deserialize game state. Once V4 is integrated, load each via the real save path, compare authoritative geometry/balance/bitmask/progress with the old release, re-save/reload without converting to volume, and prove no bonus is granted again. See `docs/planet-abnahme.md`.
