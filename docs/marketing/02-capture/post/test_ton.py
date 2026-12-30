"""Synthetic DSP regression tests, no gameplay or external recordings."""
import unittest
import numpy as np
from sound import level, SR


class Volume(unittest.TestCase):
    def test_silence(self):
        for n in (1, 200, SR):
            np.testing.assert_array_equal(level(np.zeros(n), .78), np.ones(n))

    def test_quiet(self):
        for val in (1e-14, .001, .2, .5):
            np.testing.assert_array_equal(level(np.full(2*SR,val), .78),np.ones(2*SR))

    def test_boundaries(self):
        for i in (0,1,420,SR//2,SR-2,SR-1):
            x=np.zeros(SR)
            x[i]=1.7
            gain=level(x,.7)
            self.assertLessEqual(np.max(gain*x), .70001)
            self.assertGreater(gain[i],.4)
            self.assertLess(np.max(np.abs(np.diff(gain))), .005)

    def test_random_stereo(self):
        rng=np.random.default_rng(42)
        xy=rng.normal(size=(SR*2,2))
        xy[:,0]*=np.where(np.arange(2*SR)%743==0,6.,.2)
        xy[:,1]*=.1
        g=level(np.max(np.abs(xy),axis=1),.68)
        final=xy*g[:,None]
        np.testing.assert_allclose(final[:,1]*xy[:,0],final[:,0]*xy[:,1])
        self.assertTrue(np.all(np.isfinite(final)))
        self.assertGreater(g.min(),0.)
        self.assertLessEqual(g.max(),1.)
        self.assertLessEqual(np.abs(final).max(),.68001)


if __name__=="__main__":
    unittest.main()
