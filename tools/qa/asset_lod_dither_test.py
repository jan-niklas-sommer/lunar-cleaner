#!/usr/bin/env python3
"""Check PINNED Bevy 4x4 crossfade coverage. Native inputs are real binary draw masks, not RGB screenshots."""
import argparse
import json
import re
import sys
import unittest
from pathlib import Path

# Actual bytes, x fastest, unpacked from bevy_pbr 0.20.1 pbr_functions.wesl.
ROW_WORDS = (0x0A020800, 0x060E040C, 0x09010B03, 0x050D070F)
RANK = tuple((w >> (8*x)) & 255 for w in ROW_WORDS for x in range(4))


def check_engine(crate):
    """Fail closed on different cutoff/coordinate/rounding behavior."""
    pkg = (crate / "Cargo.toml").read_text(encoding="utf-8")
    if not re.search(r'(?ms)^\[package\]\s*\n(?:(?!^\[).)*?^version\s*=\s*"0\.20\.1"\s*$', pkg):
        raise ValueError("expected bevy_pbr 0.20.1")
    def compact(name):
        return "".join(re.sub(r"//[^\n]*", "", (crate / "src/render" / name).read_text(encoding="utf-8")).split())
    frag, vert = compact("pbr_functions.wesl"), compact("mesh_functions.wesl")
    words = re.search(r'constDITHER_THRESHOLD_MAP:vec4<u32>=vec4\(([^)]+)\);', frag)
    if not words or tuple(int(x, 16) for x in words.group(1).split(",") if x) != ROW_WORDS:
        raise ValueError("different threshold map")
    for clause in ("floor(frag_coord.xy))%4u", "(DITHER_THRESHOLD_MAP[coords.y]>>(coords.x*8))&0xff",
                   "dither<=-16||dither>=16", "dither>=0&&dither+threshold>=16",
                   "dither<0&&1+dither+threshold<=0"):
        if clause not in frag:
            raise ValueError("unrecognized fragment rule: " + clause)
    for clause in ("select(-16,0,camera_distance>=lod_range.z)",
                   "round((camera_distance-bounds.x)/(bounds.y-bounds.x)*16.0)",
                   "offset+clamp(level,0,16)"):
        if clause not in vert:
            raise ValueError("unrecognized vertex rule: " + clause)


def inspect(size, images, phase, origin=(0, 0)):
    """Each image has identical extent and consists of 0/255 samples; caller supplies independent captures."""
    w, h = size
    if w < 1 or h < 1 or len(images) != 4 or not 0 <= phase <= 16:
        raise ValueError("expected four equal masks and a phase 0..16")
    if any(len(i) != w*h or not set(i).issubset({0, 255}) for i in images):
        raise ValueError("need 8-bit binary draw masks (0 or 255), without AA/tonemapping")
    ox, oy = origin
    counts = dict(shared=0, holes=0, duplicate=0, wrong_old=0, wrong_new=0)
    rank_bits = 0
    for p, (a, b, out, inc) in enumerate(zip(*images)):
        x, y = p % w + ox, p // w + oy
        rank = RANK[(y & 3)*4 + (x & 3)]
        if a and b:
            counts["shared"] += 1
            rank_bits |= 1 << rank
            counts["holes"] += not (out or inc)
            counts["duplicate"] += bool(out and inc)
        counts["wrong_old"] += out != (a if rank < 16-phase else 0)
        counts["wrong_new"] += inc != (b if rank >= 16-phase else 0)
    if rank_bits != 0xffff:
        raise ValueError("not enough shared silhouette to exercise all 16 ranks; capture a larger/nearer asset")
    return counts


def load(paths):
    from PIL import Image
    imgs, target = [], None
    for p in paths:
        with Image.open(p) as im:
            if im.format != "PNG" or im.mode not in ("1", "L") or im.size != (target or im.size):
                raise ValueError("need equal-size masks: grayscale8/1-bit lossless PNG, 255 = foreground")
            if im.width * im.height > 8_500_000:
                raise ValueError("crop all four images to same asset ROI; pass its original raster origin")
            target = im.size
            imgs.append(im.convert("L").tobytes())
    return target, imgs


class CheckerTests(unittest.TestCase):
    def test_pinned_midpoint_oracle_and_endpoints(self):
        full, zero = bytes([255])*16, bytes(16)
        # Native half-phase is the checkerboard, not 50% uniform alpha.
        half = bytes([255,0,255,0,0,255,0,255,255,0,255,0,0,255,0,255])
        other = bytes(255-v for v in half)
        for k, old, new in [(0,full,zero),(8,half,other),(16,zero,full)]:
            c = inspect((4,4),(full,full,old,new),k)
            self.assertEqual((c["holes"],c["duplicate"],c["wrong_old"],c["wrong_new"]),(0,0,0,0))
        c = inspect((4,4),(full,full,half,half),8)
        self.assertEqual((c["holes"],c["duplicate"],c["wrong_new"]),(8,8,16))
        c = inspect((4,4),(full,full,half,other),8,origin=(1,0))
        self.assertEqual((c["wrong_old"],c["wrong_new"]),(16,16))

    def test_not_fooled_by_empty_or_rgb_like_masks(self):
        full, zero = bytes([255])*16, bytes(16)
        for bad in [zero,bytes([128])*16]:
            with self.assertRaises(ValueError):
                inspect((4,4),(full,bad,full,zero),0)

    def test_different_silhouettes_not_false_holes(self):
        full=bytes([255])*32
        new=bytes([255])*16+bytes(16)
        c=inspect((4,8),(full,new,bytes(32),new),16)
        self.assertEqual((c["shared"],c["holes"],c["wrong_new"]),(16,0,0))


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--engine", type=Path, help="check the installed bevy_pbr-0.20.1 crate shader rules")
    p.add_argument("--masks", nargs=4, type=Path, metavar=("OLD_FULL","NEW_FULL","OLD_FRAME","NEW_FRAME"))
    p.add_argument("--phase", type=int, help="actual outgoing shader level 0..16 (not elapsed fraction)")
    p.add_argument("--origin", nargs=2, type=int, default=(0,0), metavar=("X","Y"))
    args=p.parse_args()
    if args.masks and args.phase is None:
        p.error("--masks requires --phase")
    if not args.masks and (args.phase is not None or args.origin not in ((0,0),[0,0])):
        p.error("--phase/--origin require --masks")
    if args.engine:
        check_engine(args.engine)
        print("Pinned Bevy shader rules matched (source check only).")
    if not args.masks:
        return int(not unittest.TextTestRunner().run(unittest.defaultTestLoader.loadTestsFromTestCase(CheckerTests)).wasSuccessful())
    size, imgs = load(args.masks)
    result=inspect(size, imgs, args.phase, args.origin)
    print(json.dumps(result,sort_keys=True))
    return int(any(result[k] for k in ("holes","duplicate","wrong_old","wrong_new")))


if __name__=="__main__":
    try:
        sys.exit(main())
    except (ValueError,OSError,ImportError) as e:
        print("input/check error:",e,file=sys.stderr)
        sys.exit(2)
