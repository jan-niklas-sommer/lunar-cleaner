"""E188 offline regression tests; never touch canonical project files."""
import tempfile,unittest,sys
from pathlib import Path
from pipeline import REPO,group_plan,restore_runtime
from portable import portable
from contract import contract
from glb_manifest import digest,dependencies,read_glb
from package_glb import write_glb

class PipelineTests(unittest.TestCase):
    def test_group_recipe_full_candidates(self):
        _,models,keys,counts,placements=group_plan(REPO/'assets')
        self.assertEqual(len(keys),14);self.assertEqual(sum(counts.values()),111)
        self.assertEqual(sum(models[k]['triangles']*n for k,n in counts.items()),87722)
        self.assertEqual(counts['pine_b'],1);self.assertEqual(len(placements),111)
    def test_ktx2_mip_pixels_and_no_overwrite(self):
        root=REPO/'assets';src=root/'nature/models/pine_b.glb';before=(digest(src),dependencies(src))
        with tempfile.TemporaryDirectory(prefix='e188-test-') as d:
            out=Path(d)/'portable';glb,maps=portable(src,out,root)
            self.assertEqual(len(maps),3);self.assertTrue(contract(src,glb)['passed'])
            with self.assertRaises(ValueError):portable(src,out,root)
        self.assertEqual((digest(src),dependencies(src)),before)
    def test_reject_alpha_change_before_runtime_promotion(self):
        root=REPO/'assets';src=root/'nature/models/pine_b.glb'
        with tempfile.TemporaryDirectory(prefix='e188-bad-') as d:
            out=Path(d)/'portable';glb,_=portable(src,out,root);doc,b=read_glb(glb,True)
            mat=next(m for m in doc['materials'] if m.get('alphaMode')=='MASK');mat['alphaCutoff']=0.2
            bad=out/'bad.glb';write_glb(bad,doc,b);report=contract(src,bad)
            self.assertFalse(report['passed']);self.assertTrue(any('alpha' in s for s in report['issues']))
            dest=out/'must_not_exist.glb'
            with self.assertRaises(ValueError):restore_runtime(src,bad,dest,root,out,out/'manifest.json',out/'missing.json',['Ground'],report)
            self.assertFalse(dest.exists())
    def test_reject_shifted_anchor(self):
        root=REPO/'assets';src=root/'nature/models/pine_b.glb'
        with tempfile.TemporaryDirectory(prefix='e188-bad-anchor-') as d:
            out=Path(d)/'portable';glb,_=portable(src,out,root);doc,b=read_glb(glb,True)
            node=next(n for n in doc['nodes'] if n['name']=='Ground');node['translation']=[0.1,0.,0.]
            bad=out/'bad.glb';write_glb(bad,doc,b);report=contract(src,bad)
            self.assertFalse(report['passed']);self.assertTrue(any('Anchor' in s or 'triangle' in s for s in report['issues']))
if __name__=='__main__':unittest.main()
