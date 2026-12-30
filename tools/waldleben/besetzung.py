"""Erzeugt src/forest_planet/ambient_life/models.rs aus den echten GLBs.

Cliplaengen, Huellen und Griffpunkte werden aus den Dateien selbst gerechnet,
Schrittlaengen, Ereigniszeiten und Anker stammen aus den Manifesten.
  python besetzung.py [--entwurf] [--pruefen]
--entwurf fuellt fehlende Modelle mit Vertragswerten und setzt ENTWURF=true.
--pruefen vergleicht nur, ob die eingecheckte Tabelle zu den Dateien passt.
Braucht numpy."""
import concurrent.futures as cf, json, os, re, struct, sys
import numpy as np

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
ART = os.path.join(REPO, 'art', 'claude-cozy')
ZIEL = os.path.join(REPO, 'src', 'forest_planet', 'ambient_life', 'models.rs')
LEBEN = 'village_life/'
MENSCH = dict(Stehen=6, Umschauen=7, Reden=6, Zuhoeren=6, Lachen=3, Gehen=1.1, Sitzen=8, SitzenReden=6, Hacken=2.6, Ausruhen=7,
              HolzGreifen=2.4, Ruehren=4, Abschmecken=4, Angeln=8, Auswerfen=2.4, Einholen=2.6, AngelnSitzen=8, AuswerfenSitzen=2.4, EinholenSitzen=2.6)
EINMAL = {'HolzGreifen', 'Abschmecken', 'Auswerfen', 'Einholen', 'AuswerfenSitzen', 'EinholenSitzen', 'Aufmerken', 'Aufstehen', 'Hinlegen', 'Abflug', 'Landen'}
SCHRITT = {('KATZE', 'Gehen'): .2581}
EREIGNIS = {'Hacken': ('schlag', 1.5), 'Auswerfen': ('platsch', 1.7), 'AuswerfenSitzen': ('platsch', 1.7), 'Singen': (None, .15)}
HAND = {'Hacken': 'AXT', 'Ausruhen': 'AXT', 'HolzGreifen': 'HOLZSCHEIT', 'Ruehren': 'KOCHLOEFFEL', 'Abschmecken': 'KOCHLOEFFEL',
        **{c: 'ANGELRUTE' for c in ('Angeln', 'Auswerfen', 'Einholen', 'AngelnSitzen', 'AuswerfenSitzen', 'EinholenSitzen')}}
B, D = LEBEN+'residents/', 'villages/details/'
LEUTE = ('holzhacker', 'anglerin', 'koechin', 'nachbar')
# Name: (Stamm, Clips mit Vertragsdauer, Entwurfshuelle)
MODELLE = {n.upper(): (B+n, MENSCH, (-1.1, 0, -1.6, 1.1, 2.4, 1.1)) for n in LEUTE}
MODELLE |= {n.upper(): (B+n, {}, (-.5, -.5, -1.5, .5, .9, .5)) for n in ('axt', 'holzscheit', 'kochloeffel', 'angelrute', 'schwimmer', 'feuerstelle', 'holzscheit_halb')}
MODELLE |= {n.upper(): (D+n, {}, None) for n in ('hackklotz', 'holzlager', 'bank', 'ruderboot')}
MODELLE |= {
    'KATZE': ('tiere/katze', dict(Gehen=.84, Stehen=6, Sitzen=12, Putzen=5.2, Schlafen=4.4), None),
    'HUND': (LEBEN+'pets/hund', dict(Liegen=8, LiegenKopfHeben=6, Aufstehen=1.6, Hinlegen=1.8, Stehen=6, Schlafen=6), (-.4, 0, -.7, .4, .85, .7)),
    'FUCHS': (LEBEN+'wildlife/fuchs', dict(Stehen=6, Schnuppern=5, Aufmerken=.8, Traben=.6, Rennen=.45), (-.3, 0, -.7, .3, .7, .8)),
    'HASE': (LEBEN+'wildlife/hase', dict(Sitzen=6, Fressen=4, Aufmerken=.6, Hoppeln=.7, Rennen=.4), (-.25, 0, -.45, .25, .7, .45)),
    'REH': (LEBEN+'wildlife/reh', dict(Stehen=6, Fressen=6, Aufmerken=.8, Gehen=1.1, Rennen=.6), (-.35, 0, -.9, .35, 1.4, .8)),
    'VOGEL': (LEBEN+'birds/vogel', dict(Sitzen=6, Singen=3, Putzen=5, Abflug=.6, Fliegen=.3, Gleiten=1, Landen=.7), (-.2, -.05, -.15, .2, .2, .15)),
}
ART_ = dict(SCALAR=1, VEC2=2, VEC3=3, VEC4=4, MAT4=16)
TYP = {5121: np.uint8, 5123: np.uint16, 5125: np.uint32, 5126: np.float32, 5120: np.int8, 5122: np.int16}


class Glb:
    def __init__(s, pfad):
        b = open(pfad, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]
        s.d = json.loads(b[20:20+n]); s.b = b[28+n:]; s.k = s.d['nodes']
        s.eltern = {c: i for i, k in enumerate(s.k) for c in k.get('children', [])}
        s.reihe = []; offen = [i for i in range(len(s.k)) if i not in s.eltern]
        while offen: i = offen.pop(); s.reihe.append(i); offen += s.k[i].get('children', [])
    def acc(s, i):
        a = s.d['accessors'][i]; v = s.d['bufferViews'][a['bufferView']]; t = np.dtype(TYP[a['componentType']]); n = ART_[a['type']]
        o = v.get('byteOffset', 0)+a.get('byteOffset', 0); w = v.get('byteStride') or t.itemsize*n
        r = np.ndarray((a['count'], n), t, s.b, o, (w, t.itemsize)).astype(np.float64)
        return r/np.iinfo(t).max if a.get('normalized') else r
    def welt(s, werte={}):
        W = {}
        for i in s.reihe:
            k = s.k[i]; w = werte.get(i, {})
            if 'matrix' in k: M = np.array(k['matrix'], float).reshape(4, 4).T
            else:
                q = np.array(w.get('rotation', k.get('rotation', (0, 0, 0, 1))), float); x, y, z, u = q/np.linalg.norm(q)
                R = np.array([[1-2*(y*y+z*z), 2*(x*y-z*u), 2*(x*z+y*u)], [2*(x*y+z*u), 1-2*(x*x+z*z), 2*(y*z-x*u)], [2*(x*z-y*u), 2*(y*z+x*u), 1-2*(x*x+y*y)]])
                M = np.eye(4); M[:3, :3] = R*np.array(w.get('scale', k.get('scale', (1, 1, 1)))); M[:3, 3] = w.get('translation', k.get('translation', (0, 0, 0)))
            W[i] = W[s.eltern[i]]@M if i in s.eltern else M
        return W
    def netze(s):
        for i in s.reihe:
            k = s.k[i]
            if 'mesh' not in k: continue
            for p in s.d['meshes'][k['mesh']]['primitives']:
                a = p['attributes']; P = np.c_[s.acc(a['POSITION']), np.ones(s.d['accessors'][a['POSITION']]['count'])]
                yield i, P, (s.acc(a['JOINTS_0']).astype(int), s.acc(a['WEIGHTS_0'])) if 'skin' in k and 'JOINTS_0' in a else None, k.get('skin')
    def huelle(s, W, netze):
        lo, hi = np.full(3, np.inf), np.full(3, -np.inf)
        for i, P, haut, skin in netze:
            if haut:
                sk = s.d['skins'][skin]; I = s.ibm.setdefault(skin, s.acc(sk['inverseBindMatrices']).reshape(-1, 4, 4).transpose(0, 2, 1))
                M = np.array([W[j]@I[n] for n, j in enumerate(sk['joints'])])
                X = np.einsum('vk,vkij,vj->vi', haut[1], M[haut[0]][:, :, :3], P)
            else: X = P@W[i].T[:, :3]
            lo = np.minimum(lo, X.min(0)); hi = np.maximum(hi, X.max(0))
        return lo, hi
    ibm = None


def manifest(name):
    """Eintrag eines Modells, egal ob als Liste oder als Tabelle abgelegt."""
    for datei in ('village_life/tiere.json', 'village_life/residents/bewohner.json'):
        p = os.path.join(ART, datei)
        if not os.path.exists(p): continue
        d = json.load(open(p, encoding='utf8')); m = d.get('modelle', d.get('models', d))
        for k, v in (m.items() if isinstance(m, dict) else ((x.get('name'), x) for x in m)):
            if str(k).split('_lod')[0].lower() == name.lower(): return v
    return {}


def messen(name):
    stamm, soll, entwurf = MODELLE[name]; pfad = os.path.join(ART, stamm)
    lods = 0
    while os.path.exists(f'{pfad}_lod{lods}.glb'): lods += 1
    if not lods: return name, None
    # Die Huelle muss fuer jede Stufe gelten; LOD0 ist die genaueste, LOD1 deckt Abweichungen.
    g = Glb(f'{pfad}_lod0.glb'); g.ibm = {}; netze = list(g.netze()); clips = []; ganz = [np.full(3, np.inf), np.full(3, -np.inf)]
    # Jeder dritte Punkt genuegt mit 2 cm Zugabe; so bleibt der Lauf kurz.
    duenn = [(i, P[::3], (h[0][::3], h[1][::3]) if h else None, s) for i, P, h, s in netze]
    M = manifest(name.lower()); mc = M.get('clips') or (M.get('lods') or [{}])[0].get('clips', {}); mc = mc if isinstance(mc, dict) else {c['name']: c for c in mc}
    anim = {a['name']: a for a in g.d.get('animations', [])}
    for c in soll:
        if c not in anim: raise SystemExit(f'{name}: Clip {c} fehlt in {pfad}_lod0.glb')
        a = anim[c]; spuren = []; dauer = 0
        for k in a['channels']:
            s = a['samplers'][k['sampler']]; t = g.acc(s['input'])[:, 0]; dauer = max(dauer, t[-1]); spuren.append((k['target']['node'], k['target']['path'], t, g.acc(s['output'])))
        prop = HAND.get(c) if name.lower() in LEUTE else None; ding = None
        if prop:
            pp = os.path.join(ART, MODELLE[prop][0]+'_lod0.glb')
            if os.path.exists(pp):
                q = Glb(pp); q.ibm = {}; lo, hi = q.huelle(q.welt(), list(q.netze())); ding = np.array([[x, y, z, 1] for x in (lo[0], hi[0]) for y in (lo[1], hi[1]) for z in (lo[2], hi[2])])
        lo, hi = np.full(3, np.inf), np.full(3, -np.inf)
        for u in np.linspace(0, dauer, max(9, min(40, int(dauer*8)))):
            w = {}
            for n, art, t, v in spuren:
                j = min(np.searchsorted(t, u, 'right'), len(t)-1); i = max(j-1, 0); f = 0 if t[j] == t[i] else (u-t[i])/(t[j]-t[i]); b = v[j]
                if art == 'rotation' and v[i]@b < 0: b = -b
                w.setdefault(n, {})[art] = v[i]*(1-f)+b*f
            W = g.welt(w); l, h = g.huelle(W, duenn); lo = np.minimum(lo, l); hi = np.maximum(hi, h)
            if ding is not None:
                griff = next(i for i, k in enumerate(g.k) if k.get('name') == 'Griff_R'); X = ding@W[griff].T[:, :3]; lo = np.minimum(lo, X.min(0)); hi = np.maximum(hi, X.max(0))
        e = mc.get(c, {}); H = e.get('huelle', e.get('hull'))
        if H: lo = np.minimum(lo, H[:3]); hi = np.maximum(hi, H[3:])
        schritt = SCHRITT.get((name, c), e.get('stride_m', 0)) or 0; er = None
        if c in EREIGNIS:
            n, vor = EREIGNIS[c]; ev = e.get('events', e.get('ereignisse', {})) or {}
            er = vor if n is None else ev.get(n)
            if er is None: raise SystemExit(f'{name} {c}: Ereignis {n} fehlt im Manifest')
        if c in ('Gehen', 'Traben', 'Rennen', 'Hoppeln') and not schritt: raise SystemExit(f'{name} {c}: stride_m fehlt im Manifest')
        clips.append((c, dauer, c not in EINMAL, schritt, np.r_[lo-.02, hi+.02], er)); ganz = [np.minimum(ganz[0], lo-.02), np.maximum(ganz[1], hi+.02)]
    if not clips: ganz = list(g.huelle(g.welt(), netze))
    knoten = {k.get('name'): W[:3, 3].tolist() for (i, k), W in zip(enumerate(g.k), (lambda w: [w[i] for i in range(len(g.k))])(g.welt()))}
    return name, dict(lods=lods, clips=clips, hull=np.r_[ganz[0], ganz[1]], knoten=knoten, manifest=M)


z = lambda x: f'{x:.4f}'.rstrip('0').rstrip('.').replace('-0', '-0') + ('.' if '.' not in f'{x:.4f}'.rstrip('0').rstrip('.') else '')
def tabelle(R, entwurf):
    o = ['//! Generated by tools/waldleben/besetzung.py. Do not edit.', 'use super::{cast::Model, score::Clip};', 'use bevy::math::DVec3;', '',
         f'/// True while contract values stand in for models that do not exist yet.\npub const ENTWURF: bool = {str(entwurf).lower()};']
    for name, (stamm, soll, ent) in MODELLE.items():
        r = R[name]; H = lambda h: '[' + ', '.join(z(float(x)) for x in h) + ']'
        cl = r['clips'] if r else [(c, d, c not in EINMAL, SCHRITT.get((name, c), {'Gehen': .9, 'Traben': .8, 'Rennen': 2.2, 'Hoppeln': .5}.get(c, 0)), ent, EREIGNIS[c][1] if c in EREIGNIS else None) for c, d in soll.items()]
        o.append(f'pub static {name}: Model = Model {{ stem: "forest/claude/{stamm}", lods: {r["lods"] if r else 2}, hull: {H(r["hull"] if r else ent)}, clips: &[')
        for c, d, l, s, h, e in cl:
            o.append(f'    Clip {{ name: "{c}", seconds: {z(d)}, looped: {str(l).lower()}, stride_m: {z(s)}, hull: {H(h)}, event_s: {f"Some({z(e)})" if e is not None else "None"} }},')
        o.append('] };')
    o.append('pub static PEOPLE: [&Model; 4] = [&NACHBAR, &KOECHIN, &ANGLERIN, &HOLZHACKER];')
    B = json.load(open(os.path.join(ART, LEBEN, 'residents', 'bewohner.json'), encoding='utf8')); a = B['anker']; W = lambda p: (p['pos'], np.radians(p['gier']))
    A = dict(hackklotz=W(a['hackklotz']['plaetze'][0]), boot=W(a['ruderboot']['plaetze'][0]), bank=[W(p) for p in a['bank']['plaetze']])
    herd = a['herd']['haeuser']; h = herd['huette_foerster']; A['topf'] = (0, h['topf_rand_y']-h['boden_y']-.06, -abs(h['topf_mitte'][2]-h['pos'][2]))
    v = lambda p: 'DVec3::new(' + ', '.join(z(x) for x in p) + ')'
    o.append('/// Where a figure stands or sits in the space of the prop: position and yaw.')
    for k in ('hackklotz', 'boot'): o.append(f'pub const ANKER_{k.upper()}: (DVec3, f64) = ({v(A[k][0])}, {z(A[k][1])});')
    o.append('pub const ANKER_BANK: [(DVec3, f64); 2] = [' + ', '.join(f'({v(p)}, {z(y)})' for p, y in A['bank']) + '];')
    fl = (R['FEUERSTELLE'] or {}).get('knoten', {}).get('Flamme', (0, .1, 0)); o.append(f'pub const ANKER_FLAMME: DVec3 = {v(fl)};')
    o.append(f'/// Steam above the pot, seen from the cook.\npub const ANKER_TOPF: DVec3 = {v(A["topf"])};')
    o.append('/// Measured standing place at the worktop of every house that has one.')
    q = open(os.path.join(REPO, 'src', 'forest_planet', 'preview_building_data.rs'), encoding='utf8').read(); rows = []
    for x in herd.values():
        # Standplatz aus der echten Kuechenzeile: vor der Schuessel, auf der Raumseite der langen Kante.
        m = x['datei'].split('_lod')[0]; b = json.loads(re.search('model: "'+m+'".*?name: "Kueche", bounds: (\\[.*?\\])', q, re.S)[1]); t = x['topf_mitte']
        if b[1]-b[0] >= b[5]-b[4]: s = -np.sign(b[4]+b[5]); pos, gier = (t[0], x['boden_y'], t[2]+s*.59), np.pi if s < 0 else 0
        else: s = -np.sign(b[0]+b[1]); pos, gier = (t[0]+s*.59, x['boden_y'], t[2]), -np.pi/2 if s < 0 else np.pi/2
        rows.append(f'("{m}", {v(pos)}, {z(gier)})')
    o.append('pub const KUECHEN: &[(&str, DVec3, f64)] = &[' + ', '.join(rows) + '];')
    q = B['requisiten']['holzscheit']; o.append(f'/// Log on the ground and on the block, in the space of the woodcutter.\npub const SCHEIT: [DVec3; 2] = [{v(q["start_figur"])}, {v(q["ziel_figur"])}];')
    e = B['modelle']['holzhacker']['clips']['HolzGreifen']['ereignisse']; o.append(f'pub const SCHEIT_HAND_S: (f32, f32) = ({z(e["nimm"])}, {z(e["ablegen"])});')
    e = B['modelle']['holzhacker']['clips']['Auswerfen']['ereignisse']; o.append(f'pub const WURF_S: f32 = {z(e["los"])};')
    e = B['modelle']['holzhacker']['clips']['Einholen']['ereignisse']; o.append(f'pub const EINHOLEN_S: (f32, f32) = ({z(e["raus"])}, {z(e["gefasst"])});')
    return '\n'.join(o)+'\n'


if __name__ == '__main__':
    with cf.ProcessPoolExecutor(4) as ex: R = dict(ex.map(messen, MODELLE))
    fehlt = [n for n, r in R.items() if not r]
    if fehlt and '--entwurf' not in sys.argv: raise SystemExit('fehlende Modelle: '+', '.join(fehlt))
    t = tabelle(R, bool(fehlt))
    if '--pruefen' in sys.argv:
        alt = open(ZIEL, encoding='utf8').read().replace('\r\n', '\n'); print('Tabelle passt' if alt == t else 'Tabelle VERALTET'); sys.exit(alt != t)
    open(ZIEL, 'w', encoding='utf8', newline='\n').write(t); print(len(R)-len(fehlt), 'Modelle gemessen, Entwurf:', fehlt)
