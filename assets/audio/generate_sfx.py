"""Eisplanet field recordings and Fourier sound design. Python 3 + NumPy.

Run with --tools-only to render sounds 01–18. With no arguments this also
renders movement, machines, menu and rewards. See CREDITS.md for other banks.
"""
import argparse
from pathlib import Path
import subprocess
import sys

import numpy as np

from field_dsp import RATE, TAU, Library, eq, fade, finish, rate, save, texture, unit, wrap

ROOT = Path(__file__).resolve().parent
RECORDINGS = Library(ROOT / "tools/foley")


def shot(name, duration, offset=0, speed=1., lo=60, hi=12500, delay=0, length=None):
    """Place an edited microphone transient. Edges are tapered before spectral shaping."""
    n = round(duration*RATE)
    start = round(delay*RATE)
    size = n-start if length is None else min(n-start, round(RATE*length))
    out = np.zeros(n)
    x = rate(RECORDINGS[name], size, speed, offset)
    out[start:start+size] = fade(x, .0007, min(.015, size/RATE/5))
    return unit(eq(out, lo, hi))


def loop(name, duration, offset, speed, lo, hi, peaks=(), blend=.096):
    body = wrap(RECORDINGS[name], round(duration*RATE), speed, offset, blend)
    return unit(eq(body, lo, hi, peaks))


def write(key, x, db, peak=.84, sustain=False):
    """Levels are pre-mixer targets. Bus and distance gains stay in the game."""
    y = finish(x, 10**(db*.05), peak, sustain)
    if sustain:
        step = np.abs(np.diff(y, prepend=y[-1]))
        start = 2+np.argmin(step[2:2402]+.3*(step[1:2401]+step[3:2403]))
        y = np.roll(y, -int(start))
    save(ROOT / "tools" / (key+".wav"), y)


def hand_tools():
    # 01. Rounded mouth opening, warm throat, a little turbulence at the lips.
    air = shot("breath", .52, .027, .61, 105, 7700, .009)
    lip = shot("blow", .52, .038, .68, 320, 5400, .005)
    x = eq(.86*air + .33*lip, 95, 7500,
           [(555, .64, 2.), (2650, .6, -2.), (5300, .5, -2.5)])
    write("atem", fade(texture(x, -.12), .032, .077), -19.0, .60)

    # 02. Flint glances off a hard edge. Keep one point of impact, a short
    # drag and two tiny hot fragments. Suppress the hammer's room reflection.
    chert = shot("chert", .19, .014, .534, 290, 7790, .003, .129)
    steel = shot("steel", .19, .009, 1.20, 410, 7450, .004, .109)
    scratch = shot("striker", .19, .093, 1.53, 1440, 9430, .006, .068)
    fleck = shot("arc", .19, .048, 1.68, 4400, 12300, .047, .041)
    t = np.arange(len(chert))/RATE
    hit = (chert + .95*steel)*np.exp(-np.maximum(t-.016, 0)/.055)
    hit = eq(hit, 360, 7700, [(2200,.65,4.2)])
    write("feuerstock", hit+.22*scratch+.065*fleck, -21.75, .79)

    # 03. The mixer triggers these together; the wheel is never in the loop.
    scrape = shot("striker", .15, .008, .78, 650, 6940, 0, .051)
    wheel = shot("lighter", .15, .035, 1.01, 410, 8400)
    catch = shot("catch", .15, .20, 1.11, 120, 4150, .056)
    write("feuerzeug_ignite", eq(.68*scrape+wheel+.24*catch,310,8100,[(2260,.60,2.5)]), -18.1, .78)
    jet = loop("gas", 1.3, .15, .87, 690, 4800, [(1370,.60,3)])
    flicker = loop("catch", 1.3, .52, .51, 310, 1850)
    write("feuerzeug", .92*jet+.33*flicker, -37.5, .069, True)


def flame_tools():
    # 04–09. Each jet has an independent low pressure component, an oxidiser
    # hiss and a different nozzle resonance. A second nozzle is another take,
    # never a delayed copy. Irregular modulation comes from the actual jet.
    d = 1.3
    gas = loop("gas", d, .044, 1.36, 670, 10020, [(3200,.7,-2)])
    core = loop("burn", d, .15, 1.54, 280, 3900, [(1130,.31,4)])
    write("sturmfeuerzeug", .95*gas+.64*core, -13.1, .81, True)

    body = loop("torch", d, .34, 1.17, 162, 3900, [(392,.35,4),(950,.4,-4)])
    mantle = loop("gas", d, .76, .93, 1280, 6300)
    write("bunsenbrenner", body+.30*mantle, -12.64, .81, True)

    single = loop("burn", d, 1.33, .91, 112, 5500, [(257,.43,5.2),(790,.6,-3.3)])
    skirt = loop("torch", d, 1.60, 1.12, 810, 6600)
    write("unkrautbrenner", single+.29*skirt, -12.15, .85, True)

    left = loop("burn", d, 2.92, .702, 61, 4600, [(134,.48,4.7)])
    right = loop("torch", d, .045, .995, 72, 5900, [(182,.44,3.3)])
    hiss = loop("gas", d, .18, 1.13, 1350, 5510)
    write("doppel_unkrautbrenner", left+.91*right+.24*hiss, -12.05, .86, True)

    for heavy, key in enumerate(("flammenwerfer", "grosser_flammenwerfer")):
        pressure = loop("burn", d, 1.02+2*heavy, .643-.27*heavy, 39, 940,
                        [(116-40*heavy,.46,6.)])
        plume = loop("torch", d, 2.61-1.6*heavy, .83-.21*heavy, 144, 5700)
        ember = loop("wood", d, .40+.054*heavy, .94-.22*heavy, 320, 6750)
        hiss = loop("gas", d, .38, 1.07-.17*heavy, 970, 6810)
        front = texture(.80*plume+.072*ember+.132*hiss, -.18)
        write(key, pressure+front*(.89-.17*heavy), -12.64+.21*heavy, .86, True)

    # 10. Large gas pockets breaking through a viscous flow. Real boiling
    # water provides the irregular thermal bursts above the pressure bed.
    flow = loop("boiling", d, .084, .57, 48, 1050)
    bubbles = loop("bubbles", d, .41, .40, 74, 1610)
    steam = loop("steam", d, .16, .63, 850, 5300)
    low = loop("burn", d, 1.92, .41, 33, 330, [(92,.42,4.2)])
    write("lava_gun", low+.85*flow+.39*bubbles+.19*steam, -12.9, .85, True)

    # 18. Distant droplets under a continuous hot surface. No sharp pot impact.
    water = loop("melt", .85, .048, 1.085, 420, 6450)
    spray = loop("steam", .85, .58, .73, 690, 7240, [(2200,.58,2.6)])
    write("ice_hiss", .42*water+spray, -22.55, .30, True)


def sweep(t, hz, end, fall, onset, decay, drive=0):
    """An exponentially dispersing impulse with optional sidebands."""
    u = np.maximum(0,t-onset)
    phase = TAU*(end*u+(hz-end)*fall*(1-np.exp(-u/fall)))
    ring = drive*np.sin(phase*1.493+.7)*np.exp(-u/.032)
    return np.sin(phase+ring)*(1-np.exp(-u/.0013))*np.exp(-u/decay)


def echoes(x, taps):
    y = x.copy()
    for seconds, gain in taps:
        n = round(seconds*RATE)
        y[n:] += gain*x[:-n]
    return y


def lava_shots():
    # 11. Pressurised slug clears the barrel and leaves a spitting gas tail.
    d = .35
    t = np.arange(round(d*RATE))/RATE
    flash = shot("flare",d,.157, .815,48,4800)
    valve = shot("striker",d,.093,.52,220,4600,0,.105)
    spit = shot("boiling",d,.44, .68, 192,2840,.038)
    pressure = unit(sweep(t,248,78,.021,.009,.082,.86))
    barrel = unit(sweep(t,116,43,.058,.013,.095,1.04))
    blast = shot("torch",d,2.28,.72,155,2500,.004)
    head = unit(blast*np.exp(-t/.041))
    x = .34*valve+.77*flash+1.3*pressure+.75*barrel+.38*spit+.85*head
    write("lavawerfer", echoes(x,[(.039,.14),(.083,-.078)]), -15.96)

    # 12. A fairly dull impact followed by the lobes of the splash and steam.
    d = .44
    t = np.arange(round(d*RATE))/RATE
    hit = shot("steel",d,.006,.47,66,2010,0,.17)
    scatter = shot("bubbles",d,.042,.46,153,2160,.012)
    heat = shot("steam",d,.22,.93,650,7600,.034)
    debris = shot("wood",d,2.025,.63,1070,9200,.024)
    slap = unit(sweep(t,159,47,.015,.007,.084,1.14))
    write("impact_lava", .61*hit+.42*scatter+.27*heat+.17*debris+slap, -13.27)


def plasma():
    # 13–17. The mechanical gate and arc are recordings. The leading edge
    # splits into dispersive modes. A quick reflection returns off the snow.
    # No gun sample, melody or material from a film or game.
    for key, d, db, high, end, fall, base, tail in (
        ("plasmapistole", .20, -14.05, 3060, 483, .020, 141, .050),
        ("plasmagewehr", .17, -13.23, 5270, 968, .014, 189, .037),
        ("plasmawerfer", .54, -16.88, 2620, 286, .043, 83, .088),
    ):
        t = np.arange(round(d*RATE))/RATE
        heavy = key=="plasmawerfer"
        gate = shot("striker", d, .084, .83 if heavy else 1.13, 340, 8200, 0, .078)
        zap = shot("arc", d, .054, .78 if heavy else 1.21, 780, 12600, .001)
        charge = shot("coil", d, .12, 1.15 if heavy else 1.84, 280, 4350)
        jet = shot("torch", d, 1.8, .655, 226, 6800)
        # More force in the first few ms than in the pitched decay.
        z = sweep(t, high, end, fall, .003, tail, 1.87)
        z += .46*sweep(t, high*.67, end*.78, fall*.65, .006, .97*tail, 1.13)
        z += .32*sweep(t, high*1.58, end*1.22, fall*1.28, .008, tail*.68, 1.49)
        drive = unit(sweep(t, base*2.35, base*.62, .011, .005, tail*1.25, .6))
        body = .73*unit(z) + (.97 if heavy else .66)*drive
        rear = .24*unit(charge*np.exp(-t/tail))+.30*unit(jet*np.exp(-t/(tail*1.4)))
        x = .35*gate+.50*unit(zap*np.exp(-t/.053))+body+rear
        if heavy:
            x += .38*shot("flare",d,.042,.68,51,1720,.046)
        slap = [(.022,.23),(.047,-.117),(.082,.083)] if not heavy else [(.051,.28),(.128,.155),(.17,-.093)]
        write(key, fade(echoes(x,slap),.001,d*.16), db, .855)

    for heavy, key in enumerate(("impact_plasma","impact_plasmaball")):
        d = .6 if heavy else .26
        t = np.arange(round(d*RATE))/RATE
        ice = shot("chert",d,.011,.59 if heavy else 1.13,380,12500,0,.12)
        arc = shot("arc",d,.92,.89 if heavy else 1.34,410,11100)
        splinters = shot("wood",d,1.96,1.18,1020,12400,.026)
        steam = shot("steam",d,.19,.81 if heavy else 1.28,1300,8810,.025)
        resonance = sweep(t,4340,1710,.008,.001,.035,1.1)
        resonance += .66*sweep(t,2190,3910,.031,.011,.046,1.84)
        if heavy:
            resonance += 1.44*sweep(t,1730,310,.026,.004,.081,2.21)
        impact = unit(sweep(t, 262-106*heavy, 115-63*heavy, .012,.001,.042+.081*heavy,.69))
        cloud = .69*unit(arc*np.exp(-t/(.067+.04*heavy)))+.17*splinters+.24*steam
        x = .48*ice+cloud+(.84-.31*heavy)*unit(resonance)+(.65+.59*heavy)*impact
        write(key,fade(echoes(x,[(.027,.19),(.072,.11),(.132,-.053)]),.001,d*.18),
              -13.76 if not heavy else -13.3)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tools-only",action="store_true")
    args=parser.parse_args()
    hand_tools()
    flame_tools()
    lava_shots()
    plasma()
    if not args.tools_only:
        for script in ("menu/generate_menu_sfx.py","rewards/foley.py","world/foley.py"):
            subprocess.run([sys.executable, "-B", ROOT/script],check=True)
