# Firing Order – Lunex engine SFX bench

Upstream: https://github.com/Meenic/firing-order, pinned commit `1ac83c18551f7cf099feefebb1ff24f5e97ce1d9` (MIT, Meenic, 2026). `upstream/firing-order.cpp`, `LICENSE`, `CMakeLists.txt` are kept verbatim. `lunex_render.cpp` is a local C++17 offline wrapper using upstream `Engine`, `EngineSpec`, `Studio`, `makeEngines()` and the supported `hold(rpm, gas)` control. The wrapper is original project code for fictional/game sound only, not a model of real-world vehicle performance. The C++ bench is procedural. The offline acoustic pass uses the [CC0 field recordings](../../assets/audio/engines/CREDITS.md).

## Windows reproducibility

From the repository root with MinGW g++, Python and NumPy on PATH, run `powershell -NoProfile -File tools/firing_order/render.ps1`. The script compiles optimized C++17 in a temporary build directory and generates mono PCM16 48 kHz WAVs plus JSON sidecars. The upstream interactive Windows release may separately be built using `cmake -S tools/firing_order/upstream -B build-firing -G "MinGW Makefiles" -DCMAKE_BUILD_TYPE=Release` and `cmake --build build-firing --config Release`. No external live process is required by the game. The offline wrapper build used `g++ -O3 -std=c++17 -static lunex_render.cpp -o lunex-render.exe -lwinmm -luser32` on Windows.

Manual bench command: `lunex-render.exe g_klasse load outside reference.wav`. The fourth argument is an explicit output file. Supported perspectives: `outside`, `bay`, `cabin`. State: `idle`, `load`, `coast`, `start`, `stop`, and special `hover`, `flight`, `lift`. Start/stop are separately faded one-shots; loops include warmup, sample-overlap splice, RMS normalization by state/perspective, and validated loop endpoints in sidecar metadata. This is a fixed operating-point bench, not a recording of a complete actual driving session.

## Field recordings and the shipped bank

The wrapper writes 56 unprocessed references into a fresh temporary directory.
The road band script follows the same procedure for 48 load points and four
mechanical selector transients. The bay demonstration remains a raw bench take.
Run `render.ps1` for the complete pipeline, including the six stereo auditions.

`foley.py` extracts broad measured spectral envelopes by liftering the real
cepstrum. It shapes turbulent noise and distributes short exhaust and valve
grains at the engine cadence. Actual intake, air, starter and lever recordings
add local contacts. Both microphone perspectives share a seed, with separate
panel filtration and early reflections. Reference duration and RMS are
preserved. The wall time field measures the C++ render alone.

## Original game profile families

| key | audible model | idle / load / coast rpm |
|---|---|---|
| g_klasse | uneven cross-plane V8 mechanical pulse and intake, mellow exhaust | 720 / 2600 / 1900 |
| unimog | slow turbo diesel six, lower pitch, louder mechanical clatter | 650 / 1550 / 1150 |
| cessna | flat-four aviation approximation, two-blade prop contribution | 730 / 2250 / 1750 |
| hovercraft | higher-rpm impeller and separate lift state | 1450 / 3800 / 2400 |
| raumschiff | fictional filtered rotary-based pulse/resonance, separate hover and flight | 850 / 3550 / 1250 |

Numbers are acoustic game parameters, not engineering accuracy. File convention `assets/audio/engines/{road,air,plasma}/<key>_<state>_<perspective>.wav`. Metadata alongside each file records exact frames, mean RPM/throttle, measured RMS and render wall time. Reference motor-bay sample in `reference/`.

## Actual bench checks (2026-12-26)

- Source pinned, release wrapper compiled on Windows, 56 WAV game assets + one bay reference rendered successfully. `python tools/firing_order/validate.py` verifies 56 PCM assets, non-silence, no clipping (max peak 0.9300), metadata, loop seam sample delta max 0.0471 within local signal step, zero-faded one-shot endpoints. Outside load RMS matched at 0.16 over all five profiles.
- 2.7 s load loops took about 0.30–0.73 s wall time including calibration, equivalent to ~11–27% of a real-time second on that test machine for single-source offline synthesis. A decoded mono loop needs only 129,600 samples per clip and no engine-simulation steps at playback. These are offline measurements, not a direct live in-game multi-source CPU measurement. E67/E68 implement and profile runtime playback separately.
- Three perspectives were actually rendered, not judged by a human listener. Subjective blind identification, cockpit/exterior transition and full in-game hearing/loop/mix acceptance remain open. No copyrighted music or external recording included. The generated engine SFX are not musical compositions.

## E86 true drivetrain operating-point bank

The pinned upstream has not changed. The local wrapper additionally accepts
`lunex-render.exe g_klasse band_load outside sample.wav 2800 0.70` (or
`band_coast` at 0.025 gas). RPM and throttle come from this explicit fixed
bench control. Reproduce the 48 road loops and four original mechanical
one-shots with `python tools/firing_order/render_road_bands.py`; the full
render.ps1 pipeline invokes it before validation.

Each engine has six RPM reference points, two gas states, two perspectives.
The references are asset metadata, not a second driving transmission model.
The game re-pitches neighbouring loops to the same actual E85 RPM and blends
by actual E85 load. Shift cues react to a new confirmed shift_seq only.

Actual E86 bench: all 108 source effects validated, 48 band loops at exact
target mean RPM (within 1/min), 4 separate mechanical selector one-shots.
Max peak 0.9300 FS, largest loop seam sample delta 0.0640 FS within local
waveform steps. Coast/load RMS contrast 1.86–2.67x, cabin/outside RMS
0.65–0.93x, 0.039–0.167 RMS over all working points. 0.37–0.64s CPU/wall
per 2.7s band render on this Windows machine. This is objective bench
validation, not subjective hearing or in-game frame-time measurement.
## E63 actual callback benchmark (CPU only)

Run `powershell -NoProfile -File tools/firing_order/bench_live.ps1 -Capture`
from the repository root. Uses existing MinGW g++ or Visual Studio 2022
MSVC x64 Release; outputs into a fresh separate temp/result directory. The
actual pinned Engine/Studio 512-frame callback and the genuine shipped PCM
bank reference use the same acoustic profile family. It measures block
wall deadlines and thread CPU/cycles, with real live hold-telemetry response,
four invalid-input negatives and optional raw/level-matched short SFX probes.
See [R27 genuine result/limits](../../docs/abnahme/E63-live-callback-doti.md).
This does not install a live backend or change game assets. The game still
uses the offline PCM path; no game-device or human hearing claim.
