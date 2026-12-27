"""E33: exercise the *shipping* menu; Windows, CPython + Pillow. No global input.
Run from the worktree: python docs/abnahme/E33-native.py <built exe> <NEW output dir> 1280x720
The preexisting game screenshot hook records its own framebuffer. No mocked UI, post-scaled evidence PNGs, or screenshots of other programs.
"""

import argparse
import ctypes as C
import hashlib
import itertools
import json
import os
import shutil
import subprocess
import tempfile
import time
from ctypes import wintypes as W
from pathlib import Path

from PIL import Image


def sha(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def close_rgb(actual, target):
    return max(abs(a - b) for a, b in zip(actual, target)) <= 2


def vertical_runs(im, x, rgb, n=16):
    result = []
    begin = None
    for y in range(im.height):
        pix = im.getpixel((x, y))
        match = close_rgb(pix, rgb) or (rgb == normal and close_rgb(pix, (46, 89, 102)))
        if match and begin is None:
            begin = y
        if not match and begin is not None:
            if y - begin >= n:
                result.append((begin, y - 1))
            begin = None
    return result


def field_content(im, y):
    # Count distinct high-luminance letter columns beyond the empty field/caret.
    return sum(
        any(min(im.getpixel((x, k))) > 146 for k in range(y - 13, y + 15))
        for x in range(60, 200)
    )


def is_ring(im, xy, color):
    x, y = xy
    return any(
        close_rgb(im.getpixel((j, k)), color)
        for j in range(x - 2, x + 3)
        for k in range(y - 3, y + 4)
    )


def mid(pair):
    return sum(pair) // 2


warm = (255, 176, 87)
normal = (27, 51, 64)
field = (9, 20, 31)
disabled = (24, 34, 41)
error = (48, 20, 23)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("exe", type=Path)
    ap.add_argument("out", type=Path)
    ap.add_argument("size", choices=("1280x720", "2560x1080"))
    ap.add_argument(
        "--focus-only",
        action="store_true",
        help="Short targeted regression of the invalid input focus ring",
    )
    args = ap.parse_args()
    root = Path(__file__).resolve().parents[2]
    exe = args.exe.resolve(strict=True)
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    width, height = map(int, args.size.split("x"))
    u = C.WinDLL("user32", use_last_error=True)
    cb_t = C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    u.EnumWindows.argtypes = (cb_t, W.LPARAM)
    u.GetWindowThreadProcessId.argtypes = (W.HWND, C.POINTER(W.DWORD))
    u.GetClientRect.argtypes = (W.HWND, C.POINTER(W.RECT))
    u.IsWindowVisible.argtypes = (W.HWND,)
    u.PostMessageW.argtypes = (W.HWND, W.UINT, W.WPARAM, W.LPARAM)
    u.MapVirtualKeyW.argtypes = (W.UINT, W.UINT)
    # Client coordinates in the same DPI context as the child window.
    try:
        u.SetThreadDpiAwarenessContext(C.c_void_p(-1))
    except (AttributeError, OSError):
        pass
    report = {
        "build_sha256": sha(exe),
        "size": args.size,
        "actions": [],
        "checks": {},
        "images": {},
    }

    def check(k, b):
        report["checks"][k] = bool(b)
        if not b:
            raise RuntimeError(k)

    with tempfile.TemporaryDirectory(prefix="eisplanet-e33-") as tmp:
        tmp = Path(tmp)
        profile = tmp / "profile"
        profile.mkdir()
        seq = tmp / "frames"
        seq.mkdir()
        final = tmp / "final.png"
        env = {k: v for k, v in os.environ.items() if not k.startswith("EISPLANET_")}
        env.update(
            __COMPAT_LAYER="DPIUNAWARE",  # private child; no Windows/display setting changes
            LOCALAPPDATA=str(profile),
            EISPLANET_REVIEW_CASE="e33-native-manual",
            EISPLANET_REVIEW_PNG=str(final),
            EISPLANET_REVIEW_SEQUENCE=str(seq),
            EISPLANET_REVIEW_SIZE=args.size,
            EISPLANET_REVIEW_FRAMES="450" if args.focus_only else "1500",
            VK_LOADER_LAYERS_DISABLE="~implicit~",
        )
        with open(tmp / "log", "wb") as stream:
            proc = subprocess.Popen(
                [str(exe)],
                cwd=root,
                env=env,
                stdout=stream,
                stderr=subprocess.STDOUT,
                creationflags=subprocess.CREATE_NO_WINDOW,
            )
            try:

                def windows():
                    matches = []

                    @cb_t
                    def cb(h, _):
                        owner = W.DWORD()
                        r = W.RECT()
                        u.GetWindowThreadProcessId(h, C.byref(owner))
                        u.GetClientRect(h, C.byref(r))
                        if owner.value == proc.pid and (
                            r.right - r.left,
                            r.bottom - r.top,
                        ) == (width, height):
                            matches.append(h)
                        return True

                    u.EnumWindows(cb, 0)
                    return matches

                def nextframe(after=0, gap=0):
                    end = time.monotonic() + 26
                    while time.monotonic() < end:
                        files = sorted(seq.glob("frame-*.png"), reverse=True)
                        for p in files[:3]:
                            num = int(p.stem.split("-")[1])
                            if num <= after + gap:
                                break
                            try:
                                with Image.open(p) as src:
                                    pic = src.convert("RGB")
                            except (OSError, ValueError):
                                continue
                            if pic.size != (width, height):
                                raise RuntimeError(
                                    "Incorrect physical framebuffer dimensions "
                                    + str(pic.size)
                                )
                            return num, pic, p
                        if proc.poll() is not None:
                            raise RuntimeError(
                                "Early game exit " + str(proc.returncode)
                            )
                        time.sleep(0.045)
                    raise TimeoutError("No complete fresh game frames")

                f, im, _ = nextframe(0, 55)
                handles = windows()
                if len(handles) != 1:
                    raise RuntimeError(
                        "Expected one size-matched child HWND, found "
                        + str(len(handles))
                    )
                h = handles[0]

                def post(m, w, l):
                    owner = W.DWORD()
                    u.GetWindowThreadProcessId(h, C.byref(owner))
                    if owner.value != proc.pid:
                        raise RuntimeError("Not the review process")
                    if not u.PostMessageW(h, m, w, l):
                        raise OSError(C.get_last_error(), "PostMessage failed")

                def click(x, y):
                    if not (0 <= x < width and 0 <= y < height):
                        raise ValueError((x, y))
                    report["actions"].append(["click", x, y])
                    lp = (y << 16) | x
                    post(0x200, 0, lp)
                    time.sleep(0.12)
                    post(0x201, 1, lp)
                    time.sleep(0.12)
                    post(0x202, 0, lp)

                def key(vk):
                    report["actions"].append(["key", hex(vk)])
                    scan = u.MapVirtualKeyW(vk, 0)
                    post(0x100, vk, 1 | (scan << 16))
                    time.sleep(0.065)
                    post(0x101, vk, 1 | (scan << 16) | 0xC0000000)
                    time.sleep(0.035)

                def snap(name, gap=14):
                    nonlocal f
                    newest = sorted(seq.glob("frame-*.png"), reverse=True)
                    after = max(f, int(newest[0].stem.split("-")[1]) if newest else 0)
                    f, im, src = nextframe(after, gap)
                    dst = out / (name + ".png")
                    shutil.copyfile(src, dst)
                    report["images"][name] = {"frame": f, "sha256": sha(dst)}
                    return im

                # Locate native controls by their actual rendered fill. Use an
                # interior scanline just inside the card, away from German labels.
                x = 50
                bands = vertical_runs(im, x, normal, 32)
                if len(bands) < 3:
                    raise RuntimeError("No home host/join/options hitboxes")
                join_y, opt_y = mid(bands[-2]), mid(bands[-1])
                click(270, join_y)
                im = snap("01-pointer-join")
                fs = vertical_runs(im, x, field, 28)
                ds = vertical_runs(im, x, disabled, 25)
                check(
                    "join_opens_two_fields_and_disabled_action",
                    len(fs) == 2 and len(ds) == 1,
                )
                check("address_visible_focus", is_ring(im, (160, fs[0][0] - 2), warm))
                code_y = mid(fs[1])
                disable_y = mid(ds[0])
                key(9)
                im = snap("02-tab-code")
                check("tab_moves_ring_to_code", is_ring(im, (160, fs[1][0] - 2), warm))
                for vk in [65, 66, 67, 68]:
                    key(vk)
                im = snap("02b-invalid-focus")
                # The error border/fill must stay red; the independent focus
                # indicator sits *outside* the field. Read pixels, not ECS intent.
                top = fs[1][0]
                outline = [im.getpixel((160, y)) for y in range(top - 11, top - 3)]
                report["observations"] = {"invalid_field_outer_rgb": outline}
                check(
                    "incomplete_input_stays_red",
                    close_rgb(im.getpixel((80, code_y + 18)), error),
                )
                # Both the amber keyboard accent and ice-blue accessibility accent
                # are part of the production theme. Neither occurs on the empty panel.
                check(
                    "invalid_field_has_distinct_focus_outline",
                    any(
                        close_rgb(p, warm) or close_rgb(p, (128, 219, 245))
                        for p in outline
                    ),
                )
                if args.focus_only:
                    proc.wait(timeout=45)
                    check("native_exit_zero", proc.returncode == 0 and final.is_file())
                    lines = (
                        (tmp / "log")
                        .read_text(encoding="utf-8", errors="replace")
                        .splitlines()
                    )
                    report["final_focus"] = [
                        s for s in lines if "case=e33-native-manual frames=" in s
                    ][-1:]
                    check(
                        "logical_focus_is_invalid_field",
                        bool(report["final_focus"])
                        and 'Some("field:Code")' in report["final_focus"][0],
                    )
                    return
                for vk in [69, 70, 71, 72]:
                    key(vk)
                im = snap("03-field-text")
                check("typed_marker_visible", field_content(im, code_y) > 18)
                click(270, disable_y)
                im = snap("04-disabled-click")
                check(
                    "disabled_click_stays_in_form",
                    len(vertical_runs(im, x, disabled, 25)) == 1
                    and field_content(im, code_y) > 18,
                )
                # A disabled click must not strand the subsequent Tab outside the modal.
                key(9)
                im = snap("05-after-disabled-tab")
                back_y = disable_y + 56
                check(
                    "tab_after_disabled_does_not_escape",
                    is_ring(im, (48, back_y), warm) or is_ring(im, (47, back_y), warm),
                )
                click(150, code_y)
                im = snap("05b-pointer-code")
                check("pointer_focus_ring", is_ring(im, (160, fs[1][0] - 2), warm))
                key(9)
                im = snap("06-back-ring")
                back_y = disable_y + 56
                check(
                    "tab_skips_disabled_and_reaches_back",
                    is_ring(im, (48, back_y), warm) or is_ring(im, (47, back_y), warm),
                )
                key(13)
                im = snap("07-keyboard-back")
                bands = vertical_runs(im, x, normal, 32)
                check("keyboard_back_restores_home", len(bands) >= 3)
                click(100, opt_y)
                im = snap("08-options-modal")
                check("modal_replaces_home", len(vertical_runs(im, x, normal, 32)) < 3)
                # At 720p x=50 is outside the centered panel, at Ultrawide the
                # whole dock is. Test the old Join hitbox at x=50, not a setting.
                click(50, join_y)
                im = snap("09-no-bleed")
                check(
                    "covered_join_did_not_open",
                    len(vertical_runs(im, x, field, 28)) != 2
                    and len(vertical_runs(im, x, normal, 32)) < 3,
                )
                key(0x1B)
                im = snap("10-escape-restore")
                bands = vertical_runs(im, x, normal, 32)
                check("escape_restores_home", len(bands) >= 3)
                # Real pointer Back, independent of the preceding keyboard path.
                click(270, join_y)
                im = snap("11-reopen")
                check("typed_marker_survives_back", field_content(im, code_y) > 18)
                click(82, back_y)
                im = snap("12-pointer-back")
                check(
                    "pointer_back_restores_home",
                    len(vertical_runs(im, x, normal, 32)) >= 3,
                )
                # Allow opt-in game hook to terminate itself on its bounded target.
                # Brief moving record of genuine framebuffer progression; not a rebuilt UI.
                series = []
                times = []
                for p in sorted(seq.glob("frame-*.png")):
                    n = int(p.stem.split("-")[1])
                    if not (48 <= n <= f) or n % 16:
                        continue
                    with Image.open(p) as src:
                        reduced = src.convert("RGB")
                        reduced.thumbnail((640, 360))
                        series.append(reduced)
                    times.append(p.stat().st_mtime)
                if len(series) > 1:
                    delays = [
                        max(35, min(1000, int(1000 * (b - a))))
                        for a, b in itertools.pairwise(times)
                    ] + [400]
                    series[0].save(
                        out / "route.webp",
                        format="WEBP",
                        save_all=True,
                        append_images=series[1:],
                        duration=delays,
                        method=2,
                        quality=77,
                        loop=0,
                    )
                proc.wait(timeout=100)
                check("native_exit_zero", proc.returncode == 0 and final.is_file())
                lines = (
                    (tmp / "log")
                    .read_text(encoding="utf-8", errors="replace")
                    .splitlines()
                )
                report["final_focus"] = [
                    s for s in lines if "case=e33-native-manual frames=" in s
                ][-1:]
                check(
                    "logical_focus_restored",
                    bool(report["final_focus"])
                    and 'Some("menu:OpenJoin")' in report["final_focus"][0],
                )
            except Exception as e:
                report["failure"] = str(e)
                if proc.poll() is None:
                    proc.terminate()
                    proc.wait(timeout=10)
                last = sorted(seq.glob("frame-*.png"))
                if last:
                    try:
                        with Image.open(last[-1]) as im:
                            im.load()
                            im.save(out / "failure.png")
                    except OSError:
                        pass
                raise
            finally:
                # Evidence deliberately retains no local profile, networking
                # information, or other application screenshots.
                (out / "report.json").write_text(
                    json.dumps(report, indent=2) + "\n", encoding="utf-8"
                )


if __name__ == "__main__":
    main()
