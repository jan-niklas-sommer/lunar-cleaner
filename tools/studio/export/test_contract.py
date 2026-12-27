"""Standard-library unit tests and opt-in real Blender regression.
Run python -B -m unittest discover -s tools/studio/export -p test_*.py .
"""
import json
from pathlib import Path
import tempfile
import unittest
from glb_manifest import matrix, mul, read_glb, IDENT, is_anchor
from compare import compare

class ContractTests(unittest.TestCase):
    def test_matrix_composition_is_column_major(self):
        p=matrix({"translation":[1,2,3],"scale":[2,2,2]})
        c=matrix({"translation":[-1,2,-3]})
        self.assertEqual(mul(p,c)[12:15],(-1,6,-3))
        self.assertEqual(mul(p,IDENT),p)
    def test_known_contract_anchors(self):
        for n in ("Ground","Camera","Grip_R","Joint_Wheel_FL","ControlGrip_L","Seat_Helper","NozzlePivot"):
            self.assertTrue(is_anchor(n))
        self.assertFalse(is_anchor("ColoredBadge"))
    def test_truncated_header_is_rejected(self):
        with tempfile.TemporaryDirectory() as td:
            p=Path(td)/"broken.glb";p.write_bytes(b"glTF")
            with self.assertRaisesRegex(ValueError,"complete GLB"):read_glb(p)
    def test_compare_does_not_accept_missing_anchor(self):
        a={"triangle_count":1,"anchors":{"Ground":{}},"materials":[],"animations":[]}
        b={"triangle_count":1,"anchors":{},"materials":[],"animations":[]}
        with self.assertRaisesRegex(ValueError,"Anchor name"):compare(a,b)
if __name__=="__main__":
    unittest.main()