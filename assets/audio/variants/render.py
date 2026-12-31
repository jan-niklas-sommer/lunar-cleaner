"""Render three alternate Foley takes per cue. Run with Python -B and NumPy."""
import argparse
import base64
import io
import json
import re
from pathlib import Path
import sys
import wave

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from field_dsp import RATE, TAU, eq, fade, finish, rms, unit, wrap
from generate_sfx import RECORDINGS, shot
from world.foley_dsp import clip, add

# Keep the original numbered review identities.
NAMES = {
    'world/step_ice': '19 · Schnee', 'world/step_ground': '20 · Erde',
    'tools/feuerzeug_ignite': '48 · Reibrad', 'tools/ice_hiss': '18 · Freischmelzen',
    'tools/atem': '01 · Atem', 'tools/feuerstock': '02 · Feuerstock',
    'tools/feuerzeug': '03 · Feuerzeug', 'tools/sturmfeuerzeug': '04 · Sturmfeuerzeug',
    'tools/bunsenbrenner': '05 · Bunsenbrenner', 'tools/unkrautbrenner': '06 · Unkrautbrenner',
    'tools/doppel_unkrautbrenner': '07 · Doppelbrenner', 'tools/flammenwerfer': '08 · Flammenwerfer',
    'tools/grosser_flammenwerfer': '09 · Großer Flammenwerfer', 'tools/lava_gun': '10 · Lava Gun',
    'tools/lavawerfer': '11 · Lavawerfer', 'tools/impact_lava': '12 · Lavatreffer',
    'tools/plasmapistole': '13 · Plasmapistole', 'tools/plasmagewehr': '14 · Plasmagewehr',
    'tools/impact_plasma': '15 · Plasmatreffer', 'tools/plasmawerfer': '16 · Plasmawerfer',
    'tools/impact_plasmaball': '17 · Plasmaballtreffer',
    'world/jetpack_ignite': '23 · Jetpackstart', 'world/jetpack_cool': '25 · Ausbrennen',
    'menu/focus': '38 · Fokus', 'menu/activate': '39 · Bestätigen', 'menu/back': '40 · Zurück',
}
# Secondary real microphone beds, playback rates and acoustic pass bands.
BEDS = {
    'feuerzeug': ('gas', .74, 760, 4200), 'sturmfeuerzeug': ('gas', 1.12, 700, 9300),
    'bunsenbrenner': ('torch', 1.05, 145, 3950), 'unkrautbrenner': ('burn', .89, 106, 5250),
    'doppel_unkrautbrenner': ('torch', .87, 80, 4600), 'flammenwerfer': ('burn', .66, 60, 1750),
    'grosser_flammenwerfer': ('torch', .55, 55, 2420), 'lava_gun': ('boiling', .57, 55, 1480),
}


def foot(n, snow, i):
    # Heel-first, rolling sole, and a shallow step with a trailing toe scrape.
    y = np.zeros(n)
    add(y, clip(('heel_l', 'sole', 'heel')[i], 41, (355, 1170, 490)[i],
                rate=(.94, .86, 1.19)[i]), gain=(.96, .67, .57)[i])
    if snow:
        add(y, clip(('snow_back', 'snow', 'snow_back')[i], 170, (6800, 9700, 11100)[i],
                    rate=(1.03, .94, 1.39)[i], tilt=-1.35), (.012, .002, .005)[i], .95)
        add(y, clip('snow', 540, 8600, rate=(1.39, 1.24, 1.55)[i]), (.067, .038, .09)[i], .35)
    else:
        add(y, clip('gravel', 164, 7100, rate=(1.1, 1.52, 1.23)[i]), (.024, .012, .003)[i], .51)
        add(y, clip('sole', 80, 4160, rate=(1.19, .98, 1.28)[i]), (.007, .034, .047)[i], .6)
    return fade(y, .0005, .033)


def take(key, x, i):
    n = len(x)
    d = n / RATE
    t = np.arange(n) / RATE
    speed = (.93, 1.09, 1.025)[i]
    name = key.split('/')[1]
    looped = name in BEDS or name == 'ice_hiss'
    if name.startswith('step_'):
        y = foot(n, name == 'step_ice', i)
    elif name == 'feuerzeug_ignite':
        # The wheel scrapes before the pawl catches. One strike, no retrigger.
        drag = shot('striker', d, (.013, .043, .005)[i], (.63, .93, .73)[i],
                    590, 7600, 0, (.061, .031, .047)[i])
        click = shot('lighter', d, (.039, .033, .031)[i], speed, 340, 8200, (.012, .003, .007)[i])
        flame = shot('catch', d, .14+.051*i, 1.01, 120, 3900, (.072, .043, .063)[i])
        y = eq((.88, .46, .71)[i]*drag+click+.26*flame, 270, 8100, [(2040, .6, 1.7)])
    elif name == 'atem':
        y = shot('breath', d, (.012, .031, .061)[i], (.68, .58, .63)[i], 108, 6600)
        y += (.21, .5, .39)[i]*shot('blow', d, .01+.016*i, .67*speed, 310, 5400, .014)
        y = fade(y, (.046, .022, .064)[i], (.105, .078, .13)[i])
    elif name == 'feuerstock':
        y = shot('chert', d, .012, .54*speed, 231, 7700, .002, .12)
        y += (.47, .83, .67)[i]*shot('steel', d, .009, 1.2*speed, 480, 7100, .004, .105)
        y += .42*shot('striker', d, .071+.011*i, 1.34*speed, 1640, 8600, (.006,.014,.026)[i], .07)
    elif looped:
        phase = TAU*t/d
        def bed(src, scale, low, high, pos):
            samples = RECORDINGS[src]
            rate = min(scale*speed, .92*len(samples)/(n+.095*RATE))
            offset = pos*(len(samples)/RATE-rate*(d+.091))
            return unit(eq(wrap(samples, n, rate, offset), low, high))
        pos = (.12, .78, .43)[i]
        if name == 'ice_hiss':
            # Rebalance wet droplets and dry steam without raising the mix.
            steam = bed('steam', .74, 650, 7180, pos)
            water = bed('melt', 1.04, 390, 6120, 1-pos)
            y = steam*(1+.11*np.sin(phase*3)) + water*(.61,.3,.49)[i]
        else:
            body = np.roll(unit(x), round(n*pos))
            air = bed(*BEDS[name], pos)
            y = body*(1+.13*np.sin(phase*(2+i)))+air*(.49,.72,.56)[i]
        y = eq(y, 30, 15100, [((540, 3200, 1460)[i], .87, (2., 1.8, -2.2)[i])])
    else:
        # Keep the transient on the original sample. Stretch attack and tail
        # differently, with a moving resonant band specific to the mechanism.
        ui = key.startswith('menu/')
        jet = name.startswith('jetpack')
        impact = name.startswith('impact')
        centre = 1470 if ui else 188 if jet else 730 if impact else 2360
        amount = (.026 if ui else .067 if impact else .049)*(-1., 1., -.48)[i]
        k = (.31, .49, .21)[i]
        at = np.interp(t/d, [0,k,1], [0,k*(1+amount),1])
        y = np.interp(at*n, np.arange(n), x)
        y = eq(y, 25, 16700, [(centre*speed,.69,(-2.2, 1.6, 2.8)[i])])
        y *= 1 + (.11, -.16, .21)[i]*np.tanh((t/d-.24)*9)
        if not ui:
            src = 'steam' if impact else 'burn' if jet else 'arc'
            detail = shot(src, d, .019+.006*i, speed, 250, 7200, .005)
            y = unit(y)+.21*detail*np.exp(-t/(.16 if jet else .055))
    y = finish(y, rms(x), min(.91, abs(x).max()*1.04), looped)
    if looped:
        diff = abs(np.diff(y, prepend=y[-1]))
        start = np.argmin(diff[:1800]+.18*np.roll(diff,1)[:1800]+.18*np.roll(diff,-1)[:1800])
        y = np.roll(y, -int(start))
    return np.rint(y*32767).astype('<i2').tobytes()


def render():
    for key in NAMES:
        with wave.open(str(HERE.parent/(key+'.wav'))) as w:
            assert (w.getframerate(), w.getnchannels(), w.getsampwidth()) == (RATE,1,2)
            a = w.readframes(w.getnframes())
        x = np.frombuffer(a,'<i2') / 32768.
        takes = [take(key, x, i) for i in range(3)]
        assert len(set([a]+takes)) == 4 and all(len(b)==len(a) for b in takes)
        (HERE/(key.split('/')[1]+'.pcm')).write_bytes(b''.join(takes))


def as_wav(raw):
    stream = io.BytesIO()
    with wave.open(stream, 'wb') as w:
        w.setparams((1, 2, RATE, 0, 'NONE', 'NONE'))
        w.writeframes(raw)
    return base64.b64encode(stream.getvalue()).decode('ascii')


def inspect_bank(page):
    rust = (HERE.parents[2]/'src/audio/variants.rs').read_text(encoding='utf-8')
    groups = re.findall(r'"(\w+)" => \[(.*?)\]', rust, re.S)
    registered = {folder+'/'+cue for folder, names in groups for cue in re.findall(r'"(\w+)"', names)}
    assert registered == set(NAMES)
    rows = []
    for key, label in NAMES.items():
        with wave.open(str(HERE.parent/(key+'.wav'))) as w:
            assert (w.getframerate(), w.getnchannels(), w.getsampwidth()) == (RATE,1,2)
            a = w.readframes(w.getnframes())
        raw = (HERE/(key.split('/')[1]+'.pcm')).read_bytes()
        assert len(raw) == 3*len(a), key
        parts = [a]+[raw[j:j+len(a)] for j in range(0,len(raw),len(a))]
        assert len(set(parts)) == 4, key
        level = rms(np.frombuffer(a,'<i2')/32768.)
        for part in parts[1:]:
            x = np.frombuffer(part,'<i2')/32768.
            assert abs(x).max() < .92 and abs(rms(x)/level-1) < .006, key
            if key.split('/')[1] in BEDS or key == 'tools/ice_hiss':
                assert abs(x[0]-x[-1]) < np.std(np.diff(x)), key
            else:
                assert x[0] == x[-1] == 0, key
        if page:
            rows.append([label, [as_wav(part) for part in parts]])
    if page:
        html = (HERE/'review.html').read_text(encoding='utf-8')
        page.write_text(html.replace('__BANK__', json.dumps(rows,ensure_ascii=False)),encoding='utf-8')
    print(f'{len(NAMES)} cues, {3*len(NAMES)} alternate PCM takes')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check-only',action='store_true')
    parser.add_argument('--page',type=Path)
    args = parser.parse_args()
    if not args.check_only:
        render()
    inspect_bank(args.page)
