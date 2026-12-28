"""Run python -B tools/tool_vfx/bake.py with Pillow 13.0.0 (WebP enabled).

The PNG is transport storage, not a texture atlas for bilinear sampling.
Each 128-square cell stacks eight left-aligned mip images of a single frame.
Decode into array layers before filtering. The WebP shows the decoded bases.
"""
from pathlib import Path
import re

from PIL import Image, ImageDraw, ImageFont, ImageMath, PngImagePlugin

import e260
import e261
import e262

ROOT = Path(__file__).resolve().parents[2]
PNG = ROOT / "assets/tool_vfx/frames.png"
WEBP = ROOT / "docs/abnahme/tool_vfx/loops.webp"
FRAMES = 12

# Match the display order independently of local balancing file reordering.
source = (ROOT / "src/forest_planet/preview_economy.rs").read_text(encoding="utf-8")
catalog = source.split("const CATALOG:", 1)[1].split("];", 1)[0]
rows = re.findall(r'\("([a-z_]+)",\s*"([^"]+)"\)', catalog)
rows.append(("lava_splash", "Lava · Kontakt"))
painters = [e260] * 4 + [e261] * 5 + [e262] * 6


def linear(x):
    return x/12.92 if x <= .04045 else ((x+.055)/1.055)**2.4


def srgb(x):
    return round(255*(12.92*x if x <= .0031308 else 1.055*x**(1/2.4)-.055))


DECODE = [linear(i/255) for i in range(256)]
ENCODE = bytes(srgb(i/65535) for i in range(65536))


def pyramid(frame):
    # Filter premultiplied linear radiance. Keep the unquantized float planes
    # until the very last mip, so even tiny sparks contribute to the average.
    *rgb, alpha = frame.split()
    a = alpha.convert("F")
    planes = [ImageMath.lambda_eval(lambda s: s["c"]*s["a"],
                                    c=c.point(DECODE, "F"), a=a) for c in rgb]
    while a.width > 1:
        size = a.width//2, max(1, a.height//2)
        a = a.resize(size, Image.Resampling.BOX)
        planes = [c.resize(size, Image.Resampling.BOX) for c in planes]
        opacity = a.get_flattened_data()

        def encode(channel):
            stream = bytes(ENCODE[min(65535, round(65535*v/w))] if w >= .5 else 0
                           for v, w in zip(channel.get_flattened_data(), opacity))
            return Image.frombytes("L", size, stream)

        yield Image.merge("RGBA", [encode(c) for c in planes] +
                          [a.point(lambda v: v+.5).convert("L")])


def preview(atlas, k):
    canvas = Image.new("RGB", (3*344, 5*138), "#182637")
    draw = ImageDraw.Draw(canvas)
    font = ImageFont.truetype(ROOT / "assets/fonts/FiraSans-Regular.ttf", 17)
    for i, (_, label) in enumerate(rows):
        x, y = (i % 3)*344, (i // 3)*138
        draw.text((x+14, y+10), label, font=font, fill="#ecf1f5")
        frame = atlas.crop((128*k, 128*i, 128*k+128, 128*i+64))
        for j, bg in enumerate(("#ddeaf0", "#34455d")):
            left = x+12+162*j
            draw.rounded_rectangle((left, y+39, left+156, y+128), 9, fill=bg)
            canvas.paste(frame, (left+14, y+52), frame)
    return canvas


def main():
    atlas = Image.new("RGBA", (128*FRAMES, 128*len(rows)))
    for i, ((key, _), painter) in enumerate(zip(rows, painters, strict=True)):
        bases = set()
        for k in range(FRAMES):
            original = painter.render(key, k/FRAMES)
            assert original.size == (256, 128) and original.mode == "RGBA"
            y = 128*i
            for n, mip in enumerate(pyramid(original)):
                if n == 0:
                    # Clear subpixel halo residue at the tile boundary.
                    edge = ImageDraw.Draw(mip)
                    edge.rectangle((0, 0, 127, 63), outline=(0, 0, 0, 0))
                    x0, y0, x1, y1 = mip.getbbox()
                    assert x0 and y0 and x1 < 128 and y1 < 64, (key, k)
                    bases.add(mip.tobytes())
                atlas.paste(mip, (128*k, y))
                y += mip.height
            assert y == (i+1)*128
        assert len(bases) == FRAMES, (key, len(bases))
    PNG.parent.mkdir(parents=True, exist_ok=True)
    WEBP.parent.mkdir(parents=True, exist_ok=True)
    info = PngImagePlugin.PngInfo()
    info.add(b"sRGB", b"\0")
    atlas.save(PNG, pnginfo=info)
    with Image.open(PNG) as packed:
        assert packed.size == (1536, 1920) and packed.tobytes() == atlas.tobytes()
        frames = [preview(packed, k) for k in range(FRAMES)]
    frames[0].save(WEBP, save_all=True, append_images=frames[1:], loop=0,
                   duration=85, lossless=True)
    with Image.open(WEBP) as animation:
        assert animation.n_frames == FRAMES
    print(f"{len(rows)} rows, {FRAMES} unique frames per row, eight levels per frame")


if __name__ == "__main__":
    main()
