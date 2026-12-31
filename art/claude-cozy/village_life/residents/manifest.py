"""Schreibt bewohner.json aus den fertigen GLBs: Dateien, Clips, Huellen, Anker. python manifest.py"""
import hashlib, os, re, subprocess, sys, glob
from concurrent.futures import ProcessPoolExecutor
sys.dont_write_bytecode = True
from glblauf import *
from clips import CLIPS, EREIGNISSE, LINKS, KLOTZ, TOPF, SCHEIT, AXT, BANK, BOOT, HOCH
FIGUREN = ['holzhacker', 'anglerin', 'koechin', 'nachbar']; D = os.path.join(HIER, '..', '..', 'villages'); RAND = .015
def alle_punkte(d, acc): return {d['materials'][p['material']]['name']: acc(p['attributes']['POSITION']).astype(float) for m in d['meshes'] for p in m['primitives']}
def gebaeude():
    """Kollisionskoerper je Haus aus der eingecheckten Rust-Tabelle (Sparse-Checkout: ueber git gelesen)"""
    s = subprocess.run(['git', 'show', 'HEAD:src/forest_planet/preview_building_data.rs'], cwd=HIER, capture_output=True, check=True).stdout.decode('utf8'); O = {}
    for b in s.split('CabinData {')[2:]:
        O[re.search(r'model: "([^"]+)"', b)[1].split('/')[-1]] = [(n, [float(x) for x in v.split(',')]) for n, v in re.findall(r'BoxData \{ name: "([^"]+)", bounds: \[([^\]]+)\]', b)]
    return O
def raumseite(b):
    """Richtung von der Zeile in den Raum: quer zur langen Kante, zur Hausmitte"""
    x0, x1, _, _, z0, z1 = b; return (0, -math.copysign(1, z0+z1)) if x1-x0 > z1-z0 else (-math.copysign(1, x0+x1), 0)
def anker():
    """alle Lagen aus den vorhandenen GLBs gemessen; gier in Grad um +Y, Figur blickt bei 0 nach -Z"""
    f = lambda n: lies(os.path.join(D, 'details', n+'_lod0.glb')); r = lambda *v: [round(float(x), 4) for x in v]; O = {}
    d, acc = f('hackklotz'); M = alle_punkte(d, acc); H = M['Putz_Hirnholz']; oben = H[(np.hypot(H[:, 0], H[:, 2]) < .27) & (H[:, 1] > .3)][:, 1].max(); y = .500; schlag = A([.13, y, .17]); o = schlag-KLOTZ; O['hackklotz'] = dict(datei='villages/details/hackklotz_lod0.glb', plaetze=[dict(pos=r(o[0], 0, o[2]), gier=0, clips=['Hacken', 'Ausruhen', 'HolzGreifen'])], schlagpunkt=r(*schlag), oberkante_gemessen=round(float(oben), 4), hinweis='Im Modell steckt bereits ein Beil; der Schlagpunkt liegt 14 cm daneben.')
    d, acc = f('bank'); K = {n['name']: n['translation'] for n in d['nodes'] if n['name'].startswith('Anker_Sitz')}; y = alle_punkte(d, acc)['Holz2'][:, 1].max(); O['bank'] = dict(datei='villages/details/bank_lod0.glb', sitzhoehe=round(float(y), 4), plaetze=[dict(name=k, pos=r(v[0], 0, -.10), gier=0, clips=['Sitzen', 'SitzenReden']) for k, v in sorted(K.items())])
    d, acc = f('ruderboot'); W = alle_punkte(d, acc)['Wood']; m = W[(W[:, 2] > -.1) & (W[:, 2] < .4)]; O['ruderboot'] = dict(datei='villages/details/ruderboot_lod0.glb', sitzhoehe=round(float(m[:, 1].max()), 4), plaetze=[dict(name='Mittelducht', pos=r(0, m[:, 1].max()-BOOT, (m[:, 2].min()+m[:, 2].max())/2), gier=0, clips=['AngelnSitzen', 'EinholenSitzen', 'AuswerfenSitzen'])], hinweis='Blick zum Bug (-Z), Figur sitzt zwischen den liegenden Riemen.')
    d, acc = f('steg'); W = alle_punkte(d, acc); kante = min(W['Wood'][:, 2].min(), W['Holz2'][:, 2].min()); O['steg'] = dict(datei='villages/details/steg_lod0.glb', laufflaeche=round(float(W['Wood'][:, 1].max()), 4), kante_z=round(float(kante), 4), plaetze=[dict(name='Kante', pos=r(0, W['Wood'][:, 1].max(), kante+.248), gier=0, clips=['Angeln', 'Einholen', 'Auswerfen'])])
    d, acc = f('holzlager'); W = alle_punkte(d, acc); vz = W['WoodDark'][:, 2].min(); O['holzlager'] = dict(datei='villages/details/holzlager_lod0.glb', plaetze=[dict(name='davor', pos=r(.25, 0, vz-.42), gier=180, clips=['Stehen', 'Umschauen', 'Ausruhen'])])
    O['herd'] = dict(hinweis='In den Haeusern gibt es keinen Herd und keinen Kochtopf. Gemessen ist die Kupferschuessel auf der Kuechenzeile; Loeffelclips passen dort hinein. huette_ausguck hat keine Kueche.', haeuser={})
    G = gebaeude()
    for h in ('foerster', 'baecker', 'weber', 'fischer', 'kraeuter'):
        kz = [b for n, b in G['huette_'+h] if n == 'Kueche'][0]; nx, nz = raumseite(kz)
        d, acc = lies(os.path.join(D, 'haeuser', f'huette_{h}_lod0.glb')); C = alle_punkte(d, acc)['Copper']; C = C[(C[:, 1] > 1.2) & (C[:, 1] < 1.5)]
        if h == 'baecker': C = C[C[:, 0] > 0]
        if h == 'fischer': C = C[C[:, 0] > 1.8]
        lo, hi = C.min(0), C.max(0); c = (lo+hi)/2; 
        boden = lo[1]-TOPF[1]; p = A([c[0], boden, c[2]])+A([nx, 0, nz])*-TOPF[2]; O['herd']['haeuser']['huette_'+h] = dict(datei=f'villages/haeuser/huette_{h}_lod0.glb', topf_mitte=r(c[0], lo[1], c[2]), topf_rand_y=round(float(hi[1]), 4), topf_radius_aussen=round(float((hi[0]-lo[0])/2), 4), boden_y=round(float(boden), 4), kuechenzeile=r(*kz), pos=r(*p), gier=round(math.degrees(math.atan2(nx, nz)), 1), clips=['Ruehren', 'Abschmecken'])
    return O
def huellen(a):
    pfad, clip, prop = a; m = Modell(pfad); Z = m.zeiten(clip); Z = np.unique(np.concatenate([Z, (Z[1:]+Z[:-1])/2])); lo, hi = np.full(3, 9.), np.full(3, -9.); lp, hp = lo.copy(), hi.copy(); X = Modell(os.path.join(HIER, prop+'_lod0.glb')).P if prop else None
    for z in np.array_split(Z, max(1, len(Z)//12)):
        q, p = m.knoten(clip, z); H = m.haut(q, p); lo = np.minimum(lo, H.min((0, 1))); hi = np.maximum(hi, H.max((0, 1)))
        if prop: g = m.ix['Griff_R']; Y = qv(q[:, None, g], X[None])+p[:, None, g]; lp = np.minimum(lp, Y.min((0, 1))); hp = np.maximum(hp, Y.max((0, 1)))
    return pfad, clip, np.minimum(lo, lp) if prop else lo, np.maximum(hi, hp) if prop else hi, lo, hi
def sha(p): return hashlib.sha256(open(p, 'rb').read()).hexdigest()
def haupt():
    r = lambda v: [round(float(x), 4) for x in v]; fig = [f for f in FIGUREN if os.path.exists(os.path.join(HIER, f'{f}_lod2.glb'))]; J = [(os.path.join(HIER, f'{f}_lod{l}.glb'), c, k[4]) for f in fig for l in (0, 1, 2) for c, k in CLIPS.items()]
    with ProcessPoolExecutor(4) as ex: E = {(p, c): x for p, c, *x in ex.map(huellen, J)}
    B = dict(ticket='E331', einheit='m', achsen='+Y oben, -Z vorn, +X rechts, Boden y=0', copyright='Eigene Originalmodelle, keine fremden Quellen', griff='Requisite mit Einheitstransform an Griff_R oder Griff_L haengen; Ursprung = Griffpunkt, +Y = Daumenseite entlang des Stiels, -Z = ueber die Knoechel. Griff_R und Griff_L sind je Clip animiert.', huelle_rand_m=RAND, modelle={}, requisiten={}, anker=anker())
    for f in fig:
        M = dict(lod=[], clips={}); g = None
        for l in (0, 1, 2):
            p = os.path.join(HIER, f'{f}_lod{l}.glb'); m = Modell(p); M['lod'].append(dict(datei=os.path.basename(p), sha256=sha(p), bytes=os.path.getsize(p), dreiecke=len(m.T), punkte=len(m.P), gelenke=len(m.gel))); q, x = m.knoten('Stehen', [0.]); M['hoehe'] = round(float(m.haut(q, x)[..., 1].max()), 4) if l == 0 else M['hoehe']
        import figuren as leute; M['titel'] = leute.MASSE[f]['titel']
        for c, (_, dauer, fps, loop, pr, pl) in CLIPS.items():
            e = [E[os.path.join(HIER, f'{f}_lod{l}.glb'), c] for l in (0, 1, 2)]; lo = np.min([x[0] for x in e], 0)-RAND; hi = np.max([x[1] for x in e], 0)+RAND; M['clips'][c] = dict(sekunden=dauer, schleife=loop, stride_m=round(leute.MASSE[f].get('schritt', .60), 4) if c == 'Gehen' else 0, ereignisse=EREIGNISSE.get(c, {}), requisite=dict(rechts=pr, links=pl), linke_hand_am_gegenstand=LINKS.get(c, []), huelle=r([*lo, *hi]), huelle_koerper=r([*(np.min([x[2] for x in e], 0)-RAND), *(np.max([x[3] for x in e], 0)+RAND)])); g = (lo, hi) if g is None else (np.minimum(g[0], lo), np.maximum(g[1], hi))
        M['huelle_gesamt'] = r([*g[0], *g[1]]); B['modelle'][f] = M
    for p in ('axt', 'holzscheit', 'holzscheit_halb', 'kochloeffel', 'angelrute', 'schwimmer', 'feuerstelle'):
        S = []; H = []
        for l in (0, 1, 2):
            q = os.path.join(HIER, f'{p}_lod{l}.glb')
            if os.path.exists(q): m = Modell(q); S.append(dict(datei=os.path.basename(q), sha256=sha(q), bytes=os.path.getsize(q), dreiecke=len(m.T))); H.append((m.P.min(0), m.P.max(0))); K = {n['name']: r(n['translation']) for n in m.d['nodes'][1:]}
        B['requisiten'][p] = dict(lod=S, knoten=K, huelle=r([*(np.min([h[0] for h in H], 0)-.002), *(np.max([h[1] for h in H], 0)+.002)]))
    B['requisiten']['holzscheit'].update(start_figur=r(SCHEIT['boden']), ziel_figur=r(KLOTZ+A([0, SCHEIT['l']/2+.002, 0])), hinweis='aufrecht, Mitte des Scheits in Figurkoordinaten; bis "nimm" und ab "ablegen" lose zeigen, dazwischen an Griff_R'); json.dump(B, open(os.path.join(HIER, 'bewohner.json'), 'w', encoding='utf8'), indent=1, ensure_ascii=False); print('bewohner.json', fig, {f: B['modelle'][f]['huelle_gesamt'] for f in fig})
if __name__ == '__main__': haupt()
