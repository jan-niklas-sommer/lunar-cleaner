# E353 - Native GPU-Schnee-Benchmark, 2027-01-01

**Diagnose, keine E250-/E353-Abnahme.** Alle Messungen stammen aus demselben nativen Opt2-Programm. Commit `bc1fc0e49815936f1b18ccffcaf753f0a7e80c43`, EXE SHA-256 `cabf893151b3ac0355fbf0fb2307dcdbaa8122dfb4ae3694b6949cabf06485d1`, gemeinsames QA-Asset-Stage SHA-256 `846bd69e4717ccfcc7de7b329146aa22b202365d6c0f7fad5ea65f9c0e3b90b1`. Medium V2 HD Solo, frischer privater 500k-Spielstand, Chunk 18298, Lava Gun, 1280x800. `old`: CPU-Renderer; `pilot`: vorhandener GPU-Höhenfeldpilot mit weiterlaufender CPU-Refinement-Lane; `lease`: zusätzlich opt-in CPU-Arbeitsunterdrückung (eigener Nachweis, **fehlgeschlagen**).

## Tatsächlicher A/B-Vergleich (beide Reihenfolgen)

| Lauf | Reihenfolge | Native positive Quittungen / m² | QPC-Fenster s | App-Intervalle | App Hz | p50 / p95 / p99 / max ms | Prozess-CPU % Gesamtmaschine | GPU-Gerät % |
|---|---|---:|---:|---:|---:|---|---:|---:|
| old-1 | zuerst | 2 / 2.486446 | 10.0161 | 671 | 66.99 | 11.013 / 23.565 / 24.570 / 32.138 | 10.728 | 31.921 |
| pilot-2 | danach | 2 / 2.486729 | 10.0196 | 882 | 88.03 | 11.213 / 12.177 / 13.852 / 31.294 | 12.973 | 37.763 |
| pilot-1 | zuerst im Gegenlauf | 2 / 2.487502 | 10.0136 | 879 | 87.88 | 11.251 / 12.343 / 13.839 / 32.736 | 13.380 | 38.132 |
| old-2 | danach | 2 / 2.486268 | 10.0148 | 801 | 79.98 | 12.403 / 13.455 / 15.303 / 32.587 | 12.150 | 35.135 |

Alle vier `HEIGHTFIELD_ROUTE_BENCH RESULT pass=true`, Quelle 0→2, `SNOW_HEIGHTFIELD_BENCH_WINDOW` warmup_ready=true, null Survey-Abfragen im gemessenen Fenster, null Blank-Frames, finaler nativer Screenshot vorhanden. Prozess-/Geräteauslastung wurde innerhalb der echten QPC-Grenzen aus 38/38, 39/38, 38/38 bzw. 39/37 CPU/GPU-Telemetriesamples gemittelt. **Keine GPU- oder Display-Frametime-Messung, keine PresentMon-Bildrate.** App Hz = inverse mittlere gemessene App-Taktlücke, nicht zwingend tatsächlich dargestellte FPS. Keine rechnerische Subtraktion von Instrumentierungskosten.

Deskriptives Mittel der zwei separaten App-Hz-Messungen: 73.49→87.96 (+19.7%). Erstes Paar +31.4%, Gegenlauf +9.9%; die Baseline variiert um 19.4% zwischen den Wiederholungen, der Pilot um 0.17%. **Kein kontrollierter kausaler Effekt in dieser Höhe.** Die native Route, Werkzeug und Start-/Endquellen sind gleich, exakte Ziel-/Kamerakoordinaten und Quittungsflächen aber nicht bitidentisch (`matched_input_route_not_equal_output=true`). Nicht poolen, nicht als exakte Replay-Parität interpretieren.

## Warum das noch kein beschleunigtes Abschmelzen beweist

Aus `heat-timing.tsv`: aktive Phase vom ersten realen positiven Receipt bis zum ersten anschließenden vollständig sichtbaren und lokal erholten Frame nach dem letzten Receipt (`pending=false`, `foot_dirty=false`, Kamera/Layer/Visible true); danach Plateau. Angegeben werden echte App-Intervalle, nicht geschätzte Renderzeiten. Das Plateau ist weitgehend bereits fertig aufgetautes Ziel, **keine fortlaufend neue Schmelzarbeit**.

| Lauf | Aktiv: Intervalle / s | Aktiv mean / p95 / max ms | Plateau s | Plateau p95 ms |
|---|---:|---|---:|---:|
| old-1 | 28 / 0.454 | 16.210 / 24.757 / 32.138 | 9.537 | 23.505 |
| pilot-2 | 37 / 0.448 | 12.110 / 24.611 / 31.294 | 9.545 | 12.168 |
| pilot-1 | 37 / 0.471 | 12.718 / 25.830 / 32.736 | 9.515 | 12.252 |
| old-2 | 37 / 0.441 | 11.917 / 23.673 / 32.587 | 9.548 | 13.441 |

Rund 95% des 10s-Fensters war Plateau. Der Gesamtgewinn kommt überwiegend daraus; Erholungsdauer und schlimmste Frames der echten Schmelzphase zeigen keine nachgewiesene Verbesserung. Nächster repräsentativer Versuch: gleicher Build in beiden Reihenfolgen, echte räumlich variierende anhaltende neue Schmelzarbeit, getrennt von Leerlauf; Rückkehr zur sichtbaren finalen Quelle mitprotokollieren. Der optionale Survey-freie Sweep aus Feature-Commit `210bb4af` benötigt dafür mindestens vier tatsächliche Receipt-Zeitbins, drei Zielanker, drei Sekunden positive Receipt-Spanne und acht angebotene Slots; noch kein nativer Sweep-Nachweis hier.

## Lease-3: echte Erteilung, echter Widerruf, keine Freigabe

Native stderr (UTC, 18:27:09–18:27:18): Standby gestaged, beide Slots scharf (`armed source=0 slots=(1,2)`), echte CPU-Unterdrückung für Quelle 1/Frontier 2 (18:27:17.434464) und Quelle 2/Frontier 3 (17.471746), Basis built_tick 102. GPU-Patch Ziel 2 eingeplant (17.536374), tatsächlicher GPU ACK (17.547796), **atomarer Slotwechsel auf Quelle 2, Token 3** (17.556020). Bereits 17.562899 folgt `SNOW_GPU_CPU_LEASE REVOKE ... frontier=3 owed=true`. CPU-Recovery Quelle 2/Frontier 3 um 17.915957, tatsächlicher CPU-Handover 17.932265, anschließend Lease retired; erneute kalte Erteilung erst später. Das ist ein beobachteter Widerruf/CPU-Recovery, nicht nur ein fehlender Testmarker oder eine falsche Messung. Der strikte native Nachweis sah `after=None` bei `active_slot_acks=3` und meldete `missing_actual_cpu_witness`; Gameplay-Probe fail reason: live pilot replaced exact immutable top mesh/mask/material identity or attributes. Kein gültiges QPC-Fenster (`missing_actual_bounded_qpc_window`), somit keinerlei Lease-Performancezahl. Die zwei echten kanonischen Receipts (2.487478 m², null Blank) sind kein Beleg für dauerhafte CPU-Ersparnis; der präzise Revoke-Auslöser und stabiler, fail-closed GPU-Besitz müssen separat validiert werden. E250/E353 offen.

## Integrität der privaten Rohbelege

Relative Laufordner-IDs (Rohdaten verbleiben lokal, nicht im Repository): `road-walk-snow-bench-bc1fc0e4-` +

- `old-1-20270101-192358821716`
- `pilot-2-20270101-192509352785`
- `lease-3-20270101-192620071971`
- `pilot-1-20270101-192833467244`
- `old-2-20270101-192944224474`

SHA-256 je tatsächlicher Datei, für Wiederholung der QPC- und App-Auswertung:

| Lauf | native.log | heat-timing.tsv |
|---|---|---|
| old-1 | `3aefb94402fcc5c1c71adad457a92ec144016ce032d65b3751415347061202c9` | `2e14ab9dce9b5cb26f33ff263ea8450d09ab4821bf4ce5889834eb05985675b1` |
| pilot-2 | `a69ee703111c0bc6e33fbd63ff79c615b36b30e166d6de8adf3b1c41b970a3bd` | `216c81f75e6f7051918b5ad09f3164b6f3fd9f97c3776f0e0cfd60daecfcf1fa` |
| lease-3 | `fc8a5ea9be769c472fc43fb1aae051e0bccaadd96520b66101e02caf4182c05a` | `0feff1e52b2dd67e5b6bdcefa1477c47a9f20aedc4b827e9273f49085c780a45` |
| pilot-1 | `b7060b055c85196c7bfe3b6f5c7c21e8668d7d257bfd54149701cea25d4a398e` | `b7fe44353c59286cd6ba8fb964f3eda9bd3e24ea1c717df16323bf41c4817043` |
| old-2 | `d97f36dfccf5e938845248ecc535f83301a0050b9d83efd23df12aa161365100` | `4229a94e6b49415c1755ac366e2ab7e29ad18ff6d79bd6861447275be9fe7e2c` |

| Lauf | cpu-telemetry.csv | gpu-telemetry.csv |
|---|---|---|
| old-1 | `1347f955eb1052554dcbefa0cecd73b0111a4ad8cb6011e3e673e9bb0ac7a0d4` | `5403ebec3b48159e1ccd62e282746bd0f03186ad993ad16bd19992421814ccbc` |
| pilot-2 | `1f61e01914b40a54200cfd4eccaf13f62d00772ccfb45160fb41caa83dd1b51d` | `794d275bf8453a67cda6648a927a025d8e9c28720abdb11c1bdccca3bebb8c6d` |
| lease-3 | `d51e066b3f1bdbb7d85b2adf855953c7031232b435773167dc07d9080955e8c7` | `ebafdb5494a2eddf909ebfff50e58faa68c20e3b58b5ff66b2f09e8212f6fff1` |
| pilot-1 | `b479156b339f0f672260ac30e38ea2fc1f5de7ccc01bb3d2d368b70f101e258a` | `d4d321c4d0852584b1281e00e5146917ffeff15948386cea3d963f28dda3ba3e` |
| old-2 | `6ef301935309e50ef76b49abce45dd00ebe4ab12f8f7a63d26fe710ae2770ed7` | `8b323a536dc9682ede5b30a4e9da443a8b2edfa839fda8cf2c2796e0df58195d` |

Lease-Widerruf aus `native-err.log` SHA-256 `cd78324459f1d29ff08bdc23879bb7386508069ee1dc190c6722f1d9ce3cbdd6`. Auswertung des vorhandenen echten Materials (QPC-Fenster/TSV, Prozess-/GPU-Auslastung) mit `summarize-gpu-snow-benchmarks.py`; getrennte aktive/Plateau-Auswertung ebenfalls direkt aus den TSV-Zeilen. Kein zusätzlicher nativer Lauf, Build, GPU- oder externer Installationsschritt durch den Dokumentationsagenten.
