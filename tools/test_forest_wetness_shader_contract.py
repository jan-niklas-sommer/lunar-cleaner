"""Source-level CPU/WESL wet-atlas contract checks (no Shader/GPU execution)."""
from pathlib import Path
import re
import struct
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[1]


def compact(path):
    return re.sub(r"\s+", "", re.sub(r"//[^\n]*", "", path.read_text(encoding="utf-8")))


def f32(value):
    return struct.unpack("<f", struct.pack("<f", value))[0]


def cell_at_uv(uv, resolution):
    # Model the shader's f32 wet_grid and wet_grid_cell at chart boundaries.
    grid = f32(f32(f32(f32(uv) + 1.0) * 0.5) * resolution)
    return min(int(grid), resolution - 1)


class WetnessShaderContract(unittest.TestCase):
    def setUp(self):
        self.cpu = compact(ROOT / "src/forest_planet/global_wetness.rs")
        self.shader = compact(ROOT / "assets/forest_preview/global_melt_wetness.wesl")
        self.sizes = tomllib.loads((ROOT / "assets/balancing.toml").read_text(
            encoding="utf-8"))["waldplanet_sizes"]
        cpu_edge = re.search(r"MAX_ATLAS_FACE_RESOLUTION:u32=(\d+)\*\(u16::MAXasu32\+1\);", self.cpu)
        shader_max = re.search(r"wet_header\.x>(\d+)u", self.shader)
        self.assertIsNotNone(cpu_edge)
        self.assertIsNotNone(shader_max)
        self.edge = int(cpu_edge.group(1))
        self.cpu_max = self.edge * (1 << 16)
        self.shader_max = int(shader_max.group(1))

    def test_selected_profiles_and_first_invalid_header(self):
        self.assertEqual(1 << self.shader_max, self.cpu_max)
        for size in ("small", "medium", "large"):
            resolution = self.sizes[size]["face_resolution"]
            log2 = resolution.bit_length() - 1
            self.assertEqual(1 << log2, resolution)
            self.assertLessEqual(log2, self.shader_max)
        for log2 in (17, 18, 20):
            self.assertLessEqual(log2, self.shader_max)
        self.assertGreater(21, self.shader_max)

    def test_shader_guards_before_shift_and_atlas_lookup(self):
        shader = self.shader.split("fnmelt_wet_optics(", 1)[1]
        early_guard = ("ifwet_header.y==0u||wet_header.y>64u||wet_header.z==0u||"
                       "wet_header.z>16u||wet_header.x>" + str(self.shader_max) +
                       "u||wet_header.w!=0u||span>=0.25{returnMeltWetOptics(0.0,0.0);}")
        shift = "letresolution=1u<<wet_header.x;"
        shape_guard = "ifwet_header.z!=min(16u,resolution){returnMeltWetOptics(0.0,0.0);}"
        self.assertLess(shader.index(early_guard), shader.index(shift))
        self.assertLess(shader.index(shift), shader.index(shape_guard))
        self.assertLess(shader.index(shape_guard), shader.index("letwet=wet_cell("))
        self.assertIn("resolution.min(16)", self.cpu)
        self.assertIn("u32::from(bytes[2])!=edge||bytes[3]!=0", self.cpu)

    def test_packed_maximum_tile_and_clamped_chart_cells(self):
        # Assert the real byte packing/unpacking expressions; test their
        # arithmetic independently rather than claiming to execute WESL.
        self.assertIn("put(&mutbytes,0,row,[face,xb[0],xb[1],yb[0]])", self.cpu)
        self.assertIn("put(&mutbytes,1,row,[yb[1],0,0,0])", self.cpu)
        self.assertIn("assert_eq!(&atlas[..4],&[20,1,16,0])", self.cpu)
        self.assertIn("assert_eq!(&atlas[row..row+8],&[5,255,255,255,255,0,0,0])", self.cpu)
        self.assertIn("vec3<u32>(a.x,a.y+256u*a.z,a.w+256u*b.x)", self.shader)
        self.assertIn("vec2<u32>(v.x+256u*v.y,v.z+256u*v.w)", self.shader)
        self.assertIn("letlocal=cell%vec2<u32>(edge);letindex=local.y*edge+local.x;", self.shader)
        self.assertIn("min(vec2<u32>(floor(grid)),vec2<u32>(resolution-1u))", self.shader)
        self.assertIn("clamp((uv+vec2<f32>(1.0))*0.5,vec2<f32>(0.0),vec2<f32>(1.0))*f32(resolution)", self.shader)
        for log2 in (17, 18, 20):
            resolution = 1 << log2
            tile_max = resolution // self.edge - 1
            self.assertLessEqual(tile_max, 65535)
            x, y = struct.pack("<HH", tile_max, tile_max)[:2], struct.pack("<HH", tile_max, tile_max)[2:]
            self.assertEqual(x[0] + 256*x[1], tile_max)
            self.assertEqual(y[0] + 256*y[1], tile_max)
            self.assertEqual(cell_at_uv(-1.0, resolution), 0)
            self.assertEqual(cell_at_uv(1.0, resolution), resolution - 1)
            for cell in (0, 1, resolution - 2, resolution - 1):
                self.assertEqual(cell_at_uv(2.0*(cell+0.5)/resolution-1.0, resolution), cell)
            self.assertEqual((resolution-1)//self.edge, tile_max)
            self.assertEqual((resolution-1)%self.edge, self.edge-1)
        self.assertEqual((1 << 20)//self.edge-1, 65535)
        self.assertGreater((1 << 21)//self.edge-1, 65535)


if __name__ == "__main__":
    unittest.main()
