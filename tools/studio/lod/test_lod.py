"""Pure model-payload and gate tests, independent of production game."""
import copy,json,tempfile,unittest
from pathlib import Path
from generate import admit,material_contract,read_glb,ious,IDENT
from package_glb import install_primitive,compact,mesh_bytes,write_glb
from PIL import Image,ImageDraw

class TestLod(unittest.TestCase):
    def tri(self):
        return {"pos":[(0,0,0),(1,0,0),(0,1,0)],"normal":[(0,0,1)]*3,"ids":[0,1,2]}
    def test_lossless_repack_drops_unused_buffers(self):
        d={"asset":{"version":"2.0"},"buffers":[{"byteLength":0}],"bufferViews":[],"accessors":[],
           "nodes":[{"name":"Ground","mesh":0}],"scenes":[{"nodes":[0]}],"meshes":[{"primitives":[{}]}]}
        b=bytearray();install_primitive(d,b,0,0,self.tri());initial=mesh_bytes(d)
        install_primitive(d,b,0,0,self.tri())
        compacted,raw=compact(d,b)
        self.assertEqual(mesh_bytes(compacted),initial)
        self.assertLess(len(raw),len(b))
        self.assertEqual(len(compacted["accessors"]),3)
        self.assertEqual(compacted["nodes"],d["nodes"])
        material=compacted["accessors"][compacted["meshes"][0]["primitives"][0]["indices"]]
        self.assertEqual(material["componentType"],5123)
        with tempfile.TemporaryDirectory() as temp:
            path=Path(temp)/"asset.glb";write_glb(path,compacted,raw)
            self.assertEqual(read_glb(path,True)[0],compacted)
    def test_bad_projection_shape_rejected(self):
        a=Image.new("1",(32,32));b=Image.new("1",(32,32))
        ImageDraw.Draw(a).rectangle((4,4,26,26),fill=1)
        ImageDraw.Draw(b).rectangle((4,4,15,26),fill=1)
        self.assertLess(ious([a],[b])[0],0.7)
    def test_contact_and_uv_gates_separate(self):
        base=self.tri();base["ids"]*=2
        variant=self.tri();variant["metrics"]={"max_surface_m":0.001,"uv_seam_missing":1,"uv_p95":0.0}
        level={"max_surface_m":.01,"max_uv_p95":.005}
        self.assertEqual(admit(variant,base,IDENT,level,([0,0,0],[1,1,0])),"Removed UV seam")
        variant["metrics"]["uv_seam_missing"]=0
        self.assertIsNone(admit(variant,base,IDENT,level,([0,0,0],[1,1,0])))
        variant["pos"][0]=(.01,0,0)
        self.assertEqual(admit(variant,base,IDENT,level,([0,0,0],[1,1,0])),"Contact vertices moved or removed")
if __name__=="__main__":unittest.main()