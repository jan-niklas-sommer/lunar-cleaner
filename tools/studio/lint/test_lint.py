"""Decoder and audit regression tests using small isolated malformed inputs."""
import struct
import unittest
from accessors import Decoder
from ktx2 import decode_ktx2,MAGIC
from audit import required_for,validate_transform
from glb_manifest import IDENT
from attachments import compare_anchors

class TestAccessors(unittest.TestCase):
    def test_interleaved_uv_normalized(self):
        data=struct.pack("<4H",0,65535,0xdead,0xbeef)+struct.pack("<4H",32768,0,0xca11,0xf00d)
        doc={"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":16,"byteStride":8}],
             "accessors":[{"bufferView":0,"componentType":5123,"type":"VEC2","count":2,"normalized":True}]}
        rows=Decoder(doc,data).read(0)
        self.assertEqual(rows[0],(0.,1.));self.assertAlmostEqual(rows[1][0],32768/65535);self.assertEqual(rows[1][1],0.)
    def test_sparse_override(self):
        data=bytes((1,0,0,0))+struct.pack("<2f",.2,.4)
        doc={"bufferViews":[{"buffer":0,"byteLength":1},{"buffer":0,"byteOffset":4,"byteLength":8}],
             "accessors":[{"componentType":5126,"type":"VEC2","count":3,"sparse":{"count":1,"indices":{"bufferView":0,"componentType":5121},"values":{"bufferView":1}}}]}
        rows=Decoder(doc,data).read(0);self.assertEqual(rows[0],(0,0));self.assertAlmostEqual(rows[1][0],.2);self.assertEqual(rows[2],(0,0))
    def test_outside_buffer_rejected(self):
        doc={"bufferViews":[{"buffer":0,"byteLength":4}],
             "accessors":[{"bufferView":0,"componentType":5126,"type":"VEC3","count":1}]}
        with self.assertRaisesRegex(ValueError,"beyond"):Decoder(doc,b"1234").read(0)
    def test_negative_index_has_no_wraparound(self):
        with self.assertRaisesRegex(ValueError,"outside"):Decoder({"accessors":[{}]},b"").read(-1)
    def test_ktx_short_is_not_a_valid_texture(self):
        with self.assertRaisesRegex(ValueError,"header"):decode_ktx2(MAGIC)
    def test_attachment_profiles(self):
        self.assertIn("Grip_R",required_for("models/early/feuerzeug.glb"))
        self.assertIn("Seat_Driver",required_for("models/transport/g_klasse_lod.glb"))
        self.assertIn("Ground",required_for("nature/models/birch_a.glb"))
        self.assertNotIn("Ground",required_for("models/player/host_seated.glb"))
    def test_singular_attachment_transform_rejected(self):
        vals=list(IDENT);vals[0]=0
        with self.assertRaisesRegex(ValueError,"Singular"):validate_transform({},vals)
    def test_attachment_comparison_detects_moved_pivot(self):
        a={"anchors":{"Seat_Driver":[{"path":"Ground/Seat_Driver","local_matrix":list(IDENT),"world_matrix":list(IDENT)}]}}
        import copy
        b=copy.deepcopy(a)
        b["anchors"]["Seat_Driver"][0]["world_matrix"][12]=.1
        self.assertEqual(len(compare_anchors(a,b)),1)
        self.assertEqual(compare_anchors(a,a),[])
if __name__=="__main__":unittest.main()