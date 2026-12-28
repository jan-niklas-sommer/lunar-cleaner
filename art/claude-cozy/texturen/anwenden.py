"""Texturiert Gebaeude (in place) und Baeume (art/vegetation -> art/claude-cozy/vegetation). python -B anwenden.py [filter ...]; schreibt messwerte.json"""
import concurrent.futures as cf
from auflegen import *
CO = os.path.dirname(HIER); INF = os.path.join(CO, 'infrastructure'); ART_ = os.path.dirname(CO); VEG = os.path.join(CO, 'vegetation')
HOLZ, STEIN = {'Wood', 'Holz2', 'WoodDark'}, {'Stone', 'StoneDark', 'Basalt', 'Fels', 'FelsBlau', 'FelsWarm'}
ENDE = dict(Hirnholz='hirnholz', Fenster='fenster', Stoff='stoff', Schindel='schindel', Schindelfeld='schindelfeld', Email='email')
FEST = {**{k: 'holz' for k in HOLZ}, **{k: 'stein' for k in STEIN}, **{k: 'metall' for k in ('Steel', 'Copper', 'Brass', 'Trim')}, **{k: 'stoff' for k in ('Fabric', 'FabricShade', 'FabricTeal', 'Fleece', 'Leather')}, **{k: 'moos' for k in ('Moos', 'Moss', 'Meadow')}, 'Putz': 'putz', 'Snow': 'schnee', 'Ice': 'eis', 'IceDeep': 'eis', 'Crystal': 'eis', 'Lava': 'lava', 'LavaHell': 'lava', 'PV': 'solar', 'PV2': 'solar', 'DachRot': 'schindelfeld', 'DachTeal': 'schindelfeld', 'DachSenf': 'schindelfeld'}
LACK = {'Paint', 'Mustard', 'Cream', 'Shade', 'Accent', 'Tank', 'TankDeep', 'Himmel', 'HimmelTief', 'Orange', 'Violet', 'Plum'}
OHNE = {'Suppe', 'SuppeHell', 'Screen', 'Glass', 'Lamp', 'Glow', 'Amber', 'Mint', 'Dark', 'Rubber', 'Sole', 'Visor', 'VisorHell', 'collider_hidden'}     # Anzeigen, Leuchten, Gummi bleiben glatt
def regel_bau(gruppe):
    def f(n):
        if gruppe == 'hangar' and n.startswith('Dach'): return 'email'                       # gewoelbtes Wellblech, keine Schindeln
        if n in FEST: return FEST[n]
        if n in LACK: return 'lackholz' if gruppe == 'base' else 'email'
        if n in OHNE or n.startswith('E15'): return None
        return ENDE[n.rsplit('_', 1)[1]]
    return f
LAUB = dict(needle='nadelzweig', birch='birkenlaub', oak='eichenlaub', willow='weidenlaub'); RINDE = dict(birch='rinde_birke', oak='rinde_eiche', willow='rinde_eiche', dead='rinde_eiche')
def regel_baum(n):
    a, _, b = n.partition('_')
    if a == 'bark': return 'rinde_kiefer'
    if a == 'wood': return 'hirnholz'
    if n == 'dead_cut': return 'hirnholz'
    if a == 'needle' or b in ('deep', 'gold', 'leaf', 'light', 'mid') or n == 'none': return LAUB[a]
    return RINDE[a]
ZIEL = dict(birch_mark=('birch_cream', .80), birch_shade=('birch_cream', .45), birch_lichen=('birch_cream', .5), oak_bark_shade=('oak_bark', .85), oak_tip=('oak_bark', .85), willow_bark_shade=('willow_bark', .8), willow_tip=('willow_bark', .7), dead_shade=('dead_bark', .75), dead_worn=('dead_bark', .65), bark_shadow=('bark', .75), bark_light=('bark', .75), bark_dark=('bark', .75))
def baum(rel):
    q = os.path.join(ART_, 'vegetation', rel); z = os.path.join(VEG, rel); F = {m['name']: m['pbrMetallicRoughness'].get('baseColorFactor', [1]*4) for m in load(q)[0]['materials']}
    def farbe(n, f):
        if n in ZIEL and ZIEL[n][0] in F: g, t = ZIEL[n]; return [a*(1-t)+b*t for a, b in zip(f, F[g])]                # Farbfelder der Rinde uebernimmt die Textur
        return f
    return rel, auflegen(q, z, regel_baum, '../../texturen', 1., farbe, samen=rel.split('_lod')[0])
def bau(rel):
    p = os.path.join(INF, rel); g = rel.split('/')[0]; a = os.path.join(ART_, 'infrastructure', rel); K = set()
    if os.path.exists(a): D = load(a)[0]; K = {k for i, k in paths(D).items() if 'mesh' in D['nodes'][i]}; E = load(p)[0]; K = {k for i, k in paths(E).items() if k in K and 'mesh' in E['nodes'][i]}
    return rel, auflegen(p, p, regel_bau(g), '../'*rel.count('/')+'../texturen', .5 if g == 'supply' else 1., festlassen=lambda k: k in K, samen=g)
def liste():
    B = [os.path.relpath(os.path.join(w, f), INF).replace('\\', '/') for g in ('base', 'workshop', 'hangar', 'supply') for w, _, F in os.walk(os.path.join(INF, g)) for f in sorted(F) if f.endswith('.glb')]
    V = [f'{g}/{f}' for g in ('conifers', 'trees', 'rocks-deadwood') for f in sorted(os.listdir(os.path.join(ART_, 'vegetation', g))) if f.endswith('.glb') and (g != 'rocks-deadwood' or f.startswith(('fallen_log', 'root_stump')))]
    return [('bau', b) for b in B]+[('baum', v) for v in V]
def los(j): return j[0], *(bau if j[0] == 'bau' else baum)(j[1])
if __name__ == '__main__':
    J = [j for j in liste() if len(sys.argv) < 2 or any(a in j[0]+':'+j[1] for a in sys.argv[1:])]; J.sort(key=lambda j: 'lod0' not in j[1]); p = os.path.join(HIER, 'messwerte.json'); M = json.load(open(p, encoding='utf-8')) if os.path.exists(p) else {}
    with cf.ProcessPoolExecutor(min(6, len(J))) as ex:
        for a, r, s in ex.map(los, J): M[('infrastructure/' if a == 'bau' else 'vegetation/')+r] = s
    json.dump({k: M[k] for k in sorted(M)}, open(p, 'w', encoding='utf-8', newline='\n'), indent=1); print(len(J), 'Modelle texturiert')
