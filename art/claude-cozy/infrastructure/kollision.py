"""Kollisionskoerper und Tueren der Gebaeude, gegen die Modelle geprueft. python -B kollision.py -> kollision.json, review/kollision.jpg
Kaesten: (x0, x1, y0, y1, z0, z1), Zylinder: (x, z, r, y0, y1). Modellraum des GLB, Meter, +Y oben, -Z vorn."""
import json, math, os, sys
from plan import proben, np, load, matrizen, paths, acc
from PIL import Image, ImageDraw
H = os.path.dirname(os.path.abspath(__file__)); RS = .35                                          # Radius der Spielfigur wie in src/game/home_base.rs
def spiegel(n, a, b, c, d, e, f): return {n+'_L': (-b, -a, c, d, e, f), n+'_R': (a, b, c, d, e, f)}
W0, W1 = 2.80, 5.50
BASIS = dict(Boden=(-6., 6., -.30, 2.80, -7., 7.), **spiegel('Wand_vorn', 1.30, 6.10, W0, W1, -5.62, -5.18), Sturz_Portal=(-1.30, 1.30, 5.20, W1, -5.62, -5.18), Wand_hinten=(-6.10, 6.10, W0, W1, 6.62, 7.02),
 **spiegel('Wand_seite_vorn', 5.62, 6.02, W0, W1, -5.62, -3.93), **spiegel('Wand_seite_hinten', 5.62, 6.02, W0, W1, -1.97, 7.02), **spiegel('Sturz_Seitentuer', 5.62, 6.02, 4.95, W1, -3.93, -1.97),
 Schlaf_Wand_links=(1.38, 1.53, W0, 5.25, 2.80, 6.62), Schlaf_Wand_vorn_links=(1.38, 1.93, W0, 5.25, 2.80, 3.00), Schlaf_Wand_vorn_rechts=(2.86, 5.62, W0, 5.25, 2.80, 3.00), Sturz_Schlafzimmer=(1.93, 2.86, 4.88, 5.25, 2.80, 3.00), Pfosten_Halle=(-1.64, -1.36, W0, 5.25, 2.74, 3.02),
 Kamin=(-1.36, 1.36, W0, 8., 3.72, 6.62), Kamin_Vorplatte=(-1.45, 1.45, W0, 2.92, 3.45, 3.72), Kueche_Zeile=(-5.62, -1.50, W0, 3.80, 5.86, 6.62), Kueche_Insel=(-5.45, -3.40, W0, 3.80, 4.03, 4.92), Regal=(3.35, 5.48, W0, 4.85, 2.40, 2.80), Leiter=(-4.92, -4.32, W0, 5.45, 1.88, 2.38), Bank_Garderobe=(-5.62, -5.22, W0, 4.60, -5.05, -4.10), Kiste=(4.80, 5.50, W0, 3.95, -5.18, -4.38),
 Kommode=(4.38, 5.62, W0, 3.80, 3.00, 3.58), Bett_L=(1.78, 3.05, W0, 3.75, 4.35, 6.62), Bett_R=(4.18, 5.45, W0, 3.75, 4.35, 6.62), Nachttisch=(3.25, 3.97, W0, 3.70, 6.03, 6.62), Holzstapel=(-5.68, -3.85, W0, 3.65, -6.28, -5.62), **spiegel('Blumenkasten', 3.00, 4.45, 3.20, 3.75, -5.95, -5.62),
 **spiegel('Gelaender_vorn', 2.05, 6.05, W0, 3.85, -7.10, -6.96), **spiegel('Gelaender_seite', 5.94, 6.08, W0, 3.85, -7.10, -5.62), **spiegel('Pfosten_aussen', 5.47, 5.83, W0, 5.30, -6.86, -6.50), **spiegel('Pfosten_innen', 2.22, 2.52, W0, 5.30, -6.86, -6.56))
RUND = dict(Weltkugel=(0., -1.25, 1.50, W0, 6.10), Lavatopf=(4.45, -6.22, .62, W0, 3.75), Fass=(4.50, -4.86, .29, W0, 3.60), Esstisch=(-4.02, .28, .68, W0, 3.60), Hocker_0=(-4.32, -.64, .23, W0, 3.35), Hocker_1=(-4.80, .88, .23, W0, 3.35), Hocker_2=(-3.20, .85, .23, W0, 3.35), Sessel_0=(4.88, -.45, .56, W0, 3.95), Sessel_1=(4.76, 1.13, .60, W0, 3.95), Beistelltisch=(4.96, .35, .29, W0, 3.40))
RAMPE = dict(oben=[0, 2.80, -7.0], unten=[0, -.10, -17.0], breite=4.0, gelaender_hoehe=1.05, gelaender_x=[-2.08, 2.08])
# Knoten: (Winkel geschlossen, Winkel offen, Winkel im GLB) in Grad um lokal +Y, dazu Versatz des Gelenks in Offenstellung (x, z): das Blatt haengt in Wandmitte und rueckt beim Oeffnen von der Leibung ab
VS = .11
TUEREN = {'Haustuer_0': (0, -98.55, -98.55, (0, 0)), 'Haustuer_1': (0, 98.55, 98.55, (0, 0)), 'Seitentuer_L_0': (-90, 0, -90, (0, VS)), 'Seitentuer_L_1': (-90, -180, -90, (0, -VS)), 'Seitentuer_R_0': (-90, -180, -90, (0, VS)), 'Seitentuer_R_1': (-90, 0, -90, (0, -VS)), 'Schlafzimmertuer': (0, 145, 100.27, (0, 0))}
WERK = dict(Wand_hinten=(-26.45, -6.70, 2.55, 9.37, -7.38, -7.02), Wand_aussen=(-26.66, -26.22, 2.55, 9.37, -7.38, 6.25)); HANG = dict(Wand_hinten=(-35.32, -6.70, -.40, 3.42, -6.32, -6.02), Wand_innen=(-7.05, -6.66, -.10, 3.42, -6.32, 6.05), Wand_aussen=(-35.36, -34.98, -.40, 3.42, -6.32, 6.05))
def in_kasten(Q, k, r=0.): a, b, c, d, e, f = k; return (Q[:, 0] > a-r) & (Q[:, 0] < b+r) & (Q[:, 1] > c-r) & (Q[:, 1] < d+r) & (Q[:, 2] > e-r) & (Q[:, 2] < f+r)
def in_rund(Q, k, r=0.): x, z, R, c, d = k; return (np.hypot(Q[:, 0]-x, Q[:, 2]-z) < R+r) & (Q[:, 1] > c-r) & (Q[:, 1] < d+r)
def blatt(D, B, n):
    i = [j for j, q in enumerate(D['nodes']) if q['name'] == 'Art / '+n][0]; X = np.concatenate([acc(D, B, p['attributes']['POSITION']) for p in D['meshes'][D['nodes'][i]['mesh']]['primitives']]); k = [q for q in D['nodes'] if q['name'] == n][0]; return np.array(k['translation'], float), k['rotation'], X.min(0), X.max(0)
def dreh(p, g): c, s = math.cos(math.radians(g)), math.sin(math.radians(g)); return np.stack([c*p[..., 0]+s*p[..., 2], p[..., 1], -s*p[..., 0]+c*p[..., 2]], -1)
def pruefe():
    F = []; g = os.path.join(H, 'base/models/homebase_lod0.glb'); D, B = load(g); Q = proben(g, 2.95, 4.60, lambda p: 'tuer_' in p or 'tuer/' in p or 'mmertuer' in p, 900); Q = Q[(np.abs(Q[:, 0]) < 5.95) & (Q[:, 2] > -7.02) & (Q[:, 2] < 6.95)]; d = np.zeros(len(Q), bool)
    for n, k in BASIS.items():
        if n != 'Boden': d |= in_kasten(Q, (k[0], k[1], -9, 99, *k[4:]), .20)                       # ueber einem Collider (Topfregal, Ofenrohr) kommt niemand hin; Vorhaenge haengen dicht an der Wand
    for k in RUND.values(): d |= in_rund(Q, (*k[:3], -9, 99), .12)
    R = Q[~d]; print('Modellflaeche in Koerperhoehe ohne Collider: %.2f %%' % (100*len(R)/len(Q)))
    if len(R): z, c = np.unique(np.round(R[:, [0, 2]]*2)/2, axis=0, return_counts=True); print('  Stellen', [(a.tolist(), int(b)) for a, b in sorted(zip(z, c), key=lambda t: -t[1])[:8]])
    if len(R) > .004*len(Q): F.append('Flaechen ohne Collider')
    V = proben(g, 2.75, 5.6, lambda p: False, 300)
    for n, k in list(BASIS.items())[1:]:
        if in_kasten(V, k).sum() < 15: F.append('leerer Kasten '+n)
    for n, k in RUND.items():
        if in_rund(V, k).sum() < 15: F.append('leerer Zylinder '+n)
    T = {}; M = proben(g, 2.86, 4.9, lambda p: 'tuer' in p and 'Kamin' not in p, 900)
    for n, (zu, auf, lage, vs) in TUEREN.items():
        p, q, lo, hi = blatt(D, B, n); ist = math.degrees(2*math.atan2(q[1], q[3])); soll = lage
        if abs((ist-soll+180) % 360-180) > .1: F.append(f'{n}: Lage {ist:.2f} statt {soll}')
        eng = 0
        for t in np.linspace(0, 1, 25): L = dreh(M-p-np.array([vs[0], 0, vs[1]])*t, -(zu+(auf-zu)*t)); weit = np.abs(L[:, 0]) > .10; eng = max(eng, int((weit & (L[:, 0] > lo[0]+.01) & (L[:, 0] < hi[0]-.01) & (np.abs(L[:, 2]) < .045) & (L[:, 1] > lo[1]+.01) & (L[:, 1] < hi[1]-.01)).sum()))
        if eng > 3: F.append(f'{n}: Schwenk trifft Modell ({eng} Punkte)')
        T[n] = dict(knoten=n, gelenk=[round(float(x), 3) for x in p], achse=[0, 1, 0], winkel_geschlossen=zu, winkel_offen=auf, versatz_offen=[vs[0], 0, vs[1]], winkel_im_glb=lage, blatt_lokal=dict(min=[round(float(x), 3) for x in (lo[0], lo[1], -.045)], max=[round(float(x), 3) for x in (hi[0], hi[1], .045)]), dauer_s=.65, kurve='kubisch sanft (3t²-2t³)', schwenk_frei=eng <= 3)
    s = .05; gx = np.arange(-6.6, 6.61, s); gz = np.arange(-9, 7.2, s); X, Z = np.meshgrid(gx, gz); G = np.stack([X.ravel(), np.zeros(X.size), Z.ravel()], 1)
    def frei(offen):
        zu = np.zeros(len(G), bool); K = [k for n, k in BASIS.items() if n != 'Boden' and k[2] < 4.6 and k[3] > 3.15]; K += [(-6.7, -2.0, 2.8, 4, -9, -7.05), (2.0, 6.7, 2.8, 4, -9, -7.05)]
        for a, b, c, d_, e, f in K: zu |= np.hypot(np.maximum(np.maximum(a-G[:, 0], G[:, 0]-b), 0), np.maximum(np.maximum(e-G[:, 2], G[:, 2]-f), 0)) < RS
        for x, z, r, c, d_ in RUND.values(): zu |= np.hypot(G[:, 0]-x, G[:, 2]-z) < r+RS
        for n, t in T.items():
            o = offen or 'Seiten' not in n; w = t['winkel_offen'] if o else t['winkel_geschlossen']; L = dreh(G-np.array(t['gelenk'])-np.array(t['versatz_offen'])*o, -w); a, b = t['blatt_lokal']['min'], t['blatt_lokal']['max']; zu |= np.hypot(np.maximum(np.maximum(a[0]-L[:, 0], L[:, 0]-b[0]), 0), np.maximum(np.abs(L[:, 2])-.045, 0)) < RS
        fr = ~zu.reshape(X.shape); E = np.zeros_like(fr); E[np.abs(gz+8.5).argmin(), np.abs(gx).argmin()] = True
        while True:
            N = E.copy(); N[1:] |= E[:-1]; N[:-1] |= E[1:]; N[:, 1:] |= E[:, :-1]; N[:, :-1] |= E[:, 1:]; N &= fr
            if (N == E).all(): return fr, E
            E = N
    ZIEL = dict(Halle=(0, 1), Kueche=(-3, 5.4), Kaminplatz=(0, 3.1), Esstisch=(-2.8, 0), Leseecke=(3.6, .4), Werkbankplatz=(-4.6, -4.5), Schlafzimmer=(3.6, 5), Seitentuer_L_innen=(-4.6, -2.95), Seitentuer_R_innen=(4.6, -2.95)); WEG = {}
    fa, ea = frei(True); fz, ez = frei(False); an = lambda E, p: bool(E[np.abs(gz-p[1]).argmin(), np.abs(gx-p[0]).argmin()])
    for n, p in ZIEL.items(): WEG[n] = an(ez, p)
    for n, x in (('Durchgang_L_offen', -6.45), ('Durchgang_R_offen', 6.45)): WEG[n] = an(ea, (x, -2.95))
    if an(ez, (-6.45, -2.95)) or an(ez, (6.45, -2.95)): F.append('geschlossene Seitentuer undicht')
    F += [f'Weg versperrt: {n}' for n, v in WEG.items() if not v]; starts = {f'({x}, {z})': bool(fz[np.abs(gz-z).argmin(), np.abs(gx-x).argmin()]) for x, z in ((-1.2, 2), (1.2, 2), (0, 2), (-1.2, -2), (1.2, -2), (-1.2, .9), (1.2, .9), (-2.2, -3), (2.2, -3))}
    U = {}
    for gr, f, K, y0, y1 in (('workshop', 'workshop/workshop_{}_lod0.glb', WERK, 3., 4.5), ('hangar', 'hangar/hangar_{}.glb', HANG, .1, 1.7)):
        for v in ('left', 'right')+(('rear_left', 'rear_right') if gr == 'hangar' else ()):
            m = 'right' in v; dx, dz = (6., 13.99) if 'rear' in v else (0, 0); K_ = {n: (k[0]+dx, k[1]+dx, k[2], k[3], k[4]+dz, k[5]+dz) for n, k in K.items()}; kk = {n: ((-b, -a, *r) if m else (a, b, *r)) for n, (a, b, *r) in K_.items()}; q = proben(os.path.join(H, f.format(v)), y0, y1, lambda p: 'section' in p, 150); leer = [n for n, k in kk.items() if in_kasten(q, k).sum() < 200]; F += [f'{gr}_{v}: {n} leer' for n in leer]
            C = {}; DD, BB = load(os.path.join(H, f.format(v)))
            for n in DD['nodes']:
                if n['name'].startswith('COL_') and 'mesh' in n: P = np.concatenate([acc(DD, BB, p['attributes']['POSITION']) for p in DD['meshes'][n['mesh']]['primitives']]); C[n['name']] = dict(min=P.min(0).round(3).tolist(), max=P.max(0).round(3).tolist())
            U[f'{gr}_{v}'] = dict(vorhandene_collider=C, sichtbare_waende_ohne_collider={n: dict(min=[k[0], k[2], k[4]], max=[k[1], k[3], k[5]]) for n, k in kk.items()}, clips=[a['name'] for a in DD.get('animations', []) if 'oor' in a['name'] or 'ift' in a['name']])
            C2 = json.loads(json.dumps(U[f'{gr}_{v}']))
            def rund(o): return round(o, 3) if isinstance(o, float) else {k: rund(x) for k, x in o.items()} if isinstance(o, dict) else [rund(x) for x in o] if isinstance(o, list) else o
            U[f'{gr}_{v}'] = rund(C2)
    J = dict(einheit='Meter, Modellraum des GLB, +Y oben, -Z vorn', spielerradius=RS, homebase=dict(kaesten={n: dict(min=[k[0], k[2], k[4]], max=[k[1], k[3], k[5]]) for n, k in BASIS.items()}, zylinder={n: dict(mitte=[k[0], k[1]], radius=k[2], y=[k[3], k[4]]) for n, k in RUND.items()}, rampe=RAMPE, tueren=T, wege=WEG, startplaetze_frei=starts), nebengebaeude=U, fehler=F); json.dump(J, open(os.path.join(H, 'kollision.json'), 'w', encoding='utf-8', newline='\n'), indent=1, ensure_ascii=False)
    S = 60; im = Image.new('RGB', (int(13.4*S), int(16.4*S)), (246, 248, 250)); d = ImageDraw.Draw(im, 'RGBA'); c = lambda x, z: ((x+6.7)*S, (z+9.1)*S)
    for j, i in zip(*np.where(ez)): x, y = c(gx[i], gz[j]); d.rectangle((x-1.5, y-1.5, x+1.5, y+1.5), (150, 215, 170))
    for x, z in Q[::3][:, [0, 2]]: im.putpixel(tuple(int(v) for v in c(x, z)), (70, 70, 80))
    for n, k in list(BASIS.items())[1:]:
        if k[2] < 4.5: d.rectangle((*c(k[0], k[4]), *c(k[1], k[5])), (220, 90, 50, 70), (200, 60, 30), 2)
    for x, z, r, *_ in RUND.values(): d.ellipse((*c(x-r, z-r), *c(x+r, z+r)), (60, 120, 220, 70), (40, 90, 200), 2)
    for n, t in T.items():
        for w, f in ((t['winkel_geschlossen'], (230, 160, 20)), (t['winkel_offen'], (120, 60, 200))): a, b = t['blatt_lokal']['min'], t['blatt_lokal']['max']; e = dreh(np.array([[a[0], 0, 0], [b[0], 0, 0]]), w)+np.array(t['gelenk'])+np.array(t['versatz_offen'])*(w == t['winkel_offen']); d.line([c(*e[0, [0, 2]]), c(*e[1, [0, 2]])], f, 5)
    im.save(os.path.join(H, 'review/base/kollision.jpg'), quality=88); print('Wege', WEG); print('Startplaetze', starts); print('Fehler', F or 'keine'); return F
if __name__ == '__main__': sys.exit(bool(pruefe()))
