# E185 - Original expedition badge-art library

Seven original Eisplanet visual motifs. E164 was checked before authoring: there was no existing production `assets/ui/svg/badges/` or E163 achievement table on `origin/main` at base `edb98c3`. The E145/E146/E147 artwork establishes the internal design vocabulary only; no existing navigation/resource/control icon was copied or rebranded. E163 owns actual criteria, event validity, award identities, persistence and progress; E164 owns the final gallery, controller routing, reduced-motion behavior and production integration. **Art IDs here are not achievement IDs.**

| Art ID | Image idea |
| --- | --- |
| `breath` | Mundgeruch / Bad Breath: a side-profile puff-cheeked astronaut exhales onto an ice chip. |
| `crystal` | Layered faceted crystal cluster breaking through its rocky bed. |
| `team` | Two distinct cool/warm suits with mechanically illustrated mittens and a shared gesture. |
| `fleet` | Three industrial rovers/trucks, staggered sizes and distinct wheel/body silhouettes. |
| `research` | Microscope, specimen and golden reagent vial mounted on a workbench. |
| `orbit` | Leicht übertrieben / Slight Overkill: absurdly large orbital light beam shining onto a tiny ice chip. A fictional artwork motif only. |
| `prestige` | Warm enamel expedition trophy with ice-star inset, two handles and solid stem/base. |

Each artwork has three unmistakable state silhouettes: **locked** (prominent padlock), **started** (clock with dotted/segment ring), **earned** (check and protruding award ribbon). Color, opacity, border accents and actual localized status labels are supplementary, not the sole distinction. A clock motif is symbolic, not a percent-complete or timer. 21 editable SVG masters (`frame`, `motif`, `state_marker` groups), 84 alpha PNG variants at 24/48/96/192 pixels. Shared design generator is canonical; generated SVGs are still independently editable. Do not copy the assets to a parallel active production folder; E164 should use these exact relative paths or extend the existing catalog with references.

`manifest.toml` is the single machine-readable art path/index, with stable art ID, existing Studio-local E170 title/description keys and exact SVG paths/raster formats. `hashes.json` lists deterministic content SHA256. Read through `src/studio/badges/art.rs` or use the TOML independently; production may load only the desired size/state and must decide actual achievement state elsewhere. No live event, progress, price, threshold or awards defined in this art catalog.

No third-party imagery, stock icon sources, or outside licenses. Original vector artwork by the project in E145's internal design palette. Authoring only uses already available `resvg-py==0.6.0` (MIT/Apache-2.0) and Pillow (HPND); no new runtime dependency. Regenerate with `python tools/studio/badges/export.py`; verify with `--check`; optional `--contact <path.jpg>` shows all native raster sizes. `--contact` is a static raster inspection of authored images, **not** a Bevy proof; see actual native gallery routes in `docs/studio/e185/`.
