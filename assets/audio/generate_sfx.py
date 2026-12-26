"""E225. Run with Python 3 and NumPy from any directory. Original CC0 effects."""
import hashlib
import subprocess
import sys
import wave
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent
RATE = 48000
TAU = np.pi * 2


RMS_LIMIT_DB = {
    "field": -23.9, "multiple": -22.6, "victory": -22.6,
    "step_ground": -19, "step_ice": -18.6, "land": -18.7, "jump": -17.6,
    "feuerstock": -17.8, "plasmawerfer": -16.8, "lavawerfer": -15.8,
    "wind": -18.1, "charge": -16.1, "cessna_prop": -16, "plasmabeam": -14.6,
}


class Voice:
    """Periodic Fourier noise beds and phase-continuous modal transients."""

    def __init__(self, path, seconds):
        self.path = ROOT / (path + ".wav")
        self.rng = np.random.default_rng(int.from_bytes(hashlib.sha256(path.encode()).digest()[:8], "little"))
        self.n = round(seconds * RATE)
        self.t = np.arange(self.n) / RATE
        self.f = np.fft.rfftfreq(self.n, 1 / RATE)
        self.duration = seconds

    def band(self, center, width):
        # Log-frequency Gaussian, width in octaves. Constrain DC and Nyquist.
        shape = np.exp(-.5 * (np.log2(np.maximum(1, self.f) / center) / width)**2)
        shape[[0, -1]] = 0
        phase = self.rng.uniform(-np.pi, np.pi, len(shape))
        x = np.fft.irfft(shape * np.exp(1j * phase), n=self.n)
        return x / np.std(x)

    def cycle(self, count, phase=0):
        return np.sin(TAU * count * self.t / self.duration + phase)

    def env(self, decay, delay=0, attack=.001):
        t = np.maximum(0, self.t - delay)
        return (1 - np.exp(-t / attack)) * np.exp(-t / decay)

    def mode(self, start, end, decay, delay=0, glide=.026):
        t = np.maximum(0, self.t - delay)
        phase = end * t + (start - end) * glide * (1 - np.exp(-t / glide))
        return self.env(decay, delay) * np.sin(TAU * phase)

    def grains(self, count, decay, low, high, loop=False):
        result = np.zeros(self.n)
        for onset in self.rng.uniform(0, self.duration, count):
            hz = self.rng.uniform(low, high)
            length = decay * self.rng.uniform(.45, 1.5)
            i = np.arange(round(7 * length * RATE))
            t = i / RATE
            pulse = np.sin(TAU * hz * t * (1 + .12 * t / length))
            pulse *= np.exp(-t / length) * self.rng.uniform(.25, 1)
            idx = i + int(onset * RATE)
            if loop:
                np.add.at(result, idx % self.n, pulse)
            else:
                result[idx[idx < self.n]] += pulse[idx < self.n]
        return result

    def save(self, x, peak, loop=False):
        # Weighted overlap-add. Smooth only the noisy upper partials, leaving
        # low resonances and sharp attacks phase-coherent through the iFFT.
        size = 1024
        win = np.hanning(size)
        f = np.fft.rfftfreq(size, 1 / RATE)
        padded = np.pad(x, size, mode="wrap" if loop else "constant")
        accum = np.zeros_like(padded)
        weight = np.zeros_like(padded)
        for i in range(0, len(padded) - size + 1, size // 4):
            sl = slice(i, i + size)
            spec = np.fft.rfft(padded[sl] * win)
            power = abs(spec)**2
            floor = np.convolve(power, np.ones(13) / 13, mode="same")
            diffuse = power < 4 * floor
            spec[diffuse] /= 1 + (f[diffuse] / 10500)**4
            accum[sl] += np.fft.irfft(spec) * win
            weight[sl] += win**2
        x = (accum[size:-size] / weight[size:-size])
        x -= x.mean()
        if not loop:
            x *= np.minimum(1, self.t / .001) * np.minimum(1, self.t[::-1] / .016)
        x = np.tanh(.37 * x / np.sqrt(np.mean(x*x)))
        # Keep repeated notifications and footsteps within their existing mix budget.
        scale = peak / np.max(abs(x))
        if self.path.stem in RMS_LIMIT_DB:
            ceiling = 10 ** (RMS_LIMIT_DB[self.path.stem] / 20)
            scale = min(scale, ceiling / np.sqrt(np.mean(x*x)))
        pcm = np.rint(x * (32767 * scale)).astype("<i2")
        with wave.open(str(self.path), "wb") as w:
            w.setparams((1, 2, RATE, 0, "NONE", "NONE"))
            w.writeframes(pcm.tobytes())


def impacts():
    v = Voice("tools/impact_lava", .44)
    x = 1.8*v.mode(205, 64, .113) + v.band(150, .68)*v.env(.095)
    x += .43*v.band(1800, .85)*v.env(.14, .023) + .52*v.grains(68, .002, 850, 5300) + .28*v.band(420, .7)*v.env(.18)
    v.save(x, .78)

    v = Voice("tools/impact_plasma", .26)
    x = v.band(4800, .66)*v.env(.023) + .55*v.band(1100, .5)*v.env(.046)
    x += v.mode(3600, 620, .033, glide=.012) + .6*v.mode(1700, 330, .043)
    v.save(x, .78)

    v = Voice("tools/impact_plasmaball", .6)
    x = 1.45*v.mode(310, 52, .16) + v.band(370, 1)*v.env(.083)
    x += .48*v.band(3600, .72)*v.env(.058)
    for end in (307, 773):
        x += .41*v.mode(510, end, .126, .052, .105)
    v.save(x, .78)


def weapons():
    v = Voice("tools/atem", .52)
    x = v.band(680, .63) + .32*v.band(1750, .39) + .16*v.band(3200, .78)
    v.save(x*v.env(.165, attack=.068)*(1 + .1*v.cycle(4)), .70)

    v = Voice("tools/feuerstock", .19)
    x = v.band(2700, .85)*v.env(.018) + v.mode(930, 630, .028)
    x += .62*v.mode(1900, 1640, .013, .047) + .3*v.band(5900, .4)*v.env(.035, .043)
    v.save(x, .77)

    v = Voice("tools/lavawerfer", .35)
    x = v.mode(100, 46, .11) + 1.4*v.mode(320, 86, .054)
    x += v.band(260, .86)*v.env(.093) + .34*v.band(2400, .71)*v.env(.062, .009)
    v.save(x + .47*v.grains(14, .005, 110, 560), .73)

    v = Voice("tools/plasmapistole", .20)
    x = v.mode(1900, 310, .05) + .47*v.mode(3200, 670, .024)
    v.save(x + v.band(2700, .73)*v.env(.008), .73)

    v = Voice("tools/plasmagewehr", .17)
    x = v.band(5200, .5)*v.env(.006) + v.mode(2200, 970, .013)
    x += 1.4*v.mode(1140, 170, .045, .016, .014) + v.band(630, .84)*v.env(.028, .016)
    v.save(x, .73)

    v = Voice("tools/plasmawerfer", .54)
    x = .75*v.mode(135, 780, .098, glide=.082) + .47*v.mode(155, 790, .115, glide=.077)
    x += 1.6*v.mode(480, 65, .115, .072) + v.band(930, 1.2)*v.env(.072, .072)
    v.save(x, .73)


def jets():
    # Jet throat, turbulent body, edge noise, flutter cycles and depth.
    for name, throat, body, edge, cycles, depth in [
        ("feuerzeug", 1970, 710, .27, 21, .29),
        ("sturmfeuerzeug", 3100, 980, .46, 37, .08),
        ("bunsenbrenner", 1340, 390, .19, 29, .06),
        ("unkrautbrenner", 720, 195, .21, 14, .16),
        ("doppel_unkrautbrenner", 620, 160, .18, 12, .23),
        ("flammenwerfer", 410, 110, .14, 8, .26),
        ("grosser_flammenwerfer", 265, 74, .11, 5, .31),
        ("lava_gun", 185, 90, .07, 4, .39),
    ]:
        v = Voice("tools/" + name, 1.3)
        flicker = 1 + depth*v.cycle(cycles) + .09*v.band(8, .9)
        x = (.63*v.band(throat, .43) + v.band(body, .78))*flicker
        x += edge*v.band(4800, .76)
        if name == "doppel_unkrautbrenner":
            x += v.band(940, .53)*(1 + .55*v.cycle(15, 1.2))
        elif name == "lava_gun":
            x += 1.8*v.grains(38, .022, 80, 320, True)
        elif name == "bunsenbrenner":
            x += .38*v.cycle(421, .17*v.cycle(6))
        elif name == "feuerzeug":
            x += .65*v.grains(26, .002, 1500, 4600, True)
        elif "flammenwerfer" in name:
            x += .39*v.band(820, .8)*(.5 + .5*v.cycle(cycles+3))**3
        v.save(x, .70, True)

    v = Voice("tools/ice_hiss", .85)
    x = v.band(6300, .46)*(.63 + .12*v.band(13, .8))
    x += .27*v.band(2040, .7) + 1.2*v.grains(69, .004, 1100, 3800, True)
    v.save(x, .47, True)


def footsteps():
    v = Voice("world/step_ice", .18)
    x = v.mode(235, 88, .041) + v.band(760, .81)*v.env(.021)
    x += .7*v.grains(56, .003, 1750, 6200) + .57*v.band(4200, .56)*v.env(.044, .027)
    v.save(x + .24*v.mode(2850, 2580, .039, .017), .64)

    v = Voice("world/step_ground", .20)
    x = v.mode(170, 61, .052) + v.band(167, .78)*v.env(.043)
    x += .56*v.band(960, .85)*v.env(.036, .038) + .38*v.grains(30, .004, 400, 1800)
    v.save(x, .61)

    v = Voice("world/jump", .18)
    x = v.band(250, .88)*v.env(.058) + .54*v.band(1460, .75)*v.env(.038, .028, .012)
    v.save(x + .37*v.mode(93, 264, .048), .52)

    v = Voice("world/land", .27)
    x = v.mode(178, 49, .081) + v.band(110, .86)*v.env(.063)
    x += .6*v.band(680, .96)*v.env(.037, .033) + .34*v.band(2700, .72)*v.env(.036, .059)
    v.save(x, .70)


def world():
    v = Voice("world/wind", 3)
    gust = .74 + .23*v.cycle(1) + .11*v.cycle(3, .7)
    x = v.band(138, .96)*gust + .35*v.band(730, .68)*gust**2
    v.save(x + .14*v.band(1190, .08)*(1 - .6*v.cycle(2)), .46, True)

    for size, duration, strokes, servo, peak in [
        ("small", 1, 6, 735, .57), ("large", 1.4, 4, 316, .64)
    ]:
        v = Voice("world/robot_" + size, duration)
        stroke = (.5 + .5*v.cycle(strokes))**3
        phase = .93*v.cycle(strokes)
        x = .55*v.cycle(round(servo*duration), phase)*(.16 + stroke)
        x += v.band(servo/4, .58)*(.4 + stroke) + .34*v.band(servo*2, .5)*stroke**3
        x += .28*v.band(2310, .63)*(.5 + .5*v.cycle(strokes, 1.8))**13
        x += .28*v.cycle(round(servo*duration/3), phase)*v.cycle(strokes//2)
        v.save(x, peak, True)

    v = Voice("world/gas", 1.2)
    x = v.band(2440, .72)*(.81 + .1*v.band(6, .54)) + .61*v.band(530, .6)
    v.save(x + .3*v.band(880, .09)*v.cycle(3), .57, True)

    v = Voice("world/charge", 1.5)
    x = .28*v.cycle(150) + .12*v.cycle(300) + .29*v.band(980, .7)
    v.save(x + .18*v.cycle(887, .82*v.cycle(5))*(.6 + .4*v.cycle(3)), .45, True)

    v = Voice("world/burner", 1.6)
    x = v.band(137, .93)*(1 + .21*v.band(6, .6)) + .52*v.band(580, .8)
    v.save(x + .26*v.band(2400, .83)*(1 + .25*v.cycle(9)), .65, True)

    v = Voice("world/plasmabeam", 1.6)
    x = .62*v.cycle(292, .3*v.cycle(38)) + .47*v.cycle(295)
    x += .38*v.band(350, .8) + .24*v.band(1750, .45)*(1 + .42*v.cycle(42))
    v.save(x, .58, True)

    # Air passing the blades only. Leave the Firing Order engine untouched.
    v = Voice("world/cessna_prop", 1.20)
    blade = (.5 + .5*v.cycle(90))**3
    x = .53*v.cycle(90) + (v.band(274, .8) + .21*v.band(1700, .86))*(.34 + blade)
    v.save(x + .16*v.cycle(180), .58, True)


def rewards():
    # Inharmonic glass, latch and expanding ice fracture, no musical sequence.
    for name, duration, base, tail, peak in [
        ("field", .52, 1240, .089, .60),
        ("multiple", .58, 950, .122, .66),
        ("victory", .92, 465, .205, .70)
    ]:
        v = Voice("rewards/" + name, duration)
        x = v.band(3100, .82)*v.env(.009) + .54*v.mode(370, 127, .029)
        for ratio, gain in [(1, .61), (1.013, .26), (2.31, .29), (3.74, .15)]:
            x += gain*v.mode(base*ratio, base*ratio, tail/ratio**.45)
        if name == "multiple":
            x += .68*v.band(2300, .72)*v.env(.015, .062)
            x += .45*v.mode(2560, 2510, .091, .065)
        if name == "victory":
            x += .57*v.band(136, .71)*v.env(.12)
            x += .38*v.band(4400, .63)*v.env(.15, .043, .092)
            x += .22*v.grains(93, .013, 1750, 5900)*v.env(.33, attack=.046)
        v.save(x, peak)


if __name__ == "__main__":
    impacts()
    weapons()
    jets()
    footsteps()
    world()
    rewards()
    for script in ("menu/generate_menu_sfx.py", "world/generate_motion_sfx.py", "generate_jetpack_sfx.py"):
        subprocess.run([sys.executable, "-B", ROOT / script], check=True)
