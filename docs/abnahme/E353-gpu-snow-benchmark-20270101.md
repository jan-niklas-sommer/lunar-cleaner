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

## Nachtrag: erfolgreiche kleine Lease, gescheiterte starke Sweep-Pruefung

**Kleiner Fixziel-Lauf nach dem oben gescheiterten Lease:** `9a7ca9e16b8714b1aa491d4ae83d746ac048a288`, EXE SHA-256 `7e7ec77521117d17bc7d4d8446bbfa9f82e08ef1ae0e68b8ca19a1175a054732`, gleicher Asset-Stage. `road-walk-snow-bench-9a7ca9e1-lease-1-20270101-193759287138` bestand sowohl `HEIGHTFIELD_LEASE_PROOF` als auch die Route. Chunk 18298, Quelle 0 -> 2, Frontier 0 -> 3, 2 echte Receipts / 2.488974446250106 m2, 0 Blank-Frames, beide GPU-Slot-ACKs (Bitmaske 3). CPU-Scheduling 842-mal unterdrueckt, 0 CPU-Builds gestartet, 0 publiziert, 0 verworfen; Fallback-Schuld blieb bestehen (`outstanding_debt=true`), Baseline-Build-Tick 114. Dies sind unterdrueckte Scheduling-Versuche, **nicht 842 vermiedene unterschiedliche Mesh-Builds**. QPC-Fenster 10.021579 s, keine Survey-Abfragen. `fallback_lane_loss_recovery=not_exercised`. Der kleine Lauf belegt die konkrete Lease-Funktion, nicht robuste Dauerlast oder ein Display-FPS-Plus.

**Staerkerer Sweep:** `6dca5bd7a2d91df5efad9b0c238dc9786daa6446`, EXE SHA-256 `ef210c1e12a8b00dcb83bce3d1570b9a53d0e1ed0923a733c395826c76cf950f`, Stage `846bd69e4717ccfcc7de7b329146aa22b202365d6c0f7fad5ea65f9c0e3b90b1`. Gleiche 12 vorbereitete Ziel-IDs `[0,5,10,15,20,25,30,35,42,47,52,57]`, 800 ms je Ziel, Chunk 18298. Alle drei `SWEEP_RESULT` bestehen die Mindestanforderungen echter Schmelz-Receipts (mehrere Zeitbins/Ziele), **alle drei vollstaendigen Native-Route-Gates scheitern**:

| Modus | echte Receipts | echte Schmelzflaeche m2 | gehalten s | angebotene Ziele | erste/letzte positive ms | Vollpruefung |
|---|---:|---:|---:|---:|---:|---|
| old | 15 | 18.428318 | 10.028847 | 12/12 | 57 / 4325 | FAIL: 65 s bounded Drain deadline |
| pilot | 15 | 18.383739 | 6.908638 | 9/12 | 56 / 4297 | FAIL: immutable top mesh/mask/material identity ersetzt; kein gueltiges QPC-Fenster |
| lease | 33 | 39.733298 | 10.025081 | 12/12 | 59 / 5140 | FAIL: Lease-Wall-capacity-Revoke und 65 s bounded Drain deadline |

Old und Lease: volle QPC-Fenster ca. 65.000 s (einschliesslich Drain), je 0 Survey-Abfragen. Beide bleiben bis zum Deadline-Gate unvollstaendig; Pilot bricht frueher ab. Alle 0 Blank-Frames; kein Fortschritts-, Bild- oder Performance-Pass daraus ableitbar. Lease erzeugte ueber die doppelte echte Schmelzflaeche; keine output-aequivalente Arbeitsmenge. Lease-Log: physische Wall-Kapazitaet 10240, `revoked patch=lease wall capacity` (18:51:54.446546Z), dann `SNOW_GPU_CPU_LEASE REVOKE ... frontier=34 owed=true` (18:51:54.450057Z). Trotz beiden ACKs scheitert der Lease-Beleg mit `missing_actual_cpu_witness` (`after=None`). Der nicht abgeschlossene CPU-Fallback ist **kein** erfolgreicher Lane-Loss-Recovery-Beleg. Pilot wechselte tatsaechlich von Source 0/Baseline-Mesh zu neuem Source 15/Mesh/Mask/Material (Frontier 16); keine vermeintliche Konstanz behaupten.

Diagnostik, **kein A/B-Sieg:** Nur positive rohe App-Intervalle in Burst mit `elapsed_ns <= 10e9`, Nearest-rank-Quantile (keine GPU-Present-Metrik): old 900 Intervalle, 90.05 App-Hz, p50/95/99/max 10.696/12.770/24.398/32.104 ms; lease 819, 81.99 App-Hz, 11.417/13.498/31.719/33.483 ms. Pilot ist nicht gleich lang, daher kein 10-s-Vergleich. Diese Teildaten schliessen den gescheiterten Drain aus und messen ungleiche reale Arbeit; weder ursachengleicher Leistungsvergleich noch erfolgreiche Abnahme. Insbesondere belegt das Ergebnis, dass die kleine Fixziel-Lease allein keine Loesung fuer laengere kontinuierliche Schmelzlast ist.

Rohe relative Belegordner und SHA-256 (native.log / native-err.log / heat-timing.tsv):

| Ordner-ID | native.log | native-err.log | heat-timing.tsv |
|---|---|---|---|
| `road-walk-snow-bench-9a7ca9e1-lease-1-20270101-193759287138` | `0fa588e4f4a5f56ac8539becc7a9fa4022c7f44e874c413d8ca77f18ac30d704` | `3038c8457b04414fe45d8c91f1db5a118bbea10fe2593ee529349ef4e9778a17` | `293b556df2fdb7aa3c594a239cfa0d801a5bfa8e2d180fc04110c7f968c382c1` |
| `road-walk-snow-bench-6dca5bd7-old-1-20270101-194736894389` | `dc1990cb2d09e73c54dc6ce006a30c87b313a8245edc2d19f8b7f40b8181e082` | `dd16ecb2eb70b2de791ce497f105b45e2415b25511554731ae317d9ccdcede52` | `269b30ab12c5e422560cbe67c8835cb8fb3cb4e4154d5b4ab943cd668fa1fd43` |
| `road-walk-snow-bench-6dca5bd7-pilot-2-20270101-194945010599` | `53e6c3491dc3b78708e2f320e93903cf9a262908d24e92a814ff279ac6fe0baa` | `aea3ffb020fa1ed7375a74809c49ae30dd4053578d651959d397af3c9a9c616f` | `1b11e9eae56c061e882545e343c0edbd22c04099cdfbc0a1eebe728e1a31a500` |
| `road-walk-snow-bench-6dca5bd7-lease-3-20270101-195052039839` | `93acc994543e06eb87ec8722577d25acb5a14448e478239a8c853df128e67f94` | `90d8f3e1cf60af4af7e70ff2bdaf6ca1b51a768b16936e8d18c1db781819b899` | `82a0820695d25981c705d5c6d9ec3347ae8614eca3ccbcc65b23629e7ea8b304` |

E353 bleibt offen; kein Shipping-Opt-in, keine Freigabe und kein vermeintlicher Ersatz fuer identisch angelegte, echte, erfolgreich abgeschlossene Dauerlast- und Fallback-Pruefungen.

### Abschliessender gueltiger enger Dreiwege-Vergleich (gleiche Sweep-Binary, Fixziel)

Gleicher gepinnter Commit/EXE/Stage `6dca5bd7` wie oben, diesmal auf dem kleinen Fixziel. Alle drei Native-Route-Terminals `pass=true`; Quelle 0 -> 2, je zwei echte Receipts, keine Survey-Abfragen im gemessenen QPC-Fenster, 0 Blank-Frames. Drei neue private Slots, gleiche Route und annahernd gleiche Flaeche, aber nicht bitidentische Ausgabe. Wieder nur produktive App-Intervalle, keine Display-FPS oder GPU-Frametimes.

| Modus | QPC s | App-Intervalle | App-Hz | p50/p95/p99/max ms | CPU Prozess gesamt % | GPU Device % | reale m2 |
|---|---:|---:|---:|---|---:|---:|---:|
| old | 10.012552 | 843 | 84.19 | 11.764/12.542/13.336/39.438 | 11.955 | 38.184 | 2.489231304 |
| pilot | 10.017512 | 882 | 88.05 | 11.262/12.070/12.786/31.871 | 13.068 | 37.684 | 2.488981828 |
| lease | 10.021850 | 502 | 50.09 | 23.498/24.616/35.994/37.475 | 9.155 | 32.289 | 2.486693036 |

Die 33-ms-App-Luecken: old 1, pilot 0, lease 8; alle 0 >50 ms. CPU-Telemetrie 39/39/38, GPU-Telemetrie je 38 Samples. Lease erneut konkret `pass=true`, Frontier 0 -> 3, 532 CPU-Scheduling-Unterdrueckungen, 0 gestartet/publiziert/verworfen; ACK-Bitmaske 3, Baseline-Build-Tick 128, `outstanding_debt=true`, `fallback_lane_loss_recovery=not_exercised`. Die funktional erfolgreiche Lease war hier trotzdem langsamer als old und pilot (CPU-Auslastung geringer, zugleich weniger App-Intervalle); diese Messung widerlegt einen pauschalen Performance-Gewinn. Kleines Fixziel, geringe reale Schmelzlast und lange Stabilphase begrenzen die Aussage. Die reale Sweeperfahrung scheiterte unabhaengig davon. Ein abschliessender Vergleich ohne echten Lane-Loss, mehr als einen Lauf pro Modus und Display-Present-Metrik darf nicht als allgemeine Renderer-Freigabe dienen.

| Relative Ordner-ID | native.log SHA-256 | native-err.log SHA-256 | heat-timing.tsv SHA-256 |
|---|---|---|---|
| `road-walk-snow-bench-6dca5bd7-old-1-20270101-195352560524` | `60f0a0621541daadf4f025da035ce016536292f919291c404420f17389d78841` | `b2a4db83f07198e4a8865a25e1c96cd94041e068c8a4404fad90fa829af78ff6` | `4fd977bd5928ea8392a196dd0fa9f39d6fee46ba6238117bc9ee14021e7a89cc` |
| `road-walk-snow-bench-6dca5bd7-pilot-2-20270101-195503195374` | `2042ddfea8039c7ea012d3a88394efc3c14dc7c999a3a776e81257a688958263` | `5feb36355e96fafa4489523fad7999e23134c953ed9bc2960ec9bb28e049b7ca` | `55ddf84372268ed989e3917e15dcc0124194ab9d538557a017be35cc5a926a53` |
| `road-walk-snow-bench-6dca5bd7-lease-3-20270101-195613674526` | `a1a448961502ef9a5966d2d6d2a901eb24cf57b9448708a6c37cc084c8195ddc` | `f5e01149fec5d10409324627b6a1bcd64f47bba5f13e677d4c96fd7b8236f35e` | `52129d1d5fbd1047bb8e520e1413738a61bc7398ddb0675ca8c464a5dd05d5df` |

| Modus | cpu-telemetry.csv SHA-256 | gpu-telemetry.csv SHA-256 |
|---|---|---|
| old | `f02230a98faebbacaa1fefe14ae3d98524b08c068dffca1753a527b39542fbd9` | `cb77d92bf37724dd0da93410ecf051acb491857f6697d47090124a24c045f03e` |
| pilot | `b03b7aac67c339c8d18f08ef8757ce171095be759c6dfd52ec7db0dc43908cb7` | `21dec27db5d634649539069e6864db92a5ba67985eae83dd11c46a737b046a76` |
| lease | `a99bf58e601021272e11245445d46f0b46264a4ae17bfcb901cef168074160bf` | `759473d904bcfe35471c37a69624ed460c49a4c036c34de6b878def456acbf7d` |

**Naechstes Pflicht-Gate (nicht ausgefuehrt):** Deterministische, identische *zugelassene* Arbeit ueber die produktive Autoritaet: gleicher Save/Frost-Cut, feste vorselektierte Schmelz-Intents, IDs durch die Kette intended -> admitted -> credited -> visible published verfolgen. Gleiche End-Zellbytes und Auszahlungszustand nachweisen; exakte Zeit bis zur tatsaechlich sichtbaren Publikation separat von App-/Display-Frame-Tails vergleichen. Ein abgelaufenes 65-s-Deadline-Fenster ist rechtszensiert, keine gemessene Completion-Latenz. Der unveraenderte Input-Stress bleibt als spielerorientierter Test sinnvoll; unterschiedliche zugelassene Receipts/Ausgabearbeit machen aber eine renderer-isolierte Rangfolge ungueltig. Erst nach vollstaendiger echter Recovery (auch Lane-Loss/Wall-Kapazitaet), gleicher Arbeitsmenge und mehreren gepaarten Wiederholungen kann E353 belastbar beurteilt werden. Kein weiterer Test oder Build fuer diesen Dokumentationsnachtrag.
