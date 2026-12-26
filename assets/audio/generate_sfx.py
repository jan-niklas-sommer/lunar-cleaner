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

    def save(self, x, peak, loop=False, *, drive=.37):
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
        x = np.tanh(drive * x / np.sqrt(np.mean(x*x)))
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
    # Ionized splash: two sharply diverging filaments above the ice crack.
    x = .76*v.band(4160, .55)*v.env(.014) + .36*v.band(870, .64)*v.env(.036)
    x += .56*v.mode(3810, 1720, .043, glide=.015)
    x += .28*v.mode(1310, 3070, .031, .009, .029) + .53*v.band(2240,.36)*v.env(.035,.005)
    x += .34*v.band(5700, .44)*v.env(.038, .019, .006)
    x += .55*v.grains(23, .003, 1750, 6150)*v.env(.085, .011)
    v.save(x, .78)

    v = Voice("tools/impact_plasmaball", .6)
    x = 1.45*v.mode(310, 52, .16) + v.band(370, 1)*v.env(.083)
    x += .48*v.band(3600, .72)*v.env(.058)
    for end in (307, 773):
        x += .41*v.mode(510, end, .126, .052, .105)
    v.save(x, .78)


def weapons():
    v = Voice("tools/atem", .52)
    # Moving mouth cavity: soft throat air, open breath, lip turbulence.
    u = v.t
    flow = np.interp(u, [0,.025,.085,.14,.23,.32,.42,.49], [0,.13,.8,1,.87,.61,.18,0])
    opening = np.exp(-((u-.15)/.102)**2)
    x = (.49*v.band(315, .38) + .38*v.band(1450, .39))*(1-.31*opening)
    x += .49*v.band(720, .55)*(.55+.45*opening) + .28*v.band(1090, .47)
    x += .26*v.band(2370, .43) + .11*v.band(4600, .61)
    v.save(x*flow*(1+.064*v.band(16, .68)), .48, drive=.16)

    # A hard glancing strike, brief sliding contact, then free steel resonance.
    v = Voice("tools/feuerstock", .19)
    x = .87*v.band(3430, .59)*v.env(.005, attack=.00028)
    x += .74*v.band(1560, .38)*v.env(.009) + .34*v.band(6800, .43)*v.env(.015)
    x += .36*v.band(5120, .44)*v.env(.012, .008, .002)
    for hz, amplitude in [(2360,.26),(3721,.15),(6250,.13)]:
        x += amplitude*v.mode(hz*1.013, hz, .018, .002)
    v.save(x + .24*v.band(1750,.38)*v.env(.006,.021), .70, drive=.115)

    v = Voice("tools/lavawerfer", .35)
    x = v.mode(100, 46, .11) + 1.4*v.mode(320, 86, .054)
    x += v.band(260, .86)*v.env(.093) + .34*v.band(2400, .71)*v.env(.062, .009)
    v.save(x + .47*v.grains(14, .005, 110, 560), .73)

    v = Voice("tools/plasmapistole", .20)
    x = v.mode(1900, 310, .05) + .47*v.mode(3200, 670, .024)
    v.save(x + v.band(2700, .73)*v.env(.008), .73)

    v = Voice("tools/plasmagewehr", .17)
    # Inductive snap and a rapid down-sweep, with a second dispersive tail.
    x = .6*v.band(5150, .54)*v.env(.006) + .37*v.mode(3430, 1950, .012)
    x += 1.15*v.mode(2850, 545, .064, .006, .033)
    x += .52*v.mode(4130, 825, .042, .008, .028)
    x += .37*v.mode(1820, 491, .046, .022, .037)
    x += .44*v.band(720, .65)*v.env(.033, .007) + .21*v.band(3700,.41)*v.env(.021,.012)
    v.save(x, .73)

    v = Voice("tools/plasmawerfer", .54)
    x = .75*v.mode(135, 780, .098, glide=.082) + .47*v.mode(155, 790, .115, glide=.077)
    x += 1.6*v.mode(480, 65, .115, .072) + v.band(930, 1.2)*v.env(.072, .072)
    v.save(x, .73)


def jets():
    # Jet throat, turbulent body, edge noise, flutter cycles and depth.
    for name, throat, body, edge, cycles, depth in [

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

        elif "flammenwerfer" in name:
            x += .39*v.band(820, .8)*(.5 + .5*v.cycle(cycles+3))**3
        v.save(x, .70, True)

    # One thumb stroke. Tooth spacing narrows as the wheel accelerates.
    v = Voice("tools/feuerzeug_ignite", .15)
    x = .35*v.band(940,.76)*v.env(.008)
    grit = v.band(3870,.67) + .45*v.band(7200,.37)
    for j, at in enumerate([.003,.014,.023,.031,.038,.044,.049,.053,.056,.059]):
        x += (.41+.025*j)*grit*v.env(.0026,at,.00022)
    x += .71*v.band(1870,.68)*v.env(.005,.064) + .58*v.mode(1140,790,.008,.064)
    x += .29*v.band(530,.78)*v.env(.017,.068,.004)
    v.save(x, .72, drive=.18)
    v = Voice("tools/feuerzeug", 1.3)
    x = (.72*v.band(710, .76) + .21*v.band(2190,.56))*(1+.11*v.band(5,.72))
    v.save(x, .041, True)

    v = Voice("tools/ice_hiss", .85)
    steam = .72 + .16*v.band(7, .74) + .08*v.band(29, .64)
    x = steam*(.58*v.band(4650, .61) + .31*v.band(1570, .68))
    x += .83*v.grains(35, .005, 580, 2450, True) + .43*v.grains(63, .002, 2150, 6700, True)
    v.save(x, .47 * 10**(-6/20), True)  # Same steam texture, 6 dB quieter.


def footsteps():
    # Heel compresses the snow, then the sole crushes the brittle top layer.
    v = Voice("world/step_ice", .31)
    x = .98*v.band(108,.72)*v.env(.054,attack=.008)
    x += .78*v.band(370,.75)*v.env(.047,.006,.007)
    crush = v.band(1390,.75) + .42*v.band(3470,.61)
    x += crush*(.43*v.env(.036,.017,.007) + .44*v.env(.029,.118,.004))
    x += 1.45*v.grains(176,.002,570,3080)*v.env(.095,.064,.009)
    x += .27*v.band(630,.69)*v.env(.036,.127,.005)
    v.save(x, .64, drive=.19)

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
    pressure = .82 + .13*v.band(3, .64) + .06*v.band(18, .5)
    x = pressure*(.52*v.band(1730, .52) + .84*v.band(355, .75))
    x += .15*v.band(4800, .75) + .28*v.band(825, .073)*(.6 + .4*v.cycle(2))
    v.save(x + .35*v.grains(19, .013, 175, 390, True), .57, True)

    v = Voice("world/charge", 1.5)
    x = .28*v.cycle(150) + .12*v.cycle(300) + .29*v.band(980, .7)
    v.save(x + .18*v.cycle(887, .82*v.cycle(5))*(.6 + .4*v.cycle(3)), .45, True)

    v = Voice("world/burner", 1.6)
    feed = .87 + .17*v.band(4, .58) + .09*v.cycle(19, .78*v.cycle(3))
    x = feed*(v.band(104, .71) + .62*v.band(346, .48))
    x += (.41 + .13*v.band(9, .92))*v.band(1250, .75) + .12*v.band(3900, .68)
    v.save(x + .27*v.grains(57, .004, 610, 1630, True), .65, True)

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
    # A seal snaps open and the released ice sheet responds. Wider sheets
    # scatter the fracture over more edges, with a slower pressure release.
    for name, duration, peak, width in [
        ("field", .52, .60, 1), ("multiple", .58, .66, 2), ("victory", .92, .70, 3)
    ]:
        v = Voice("rewards/" + name, duration)
        x = .58*v.band(1840, .77)*v.env(.009) + .68*v.mode(395, 161, .027)
        x += .39*v.band(550, .64)*v.env(.027, .014)
        # Nonharmonic resonances of glass excited by successive fractures.
        for j in range(width):
            onset = (.029, .171, .275)[j] if width < 3 else (.042, .091, .164)[j]
            x += .31*v.band(3250, .6)*v.env(.014, onset)
            for hz, gain, decay in [(1062, .31, .092), (1098, .14, .068),
                                    (1890, .13, .052), (3041, .07, .033)]:
                f = hz*(1 + j*.123) * (.72 if width == 3 else 1)
                x += gain*v.mode(f*1.012, f, decay*(1.55 if width == 3 else .85), onset, .014)
        x += .29*v.grains(46*width, .002, 2150, 6700)*v.env(.10*width, .021, .034)
        x += .21*v.band(4100, .69)*v.env(.063*width, .032, .052)
        if name == "multiple":
            x += .62*v.mode(288, 120, .043, .163) + .36*v.band(920, .84)*v.env(.019, .155)
        if name == "victory":
            x += .59*v.band(110, .74)*v.env(.135, .037, .025)
            x += .29*v.mode(257, 74, .17, .044, .055)
            x += .25*v.band(885, .21)*v.env(.22, .15, .12)
            x += .23*v.band(3090, .42)*v.env(.12, .29, .062)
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
