"""Read-only E247 audit of staged original sound effects and native cue wiring.

python tools/forest_preview_audio_probe.py --candidate <preview-worktree> [--runtime <asset-root>] [--json]
python tools/forest_preview_audio_probe.py --self-test

No audio output, GPU, external downloads or music are used. Byte identity,
PCM decode constraints, measurements and source wiring are mechanical checks,
not a listening test or proof of the real-time in-game audio mix.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
import struct
import subprocess
import tempfile
import tomllib
import unittest
from pathlib import Path, PurePosixPath


PREVIEW = "examples/forest_planet_play.rs"
ECONOMY = "src/forest_planet/preview_economy.rs"
DECODER = "src/audio/pcm.rs"
ADAPTER = "src/forest_planet/preview_audio.rs"
FOOTSTEPS = "src/forest_planet/preview_local_footsteps.rs"
VFX = "src/forest_planet/tool_vfx/mod.rs"
SOURCES = (PREVIEW, ECONOMY, DECODER, ADAPTER, FOOTSTEPS, VFX)
IGNITION = "audio/tools/feuerzeug_ignite.wav"
MIX_ROLES = {
    "wind": "audio/ice_layers/forest_wind.wav",
    "snow_step": "audio/world/step_ice.wav",
    "ground_step": "audio/world/step_ground.wav",
    "heat_fallback": "audio/world/burner.wav",
}
# Numerical silence guard only, far below an ordinary audio cue. A listening
# level or loudness target must be tested separately in the real game.
MIN_PEAK = 1e-5
MIN_RMS = 1e-6
GIT_OID = re.compile(r"(?:[0-9a-f]{40}|[0-9a-f]{64})\Z")


class AuditError(ValueError):
    """Missing, mismatched or invalid preview data."""


def require(condition: bool, message: str) -> None:
    if not condition:
        raise AuditError(message)


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def read(path: Path) -> bytes:
    require(path.is_file(), f"Missing file: {path}")
    try:
        return path.read_bytes()
    except OSError as exc:
        raise AuditError(f"Cannot read {path}: {exc}") from exc


def decode_utf8(data: bytes, label: str) -> str:
    try:
        return data.decode("utf-8-sig")
    except UnicodeError as exc:
        raise AuditError(f"Invalid UTF-8: {label}") from exc


def git(repo: Path, *args: str) -> bytes:
    process = subprocess.run(
        ("git", "-C", str(repo), *args), stdout=subprocess.PIPE,
        stderr=subprocess.PIPE, check=False,
    )
    require(process.returncode == 0,
            f"Git lookup failed ({' '.join(args)}): {process.stderr.decode('utf-8', 'replace').strip()}")
    return process.stdout


def git_text(repo: Path, *args: str) -> str:
    return git(repo, *args).decode("ascii").strip()


def under(root: Path, relative: str) -> Path:
    parts = PurePosixPath(relative)
    require(not parts.is_absolute() and ".." not in parts.parts and "\\" not in relative,
            f"Untrusted relative asset path: {relative}")
    candidate = (root / Path(*parts.parts)).resolve()
    require(candidate.is_relative_to(root.resolve()), f"Asset escapes selected root: {relative}")
    return candidate


def verify_asset_bytes(source: str, staged: bytes, tracked: bytes, entry: dict) -> None:
    require(entry.get("path") == source.removeprefix("assets/"),
            f"Manifest runtime path mismatch: {source}")
    require(entry.get("bytes") == len(staged), f"Manifest byte size mismatch: {source}")
    require(entry.get("sha256") == sha256(staged), f"Staged SHA256 mismatch: {source}")
    require(staged == tracked, f"Staged asset differs from the original tracked bytes: {source}")


def verify_asset(
    candidate: Path, runtime: Path, source: str, entry: dict, source_commit: str, head: str,
) -> tuple[bytes, dict]:
    require(source.startswith("assets/"), f"Unexpected source asset: {source}")
    runtime_name = source.removeprefix("assets/")
    require(isinstance(entry, dict), f"Missing manifest entry: {source}")
    staged = read(under(runtime, runtime_name))
    oid = entry.get("git_blob", "")
    require(isinstance(oid, str) and GIT_OID.fullmatch(oid) is not None, f"Bad Git blob in manifest: {source}")
    original_oid = git_text(candidate, "rev-parse", "--verify", f"{source_commit}:{source}")
    current_oid = git_text(candidate, "rev-parse", "--verify", f"{head}:{source}")
    require(oid == original_oid == current_oid,
            f"Manifest or staged source is stale/not tracked at candidate HEAD: {source}")
    tracked = git(candidate, "cat-file", "blob", oid)
    verify_asset_bytes(source, staged, tracked, entry)
    return staged, {
        "source": source, "runtime": runtime_name, "bytes": len(staged),
        "git_blob": oid, "sha256": sha256(staged),
    }


def pcm_info(data: bytes, label: str) -> dict:
    """Parse RIFF PCM and measure the playable mono downmix from source samples.

    Accepted formats/rate/channels/120s limit mirror the current Rust PcmClip.
    The container checks are stricter than its minimal bounds checks.
    """
    require(len(data) >= 12 and data[:4] == b"RIFF" and data[8:12] == b"WAVE",
            f"Not RIFF/WAVE PCM: {label}")
    require(struct.unpack_from("<I", data, 4)[0] + 8 == len(data),
            f"RIFF size does not match file: {label}")
    fmt = raw = None
    pos = 12
    while pos < len(data):
        require(pos + 8 <= len(data), f"Truncated WAV chunk header: {label}")
        chunk, length = struct.unpack_from("<4sI", data, pos)
        start = pos + 8
        end = start + length
        padded = end + length % 2
        require(padded <= len(data), f"Truncated WAV chunk or pad: {label} {chunk!r}")
        payload = memoryview(data)[start:end]
        if chunk == b"fmt ":
            require(fmt is None, f"Duplicate WAV fmt: {label}")
            fmt = payload
        elif chunk == b"data":
            require(raw is None, f"Duplicate WAV data: {label}")
            raw = payload
        pos = padded
    require(fmt is not None and len(fmt) >= 16 and raw is not None and len(raw) > 0,
            f"Missing/empty WAV fmt or samples: {label}")
    assert fmt is not None and raw is not None
    codec, channels, rate, byte_rate, align, bits = struct.unpack_from("<HHIIHH", fmt)
    if codec == 0xFFFE:
        require(len(fmt) >= 40 and struct.unpack_from("<H", fmt, 16)[0] >= 22,
                f"Invalid extensible WAV fmt: {label}")
        subtype = struct.unpack_from("<I", fmt, 24)[0]
        require(bytes(fmt[28:40]) == b"\x00\x00\x10\x00\x80\x00\x00\xaa\x00\x38\x9b\x71",
                f"Unknown extensible WAV GUID: {label}")
        codec = subtype
    require(channels in (1, 2) and 8000 <= rate <= 192000,
            f"Unsupported preview WAV channel count/sample rate: {label}")
    require((codec == 1 and bits in (8, 16, 24, 32)) or (codec == 3 and bits == 32),
            f"Unsupported preview PCM format: {label}, codec={codec}, bits={bits}")
    stride = bits // 8
    require(align == channels * stride and byte_rate == align * rate and len(raw) % align == 0,
            f"Inconsistent WAV block alignment/data rate: {label}")
    frames = len(raw) // align
    require(0 < frames <= rate * 120, f"WAV duration exceeds preview decoder limit: {label}")

    if codec == 3:
        samples = (x[0] for x in struct.iter_unpack("<f", raw))
    elif bits == 8:
        samples = ((x - 128) / 128 for x in raw)
    elif bits == 16:
        samples = (x[0] / 32768 for x in struct.iter_unpack("<h", raw))
    elif bits == 32:
        samples = (x[0] / 2147483648 for x in struct.iter_unpack("<i", raw))
    else:
        samples = (int.from_bytes(raw[i:i + 3], "little", signed=True) / 8388608
                   for i in range(0, len(raw), 3))

    # Rust decoder clamps channels to [-1,1], then averages channels to mono.
    channel_peak = peak = square_sum = 0.0
    nonzero = clipped = clip_frames = 0
    for _ in range(frames):
        mono_sum = 0.0
        for _ in range(channels):
            sample = next(samples)
            require(math.isfinite(sample), f"Nonfinite PCM sample: {label}")
            channel_peak = max(channel_peak, abs(sample))
            clipped += abs(sample) > 1.0
            mono_sum += min(1.0, max(-1.0, sample))
        mono = mono_sum / channels
        peak = max(peak, abs(mono))
        square_sum += mono * mono
        nonzero += mono != 0.0
        clip_frames += abs(mono) >= 1.0
    rms = math.sqrt(square_sum / frames)
    require(peak >= MIN_PEAK and rms >= MIN_RMS and nonzero > 0,
            f"Silent or effectively silent mono downmix: {label}")
    return {
        "codec": "integer_pcm" if codec == 1 else "float_pcm",
        "channels": channels, "sample_rate_hz": rate, "bits_per_sample": bits,
        "frames": frames, "duration_s": round(frames / rate, 6),
        "mono_peak": round(peak, 8), "mono_rms": round(rms, 8),
        "mono_peak_dbfs": round(20 * math.log10(peak), 4),
        "mono_rms_dbfs": round(20 * math.log10(rms), 4),
        "channel_peak_before_clamp": round(channel_peak, 8),
        "nonzero_mono_frames": nonzero, "clamped_input_samples": clipped,
        "full_scale_mono_frames": clip_frames,
    }


def compact(source: str) -> str:
    # Whitespace-only compaction of this specific Rust source contract. Do not
    # claim general Rust AST parsing. Remove line/block comments first so a
    # commented-out cue wiring fragment cannot satisfy these assertions.
    source = re.sub(r"/\*.*?\*/", "", source, flags=re.DOTALL)
    source = re.sub(r"//[^\n]*", "", source)
    return re.sub(r"\s+", "", source)


def literal(source: str, token: str, label: str) -> None:
    require(token in source, f"Source cue wiring mismatch: {label}")


def number(value: object, key: str) -> float:
    require(isinstance(value, (int, float)) and not isinstance(value, bool),
            f"Invalid balancing number: {key}")
    value = float(value)
    require(math.isfinite(value) and value > 0.0, f"Non-positive/nonfinite balancing: {key}")
    return value


def catalog_and_balance(economy_src: str, balancing: dict) -> tuple[list[dict], list[str]]:
    match = re.search(
        r"const\s+CATALOG\s*:\s*\[\s*\(\s*&str\s*,\s*&str\s*\)\s*;\s*(\d+)\s*\]\s*=\s*\[(.*?)\]\s*;",
        economy_src, flags=re.DOTALL,
    )
    require(match is not None, "Current native tool catalog declaration not found")
    assert match is not None
    ids = re.findall(r'\(\s*"([a-z0-9_]+)"\s*,\s*"[^"]+"\s*\)', match.group(2))
    require(len(ids) == int(match.group(1)) and len(set(ids)) == len(ids),
            "Native tool catalog count/identities invalid")
    balanced = balancing.get("werkzeuge")
    require(isinstance(balanced, dict) and set(ids) == set(balanced),
            "Native tool catalog and actual staged balancing IDs differ")
    step_match = re.search(r"const\s+CONTINUOUS_STEP_S\s*:\s*f64\s*=\s*([0-9.eE+\-]+)\s*;", economy_src)
    require(step_match is not None, "Native continuous numerical step not found")
    assert step_match is not None
    step = number(float(step_match.group(1)), "CONTINUOUS_STEP_S")
    code = compact(economy_src)
    literal(code, "(None,Some(_))=>true", "direct-area tools supported")
    literal(code, "(Some(projectile),None)=>{", "projectile tools separated")
    require(re.search(r"\(Some\(projectile\),None\)=>\{.*?false\},?\};", code) is not None,
            "Projectile support gate does not explicitly return false")

    supported, unsupported = [], []
    for tool in ids:
        cfg = balanced[tool]
        require(isinstance(cfg, dict), f"Invalid tool config: {tool}")
        price = number(cfg.get("preis"), f"{tool}.preis")
        reach = number(cfg.get("reichweite_m"), f"{tool}.reichweite_m")
        direct = "m2_pro_s" in cfg
        projectile = "projektil" in cfg
        require(direct != projectile, f"Expected exactly one direct/projectile mode: {tool}")
        if projectile:
            require(isinstance(cfg["projektil"], str) and bool(cfg["projektil"].strip())
                    and "intervall_s" in cfg and "breite_m" not in cfg,
                    f"Malformed disabled projectile tool config: {tool}")
            number(cfg["intervall_s"], f"{tool}.intervall_s")
            unsupported.append(tool)
            continue
        area_rate = number(cfg["m2_pro_s"], f"{tool}.m2_pro_s")
        if tool != "atem":
            number(cfg.get("breite_m"), f"{tool}.breite_m")
        interval = number(cfg.get("intervall_s", step), f"{tool}.intervall_s")
        supported.append({
            "id": tool, "price": price, "reach_m": reach, "area_per_s": area_rate,
            "effective_pulse_interval_s": interval, "cue": f"audio/tools/{tool}.wav",
        })
    return supported, unsupported


def check_wiring(preview_src: str, economy_src: str, decoder_src: str, adapter_src: str,
                 footsteps_src: str, vfx_src: str) -> dict:
    """Fail closed if the currently audited Rust cue wiring changes structurally."""
    src = compact(preview_src.split("#[cfg(test)]", 1)[0])
    foot = compact(footsteps_src.split("#[cfg(test)]", 1)[0])
    vfx = compact(vfx_src.split("#[cfg(test)]", 1)[0])
    decoder = compact(decoder_src)
    # Exclude tests from source-token checks: test assertions must never make
    # a missing production branch appear to be wired.
    adapter = compact(adapter_src.split("#[cfg(test)]", 1)[0])
    literal(src, "ForestEconomy::load(&PathBuf::from(&asset_root),sandbox)", "runtime balancing root")
    literal(compact(economy_src), '.join("balancing.toml")', "native balancing file")
    literal(src, ".add_audio_source::<pcm::PcmClip>()", "PCM source registered")
    literal(src, "pcm::PcmClip::from_wav(&std::fs::read(root.0.join(path))", "actual runtime WAV decoding")
    literal(src, 'letwind=clip("audio/ice_layers/forest_wind.wav")', "wind source")
    literal(src, '.tools().iter().filter(|t|t.supported).filter_map(|t|{', "direct-tool cue filter")
    literal(src, 'letpath=format!("audio/tools/{}.wav",t.id)', "cue identity/path mapping")
    literal(src, '.is_file().then(||(t.id.clone(),clip(&path)))', "cue inserted by exact tool ID")
    literal(src, 'letaudio=PreviewAudio{tool_cues,', "tool cue map stored")
    literal(src, 'snow:clip("audio/world/step_ice.wav")', "snow-step source")
    literal(src, 'ground:clip("audio/world/step_ground.wav")', "ground-step source")
    literal(src, 'heat:clip("audio/world/burner.wav")', "heat fallback source")
    literal(src, "commands.insert_resource(audio)", "audio resource installed")
    literal(src, "AudioPlayer(wind),PlaybackSettings::LOOP.with_volume", "wind loop")
    require(re.search(r"\.add_systems\(Update,\([^)]*,sound,", src),
            "Native sound update system not registered")
    literal(src, '#[path="../src/forest_planet/preview_local_footsteps.rs"]modpreview_local_footsteps;',
            "local step adapter module loaded")
    literal(src, '#[path="../src/forest_planet/tool_vfx/mod.rs"]modtool_vfx;', "loop contact module loaded")
    literal(src, "ContactOutcome::Miss=>tool_vfx::Aim::Free,"
                 "ContactOutcome::BareTerrain=>tool_vfx::Aim::Exposed,"
                 "_=>tool_vfx::Aim::Blocked,", "exposed ground distinct from miss or blocker")
    literal(src, f'ignite:clip("{IGNITION}")', "E226 lighter ignition source")
    sound_match = re.search(r"fnsound\(.*?(?=fn[a-zA-Z_])", src)
    require(sound_match is not None, "Native sound update body not found")
    assert sound_match is not None
    sound_body = sound_match.group(0)
    literal(sound_body, "mutstep:Local<preview_local_footsteps::PreviewLocalFootsteps>",
            "persistent step adapter")
    literal(sound_body, "step.tick(&mutcommands,FootstepFrame{position:transform.translation.xz(),"
                        "dt_s:time.delta_secs(),grounded:body.altitude<=0.01,"
                        "active:state.capture&&state.delay<=0.0&&!shop.open,stance,rebase_serial:0,},"
                        "&FootstepConfig::default(),&clips,&audio.snow,&audio.ground,"
                        "|xz|Some(patch.frost(xz.x,xz.y)),);", "accepted movement and frost sample")
    literal(foot, "letdecision=self.cadence.tick(frame,config,frost_at);"
                  "ifdecision.stop_voice{self.stop_voice(commands);}ifletSome(event)=decision.event{"
                  "lethandle=matchevent.material{FootstepMaterial::Snow=>snow,FootstepMaterial::Ground=>ground,};",
            "step cadence and surface-dependent cue selection")
    literal(foot, "letmaterial=iffrost>config.snow_threshold{FootstepMaterial::Snow}else{FootstepMaterial::Ground};",
            "step snow threshold")
    literal(foot, "ifletSome(entity)=self.voice.take(){commands.entity(entity).try_despawn();}",
            "stop previous step entity")
    literal(foot, "letusable=clips.get(handle).is_some_and(|c|{letduration=c.seconds();"
                  "duration.is_finite()&&duration>0.&&duration<=2.});"
                  "ifusable&&event.gain>0.{self.stop_voice(commands);self.voice=Some(commands.spawn(("
                  "AudioPlayer(handle.clone()),PlaybackSettings::DESPAWN.with_volume(Volume::Linear(event.gain))"
                  ".with_speed(event.pitch),)).id(),);", "bounded step playback")
    require(foot.count("AudioPlayer(") == 1 and sound_body.count("step.tick(") == 1,
            "Duplicate step playback")
    defaults = re.search(r"implDefaultforFootstepConfig.*?snow_threshold:([0-9.]+),gain:([0-9.]+),", foot)
    require(defaults is not None, "Native step configuration missing")
    assert defaults is not None
    threshold = number(float(defaults.group(1)), "step threshold")
    step_gain = number(float(defaults.group(2)), "step gain")
    require(threshold <= 1.0 and step_gain <= 1.0, "Invalid step threshold or gain")
    literal(vfx, "letkey=(id,revision);letcontinued=aim==Aim::Exposed&&self.0==Some(key);"
                 "if!hot&&!continued{self.0=None;}hot||continued}", "continuation requires same exposed contact")
    literal(vfx, "self.0=playing.then_some((id,revision));", "only playing loop retains contact")
    literal(vfx, "ifself.0.is_some_and(|(old,_)|old==id){self.0=Some((id,revision));}",
            "only existing matching loop can advance")
    literal(sound_body, "mutcontact:Local<tool_vfx::LoopContact>", "persistent loop contact")
    literal(sound_body, "letindex=economy.selected_index();"
                        "letvalid=contact.valid(state.hot,state.tool_aim,index,patch.revision)||"
                        "(state.capture&&!shop.open&&heat.finishing_local_impulse(&tool.id,patch.revision));",
            "loop contact/receipt forwarding")
    literal(src, "letarea=patch.heat_budget(point,pulse.radius_m,pulse.budget_m2);"
                 "state.tool_receipt|=area>0.;economy.record_area(area);", "accepted local pulse only")
    literal(sound_body, "ifstate.tool_receipt{heat.confirm_local_pulse(patch.revision);}",
            "confirmed pulse does not run a second cadence clock")
    literal(adapter, "pubfnfinishing_local_impulse(&self,tool_id:&str,revision:u64)->bool{"
                     "self.cadence.mode==Some(HeatPlayback::Impulse)&&self.cadence.voice_started"
                     "&&self.cadence.tool_id.as_deref()==Some(tool_id)"
                     "&&self.cadence.observed_revision==Some(revision)"
                     "&&self.cadence.impulse_wait_s>TIME_EPS}",
            "finish only the current confirmed short impulse")
    literal(adapter, "pubfnconfirm_local_pulse(&mutself,revision:u64){"
                     "ifself.cadence.observed_revision.is_some_and(|last|revision>last){"
                     "self.cadence.impulse_wait_s=0.;}}", "only fresh local impulses may bypass the duplicate wait")
    literal(src, '#[path="../src/forest_planet/preview_audio.rs"]modpreview_audio;', "native heat adapter module loaded")
    literal(sound_body, "mutheat:Local<preview_audio::PreviewHeatAudio>", "one persistent native heat adapter")
    literal(sound_body, "clips:Res<Assets<pcm::PcmClip>>", "actual loaded PCM durations available")
    literal(sound_body, "lettool=economy.selected();", "selected native tool")
    literal(sound_body, "lethandle=audio.tool_cues.get(&tool.id).unwrap_or(&audio.heat);",
            "heat lookup uses selected tool ID and original fallback")
    literal(sound_body, "letcue=clips.get(handle).map(|c|(handle,c.seconds()));",
            "actual loaded cue duration forwarded")
    call = re.search(
        r"letgain=([0-9.]+);letcue_decision=heat\.tick\(&mutcommands,time\.delta_secs\(\),valid&&tool\.supported,"
        r"patch\.revision,&tool\.id,tool\.pulse_s,cue,gain,?\);", sound_body,
    )
    require(call is not None, "Native heat adapter contact/receipt/selected cue/cadence forwarding mismatch")
    assert call is not None
    heat_gain = number(float(call.group(1)), "heat adapter gain")
    require(heat_gain <= 1.0, "Native heat playback gain > 1")
    literal(sound_body, "mutignition:Local<Option<Entity>>", "single ignition entity")
    literal(sound_body, "ifcue_decision.stop||cue_decision.play.is_some(){"
                        "ifletSome(old)=ignition.take(){commands.entity(old).try_despawn();}"
                        "ifcue_decision.play==Some(preview_audio::HeatPlayback::ContinuousLoop)"
                        '&&tool.id=="feuerzeug"{*ignition=Some(commands.spawn(('
                        "AudioPlayer(audio.ignite.clone()),PlaybackSettings::DESPAWN.with_volume(Volume::Linear(gain)),"
                        ")).id(),);}contact.started(index,patch.revision,"
                        "cue_decision.play==Some(preview_audio::HeatPlayback::ContinuousLoop),);"
                        "}elseifstate.hot{contact.advance(index,patch.revision);}",
            "bounded lighter-only ignition and loop contact lifecycle")
    require(sound_body.count("AudioPlayer(") == 1 and sound_body.count("heat.tick(") == 1,
            "Native sound bypasses bounded adapter or has duplicate heat playback")
    require("ifstate.hot&&patch.revision!=*heat" not in sound_body,
            "Former revision-triggered direct playback remains in sound")

    # The exact adapter lifecycle must still be one tracked Entity, with an
    # old voice removed before a replacement and loop/one-shot selected from
    # actual loaded duration and configured numerical cadence.
    literal(adapter, "pubstructPreviewHeatAudio{cadence:HeatCadence,voice:Option<Entity>,}",
            "adapter has exactly one optional tracked voice")
    literal(adapter, "letusable=cue.is_some()&&gain.is_finite()&&gain>0.0&&gain<=1.0;",
            "missing/invalid cue fails closed")
    literal(adapter, "letduration=cue.map_or(0.0,|(_,seconds)|seconds);", "adapter forwards actual duration")
    literal(adapter, "letdecision=self.cadence.tick(dt_s,valid_contact&&usable,revision,tool_id,pulse_s,duration,);",
            "adapter forwards contact, receipt, selected tool and cue cadence")
    literal(adapter, "ifdecision.stop||decision.play.is_some(){ifletSome(entity)=self.voice.take(){commands.entity(entity).try_despawn();",
            "stop old voice Entity before starting replacement")
    literal(adapter, "HeatPlayback::Impulse=>PlaybackSettings::DESPAWN", "short impulses self-despawn")
    literal(adapter, "HeatPlayback::ContinuousLoop=>PlaybackSettings::LOOP", "continuous hold uses a single loop")
    literal(adapter, "self.voice=Some(commands.spawn((AudioPlayer(handle.clone()),settings.with_volume(Volume::Linear(gain)),)).id(),);",
            "only one new Entity stores the chosen original PCM handle")
    require(adapter.count("AudioPlayer(") == 1 and adapter.count("commands.spawn(") == 1,
            "Adapter has another unbounded AudioPlayer spawn path")
    require(adapter.index("commands.entity(entity).try_despawn()") < adapter.index("commands.spawn("),
            "Replacement order does not stop old voice before spawn")

    literal(adapter, "ifduration_sasf64>pulse_sasf64+TIME_EPS{Self::ContinuousLoop}else{Self::Impulse}",
            "clip longer than pulse spacing is held loop, not a repeatedly spawned one-shot")
    literal(adapter, "decision.stop|=self.voice_started;self.tool_id=None;self.mode=None;self.voice_started=false;self.impulse_wait_s=0.0;",
            "clearing contact or switching resets previous playback state")
    literal(adapter, "letlast=self.observed_revision.replace(revision);", "revision receipts consumed once")
    literal(adapter, "letnew_receipt=last.is_some_and(|r|revision>r);", "only fresh positive revision can start sound")
    literal(adapter, "letreset=last.is_some_and(|r|revision<r);", "world revision reset stops sound")
    literal(adapter, "ifreset||!valid_contact||!valid_dt||tool_id.is_empty()||!pulse_s.is_finite()||pulse_s<=0.0||!duration_s.is_finite()||duration_s<=0.0||duration_s>120.0{self.clear_voice(&mutdecision);returndecision;}",
            "release/lost contact/invalid timing/clip/reset stops heat")
    literal(adapter, "ifself.tool_id.as_deref()!=Some(tool_id)||self.mode!=Some(mode){self.clear_voice(&mutdecision);",
            "tool switch clears old voice")
    literal(adapter, "if!new_receipt||self.global_wait_s>TIME_EPS{returndecision;}",
            "no stale receipt or rapid source retrigger")
    literal(adapter, "HeatPlayback::ContinuousLoopifself.voice_started=>returndecision",
            "continuous loop does not retrigger at numerical heat cadence")
    literal(adapter, "HeatPlayback::Impulseifself.impulse_wait_s>TIME_EPS=>returndecision",
            "impulse waits for cadence and previous clip")
    literal(adapter, "decision.stop|=self.voice_started;decision.play=Some(mode);self.voice_started=true;self.global_wait_s=MIN_START_GAP_S;",
            "new receipt has bounded single-voice replacement")
    literal(adapter, "self.impulse_wait_s=MIN_START_GAP_S.max(pulse_sasf64).max(duration_sasf64);",
            "unattributed observations keep the full impulse guard")
    literal(adapter, "self.global_wait_s=(self.global_wait_s-dt).max(0.0);",
            "global start wait advances monotonically")
    literal(adapter, "self.impulse_wait_s=(self.impulse_wait_s-dt).max(0.0);",
            "impulse wait advances monotonically")
    cadence_constants = {}
    for key in ("MIN_START_GAP_S", "TIME_EPS"):
        match = re.search(r"const" + key + r":f64=([0-9.eE+\-]+);", adapter)
        require(match is not None, f"Native audio scheduler timing not found: {key}")
        assert match is not None
        cadence_constants[key] = number(float(match.group(1)), key)
    require(cadence_constants["TIME_EPS"] < cadence_constants["MIN_START_GAP_S"],
            "Native source-start timing epsilon defeats guard")
    literal(decoder, 'bytes.get(..4)!=Some(b"RIFF")', "Rust RIFF decoder")
    literal(decoder, "data.push(sum/channelsasf32)", "Rust mono downmix")
    literal(decoder, "sample.clamp(-1.0,1.0)", "Rust PCM clamp")
    literal(decoder, "implDecodableforPcmClip", "Rust playback decoder")

    def gain_after(token: str) -> float:
        suffix = src[src.index(token):]
        match = re.search(r"PlaybackSettings::(?:LOOP|DESPAWN)\.with_volume\(bevy::audio::Volume::Linear\(([0-9.]+)\)\)", suffix)
        require(match is not None, f"Native playback gain not found: {token}")
        assert match is not None
        gain = number(float(match.group(1)), token)
        require(gain <= 1.0, f"Native playback gain > 1: {token}")
        return gain

    return {
        "static_source_contract": "pass",
        "wind_loop_gain": gain_after("AudioPlayer(wind)"),
        "step_one_shot_gain": step_gain,
        "step_gain_is_nominal_before_stance_and_variation": True,
        "step_snow_threshold": threshold,
        "ignition": IGNITION,
        "ignition_gain": heat_gain,
        "max_tracked_ignition_entities": 1,
        "heat_voice_gain": heat_gain,
        "max_tracked_heat_voice_entities": 1,
        "min_source_start_gap_s": cadence_constants["MIN_START_GAP_S"],
        "scheduler_time_epsilon_s": cadence_constants["TIME_EPS"],
        "runtime_fallback": MIX_ROLES["heat_fallback"],
        "note": "Original decoder, selected-tool forwarding and one heat voice plus a separate lighter ignition are source-checked. "
                "Actual device playback, mixer and listening are not measured.",
    }


def audit(candidate: Path, runtime: Path) -> dict:
    require(candidate.is_dir() and runtime.is_dir(), "Candidate or staged asset root missing")
    head = git_text(candidate, "rev-parse", "--verify", "HEAD")
    source_snapshot = {name: read(under(candidate, name)) for name in SOURCES}
    sources = {name: decode_utf8(data, name) for name, data in source_snapshot.items()}
    manifest_bytes = read(under(runtime, "forest/asset-manifest.json"))
    try:
        manifest = json.loads(decode_utf8(manifest_bytes, "asset-manifest.json"))
    except json.JSONDecodeError as exc:
        raise AuditError(f"Invalid staged asset manifest: {exc}") from exc
    source_commit = manifest.get("source_commit", "")
    require(isinstance(source_commit, str) and GIT_OID.fullmatch(source_commit) is not None,
            "Missing exact staged Git revision in manifest")
    files = manifest.get("files")
    require(isinstance(files, dict) and "assets/balancing.toml" in files, "Missing manifest files/balancing entry")
    balancing_bytes, balancing_info = verify_asset(candidate, runtime, "assets/balancing.toml",
                                                    files["assets/balancing.toml"], source_commit, head)
    try:
        balancing = tomllib.loads(decode_utf8(balancing_bytes, "balancing.toml"))
    except tomllib.TOMLDecodeError as exc:
        raise AuditError(f"Invalid staged tool balancing: {exc}") from exc
    supported, unsupported = catalog_and_balance(sources[ECONOMY], balancing)
    wiring = check_wiring(*(sources[name] for name in SOURCES))

    required = {f"assets/{tool['cue']}" for tool in supported}
    required.add(f"assets/{IGNITION}")
    required.update(f"assets/{path}" for path in MIX_ROLES.values())
    staged_wavs = {name for name in files if name.startswith("assets/") and name.lower().endswith(".wav")}
    require(required <= staged_wavs, f"Missing supported tool/ambient/step cue in manifest: {sorted(required - staged_wavs)}")
    actual_wavs = {path.relative_to(runtime).as_posix() for path in runtime.rglob("*.wav") if path.is_file()}
    manifest_wavs = {name.removeprefix("assets/") for name in staged_wavs}
    require(actual_wavs == manifest_wavs, f"Unexpected/missing staged WAV paths: {sorted(actual_wavs ^ manifest_wavs)}")

    audio = {}
    for source in sorted(staged_wavs):
        data, info = verify_asset(candidate, runtime, source, files[source], source_commit, head)
        info.update(pcm_info(data, source))
        info["native_wired"] = source in required
        audio[info["runtime"]] = info

    legacy_overlaps = []
    loops = []
    impulses = []
    # Match the Rust decision's actual f32 cue duration and pulse interval;
    # neither the label nor the legacy estimate measures audible playback.
    f32 = lambda v: struct.unpack("<f", struct.pack("<f", v))[0]
    for tool in supported:
        stats = audio[tool["cue"]]
        duration = stats["frames"] / stats["sample_rate_hz"]
        interval = tool["effective_pulse_interval_s"]
        estimate = max(1, math.ceil(duration / interval - 1e-10))
        tool["legacy_nominal_overlap_if_every_pulse_spawned"] = estimate
        tool["scheduled_max_tracked_heat_voice_entities"] = 1
        actual_duration = f32(f32(stats["frames"]) / f32(stats["sample_rate_hz"]))
        mode = ("continuous_loop" if actual_duration > f32(interval) + wiring["scheduler_time_epsilon_s"]
                else "impulse")
        tool["scheduled_playback_mode"] = mode
        if mode == "continuous_loop":
            loops.append(tool["id"])
        else:
            impulses.append(tool["id"])
        if estimate > 1:
            legacy_overlaps.append(tool["id"])
    require("feuerzeug" in loops, "Ignition requires the actual lighter cue in continuous-loop mode")
    require(audio[IGNITION]["sha256"] != audio["audio/tools/feuerzeug.wav"]["sha256"],
            "Ignition must be distinct from the sustained lighter cue")
    for role in ("snow_step", "ground_step"):
        wav = audio[MIX_ROLES[role]]
        require(wav["frames"] <= 2 * wav["sample_rate_hz"], f"Step exceeds native adapter limit: {role}")
    by_hash: dict[str, list[str]] = {}
    for path, stats in audio.items():
        by_hash.setdefault(stats["sha256"], []).append(path)

    # Read candidate source hashes and ensure files weren't changing under us.
    source_proof = []
    for name in SOURCES:
        data = source_snapshot[name]
        require(data == read(under(candidate, name)), f"Candidate source changed during audit: {name}")
        tracked = git(candidate, "show", f"{head}:{name}")
        source_proof.append({
            "path": name, "sha256_worktree": sha256(data),
            "matches_head_normalized_line_endings": data.replace(b"\r\n", b"\n") == tracked.replace(b"\r\n", b"\n"),
        })
    require(head == git_text(candidate, "rev-parse", "--verify", "HEAD"), "Candidate HEAD changed during audit")
    require(manifest_bytes == read(under(runtime, "forest/asset-manifest.json")), "Staged manifest changed during audit")

    return {
        "status": "pass",
        "scope": "tracked/staged file identity, PCM data, static native cue wiring",
        "listening_test": False,
        "native_audio_mix_measured": False,
        "candidate_head": head, "asset_source_commit": source_commit,
        "manifest_sha256": sha256(manifest_bytes),
        "balancing": balancing_info,
        "source_wiring": wiring, "source_files": source_proof,
        "supported_direct_tools": supported,
        "unsupported_projectile_tools": unsupported,
        "native_non_tool_cues": MIX_ROLES,
        "additional_staged_but_not_wired_wavs": sorted(manifest_wavs - {name.removeprefix("assets/") for name in required}),
        "identical_audio_content_groups": sorted(paths for paths in by_hash.values() if len(paths) > 1),
        "legacy_overlap_candidates_avoided_by_scheduler_contract": legacy_overlaps,
        "scheduled_continuous_loop_tools": loops,
        "scheduled_impulse_tools": impulses,
        "overlap_note": "Legacy duration/cadence estimate is now addressed by the source-checked single-voice scheduler. "
                        "Actual audio output, gain balance, loop seam and listening remain unmeasured.",
        "wav_count": len(audio), "wavs": list(audio.values()),
    }


def synthetic_wav(samples: list[int], channels: int = 1, rate: int = 48000, align=None) -> bytes:
    """Explicit synthetic PCM fixture; not a new game sound or native evidence."""
    raw = struct.pack("<" + "h" * len(samples), *samples)
    align = 2 * channels if align is None else align
    fmt = struct.pack("<HHIIHH", 1, channels, rate, rate * align, align, 16)
    body = b"WAVEfmt " + struct.pack("<I", len(fmt)) + fmt + b"data" + struct.pack("<I", len(raw)) + raw
    return b"RIFF" + struct.pack("<I", len(body)) + body


# Synthetic source contract excerpt used solely to exercise rejection paths.
SYNTHETIC_ADAPTER = '''
const MIN_START_GAP_S: f64 = 0.05;
pub fn confirm_local_pulse(&mut self, revision: u64) {
    if self.cadence.observed_revision.is_some_and(|last| revision > last) {
        self.cadence.impulse_wait_s = 0.;
    }
}
const TIME_EPS: f64 = 0.00001;
fn from_cadence(duration_s:f32,pulse_s:f32) -> Self {
 if duration_s as f64 > pulse_s as f64 + TIME_EPS {Self::ContinuousLoop} else {Self::Impulse}
}
fn clear_voice(&mut self, decision:&mut HeatAudioDecision) {
 decision.stop |= self.voice_started;
 self.tool_id = None;
 self.mode = None;
 self.voice_started = false;
 self.impulse_wait_s = 0.0;
}
fn scheduler_tick() {
 self.global_wait_s = (self.global_wait_s - dt).max(0.0);
 self.impulse_wait_s = (self.impulse_wait_s - dt).max(0.0);
 let last = self.observed_revision.replace(revision);
 let new_receipt = last.is_some_and(|r| revision > r);
 let reset = last.is_some_and(|r| revision < r);
 if reset || !valid_contact || !valid_dt || tool_id.is_empty() ||
 !pulse_s.is_finite() || pulse_s <= 0.0 || !duration_s.is_finite() ||
 duration_s <= 0.0 || duration_s > 120.0 {
 self.clear_voice(&mut decision); return decision;
 }
 if self.tool_id.as_deref() != Some(tool_id) || self.mode != Some(mode) {
 self.clear_voice(&mut decision);
 }
 if !new_receipt || self.global_wait_s > TIME_EPS {return decision;}
 match mode {
 HeatPlayback::ContinuousLoop if self.voice_started => return decision,
 HeatPlayback::Impulse if self.impulse_wait_s > TIME_EPS => return decision,
 _ => {}
 }
 decision.stop |= self.voice_started;
 decision.play = Some(mode);
 self.voice_started = true;
 self.global_wait_s = MIN_START_GAP_S;
 if mode == HeatPlayback::Impulse {
 self.impulse_wait_s = MIN_START_GAP_S.max(pulse_s as f64).max(duration_s as f64);
 }
}
pub struct PreviewHeatAudio {cadence:HeatCadence, voice:Option<Entity>,}
pub fn finishing_local_impulse(&self, tool_id: &str, revision: u64) -> bool {
        self.cadence.mode == Some(HeatPlayback::Impulse)
            && self.cadence.voice_started
            && self.cadence.tool_id.as_deref() == Some(tool_id)
            && self.cadence.observed_revision == Some(revision)
            && self.cadence.impulse_wait_s > TIME_EPS
    }
fn adapter_tick() {
 let usable = cue.is_some() && gain.is_finite() && gain > 0.0 && gain <= 1.0;
 let duration = cue.map_or(0.0, |(_,seconds)|seconds);
 let decision = self.cadence.tick(dt_s,valid_contact && usable,revision,tool_id,pulse_s,duration,);
 if decision.stop || decision.play.is_some() {
 if let Some(entity)=self.voice.take() { commands.entity(entity).try_despawn(); }
 }
 let settings = match mode {
 HeatPlayback::Impulse=>PlaybackSettings::DESPAWN,
 HeatPlayback::ContinuousLoop=>PlaybackSettings::LOOP,
 };
 self.voice=Some(commands.spawn((AudioPlayer(handle.clone()), settings.with_volume(Volume::Linear(gain)),)).id(),);
}
'''
SYNTHETIC_ECONOMY = '''
const CATALOG: [(&str, &str); 2] = [("atem", "Atem"), ("plasma", "Plasma")];
const CONTINUOUS_STEP_S: f64 = 0.05;
root.join("balancing.toml");
let supported = match (&raw.projektil, raw.m2_pro_s) {
    (None, Some(_)) => true,
    (Some(projectile), None) => { false }
};
'''


class AudioProbeSelfTests(unittest.TestCase):
    def test_synthetic_pcm_measurement(self):
        info = pcm_info(synthetic_wav([16384, -16384, 0, 0]), "SYNTHETIC")
        self.assertEqual(info["frames"], 4)
        self.assertEqual(info["mono_peak"], 0.5)
        self.assertAlmostEqual(info["mono_rms"], math.sqrt(0.125), places=7)
        self.assertEqual(info["nonzero_mono_frames"], 2)

    def test_silent_cancelled_invalid_pcm(self):
        for wav in (synthetic_wav([0, 0]), synthetic_wav([1000, -1000], channels=2)):
            with self.assertRaisesRegex(AuditError, "Silent"):
                pcm_info(wav, "SYNTHETIC")
        with self.assertRaisesRegex(AuditError, "RIFF size"):
            pcm_info(synthetic_wav([1000, -1000])[:-1], "SYNTHETIC")
        with self.assertRaisesRegex(AuditError, "alignment"):
            pcm_info(synthetic_wav([1000, -1000], align=4), "SYNTHETIC")

    def test_byte_identity_and_tamper(self):
        source = "assets/audio/tools/atem.wav"
        wav = synthetic_wav([1000, -1000])
        entry = {"path": "audio/tools/atem.wav", "bytes": len(wav), "sha256": sha256(wav)}
        verify_asset_bytes(source, wav, wav, entry)
        with self.assertRaisesRegex(AuditError, "SHA256"):
            verify_asset_bytes(source, wav[:-1]+b"!", wav, entry)
        with self.assertRaisesRegex(AuditError, "tracked bytes"):
            verify_asset_bytes(source, wav, wav[:-1]+b"!", entry)

    def wiring_sources(self):
        # Exercise the actual production shapes with explicit in-memory
        # mutations. No assets, device, Git or compiled binary are required.
        root = Path(__file__).resolve().parents[1]
        return {name: decode_utf8(read(root / name), name) for name in SOURCES}

    def test_source_wiring_mismatch(self):
        sources = self.wiring_sources()
        result = check_wiring(*sources.values())
        self.assertEqual(result["static_source_contract"], "pass")
        self.assertEqual(result["max_tracked_heat_voice_entities"], 1)
        self.assertEqual(result["max_tracked_ignition_entities"], 1)
        for file, old, new, error in (
            (PREVIEW, "audio/tools/{}.wav", "audio/tools/wrong.wav", "identity/path"),
            (PREVIEW, ".get(&tool.id)", ".get(&other.id)", "selected tool ID"),
            (PREVIEW, "valid && tool.supported", "state.hot", "contact/receipt"),
            (PREVIEW, "state.tool_receipt |= area > 0.", "state.tool_receipt = true", "accepted local pulse"),
            (PREVIEW, "heat.confirm_local_pulse(patch.revision)", "heat.confirm_local_pulse(0)", "second cadence"),
            (PREVIEW, "step_ice.wav", "step_schnee.wav", "snow-step source"),
            (PREVIEW, "patch.frost(xz.x, xz.y)),", "0.5),", "accepted movement"),
            (FOOTSTEPS, "FootstepMaterial::Snow => snow", "FootstepMaterial::Snow => ground", "surface-dependent"),
            (FOOTSTEPS, "PlaybackSettings::DESPAWN", "PlaybackSettings::LOOP", "bounded step"),
            (FOOTSTEPS, "try_despawn()", "ignore()", "stop previous step"),
            (PREVIEW, "contact.valid(state.hot", "contact.valid(true", "contact/receipt"),
            (PREVIEW, "contact.advance(index", "contact.advance(0", "loop contact lifecycle"),
            (PREVIEW, "contact.started(", "ignore(", "loop contact lifecycle"),
            (VFX, "aim == Aim::Exposed", "aim == Aim::Free", "same exposed contact"),
            (VFX, "playing.then_some", "true.then_some", "playing loop"),
            (VFX, "old == id", "true", "matching loop"),
            (PREVIEW, "feuerzeug_ignite.wav", "feuerzeug.wav", "ignition source"),
            (PREVIEW, 'tool.id == "feuerzeug"', 'tool.id == "atem"', "lighter-only"),
            (PREVIEW, "ignition.take()", "ignition.clone()", "lighter-only"),
            (PREVIEW, "Volume::Linear(gain)", "Volume::Linear(1.0)", "lighter-only"),
            (PREVIEW, "commands.entity(old).try_despawn()", "ignore()", "lighter-only"),
            (PREVIEW, "AudioPlayer(audio.ignite.clone())", "AudioPlayer(audio.heat.clone())", "lighter-only"),
        ):
            with self.subTest(file=file, old=old):
                self.assertIn(old, sources[file])
                changed = sources.copy()
                changed[file] = changed[file].replace(old, new)
                with self.assertRaisesRegex(AuditError, error):
                    check_wiring(*changed.values())

    def test_adapter_cadence_and_lifecycle_mismatch(self):
        sources = self.wiring_sources()
        sources[ADAPTER] = SYNTHETIC_ADAPTER
        check_wiring(*sources.values())
        for old, new, error in (
            ("revision > last", "true", "only fresh local impulses"),
            ("self.cadence.observed_revision == Some(revision)", "true", "current confirmed short impulse"),
            ("mode == Some(HeatPlayback::Impulse)", "mode.is_some()", "current confirmed short impulse"),
            ("try_despawn()", "do_nothing()", "stop old voice"),
            ("ContinuousLoop=>PlaybackSettings::LOOP", "ContinuousLoop=>PlaybackSettings::DESPAWN", "single loop"),
            ("ContinuousLoop if self.voice_started", "ContinuousLoop if false", "does not retrigger"),
            ("if !new_receipt || self.global_wait_s > TIME_EPS", "if false", "no stale receipt"),
            ("if reset || !valid_contact", "if reset || true", "release/lost contact"),
        ):
            with self.subTest(old=old):
                self.assertIn(old, SYNTHETIC_ADAPTER)
                with self.assertRaisesRegex(AuditError, error):
                    sources[ADAPTER] = SYNTHETIC_ADAPTER.replace(old, new, 1)
                    check_wiring(*sources.values())

    def test_catalog_mode_and_mismatch(self):
        balancing = {"werkzeuge": {
            "atem": {"preis": 0.01, "m2_pro_s": 0.01, "reichweite_m": 0.5, "intervall_s": 1.0},
            "plasma": {"preis": 20.0, "projektil": "plasma", "reichweite_m": 2.0, "intervall_s": 1.0},
        }}
        supported, unsupported = catalog_and_balance(SYNTHETIC_ECONOMY, balancing)
        self.assertEqual([tool["id"] for tool in supported], ["atem"])
        self.assertEqual(unsupported, ["plasma"])
        with self.assertRaisesRegex(AuditError, "IDs differ"):
            catalog_and_balance(SYNTHETIC_ECONOMY, {"werkzeuge": {"atem": balancing["werkzeuge"]["atem"]}})

    def test_missing_and_escape_path(self):
        with tempfile.TemporaryDirectory(prefix="SYNTHETIC-E247-AUDIO-") as directory:
            root = Path(directory)
            with self.assertRaisesRegex(AuditError, "Missing file"):
                read(under(root, "audio/tools/atem.wav"))
            with self.assertRaisesRegex(AuditError, "Untrusted"):
                under(root, "../other.wav")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--candidate", type=Path, help="native preview worktree to audit read-only")
    source.add_argument("--self-test", action="store_true", help="in-memory source mutation and synthetic PCM tests only")
    parser.add_argument("--runtime", type=Path, help="staged asset root (default <candidate>/runtime-assets)")
    parser.add_argument("--json", action="store_true", help="detailed deterministic JSON output")
    args = parser.parse_args()
    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(AudioProbeSelfTests)
        return 0 if unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful() else 1
    try:
        candidate = args.candidate.resolve()
        runtime = (args.runtime or candidate / "runtime-assets").resolve()
        report = audit(candidate, runtime)
    except (AuditError, OSError, ValueError, KeyError) as exc:
        if args.json:
            print(json.dumps({"status": "fail", "error": str(exc)}, sort_keys=True))
        else:
            print(f"E247_AUDIO_PROBE_FAIL {exc}")
        return 1
    if args.json:
        print(json.dumps(report, indent=2, sort_keys=True))
    else:
        print("E247_AUDIO_PROBE_PASS mechanical checks only; in-game listening/mix not measured")
        print(f"{report['wav_count']} exact staged WAVs, {len(report['supported_direct_tools'])} supported direct tool cues, "
              f"{len(report['unsupported_projectile_tools'])} disabled projectile tools")
        for wav in report["wavs"]:
            role = "wired" if wav["native_wired"] else "staged-only"
            print(f"{role} {wav['runtime']} duration={wav['duration_s']:.3f}s "
                  f"peak={wav['mono_peak']:.4f} rms={wav['mono_rms']:.4f} sha256={wav['sha256']}")
        print(f"Legacy nominal overlap candidates addressed by one-voice scheduler (not actual mix measurement): "
              f"{', '.join(report['legacy_overlap_candidates_avoided_by_scheduler_contract'])}")
        print(f"Scheduled modes: {len(report['scheduled_continuous_loop_tools'])} continuous loops, "
              f"{len(report['scheduled_impulse_tools'])} impulses; one tracked heat voice plus lighter ignition")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
