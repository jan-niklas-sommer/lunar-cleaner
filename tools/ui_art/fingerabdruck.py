"""FNV-1a und sichtbare Pixel je PNG, passend zu den Pruefwerten in global_map_ui.rs."""
import struct, sys, zlib
for f in sys.argv[1:]:
    b = open(f, "rb").read(); w, h, tiefe, art, _, _, lace = struct.unpack(">IIBBBBB", b[16:29])
    assert (tiefe, art, lace) == (8, 6, 0), f
    i, z = 8, b""
    while i < len(b):
        n = struct.unpack(">I", b[i:i + 4])[0]
        if b[i + 4:i + 8] == b"IDAT": z += b[i + 8:i + 8 + n]
        i += 12 + n
    d, out, v, s = zlib.decompress(z), bytearray(), bytearray(w * 4), w * 4
    for y in range(h):
        t, r = d[y * (s + 1)], bytearray(d[y * (s + 1) + 1:(y + 1) * (s + 1)])
        for x in range(s):
            a, o, c = (r[x - 4] if x > 3 else 0), v[x], (v[x - 4] if x > 3 else 0)
            p = a + o - c; q = min((abs(p - a), 0, a), (abs(p - o), 1, o), (abs(p - c), 2, c))[2]
            r[x] = (r[x] + (0, a, o, (a + o) // 2, q)[t]) & 255
        out += r; v = r
    k = 0xcbf29ce484222325
    for e in out: k = ((k ^ e) * 0x100000001b3) % 2**64
    print(f"{f.split('/')[-1]}: {w}x{h} {k:#x} sichtbar {sum(1 for j in range(3, len(out), 4) if out[j])}")
