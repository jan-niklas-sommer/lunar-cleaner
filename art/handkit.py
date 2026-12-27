"""Zusatz zu meshkit fuer Handgeraete: gebaut wird in Dezimetern (10-fach), gespeichert in Metern."""
import copy, os, sys
from meshkit import *

MATS = {
 'Paint': ('C8553A', .0, .45), 'Cream': ('F1E4CB', .0, .5), 'Trim': ('3A3F49', .0, .72), 'Dark': ('1D2027', .0, .85), 'Steel': ('8D97A1', .55, .42), 'Iron': ('59616C', .6, .5), 'Edge': ('CBD3D8', .7, .28),
 'Accent': ('C8553A', .0, .5), 'Wood': ('B87B4B', .0, .7), 'Leather': ('8A4F33', .0, .8), 'Copper': ('C27A4E', .6, .38), 'Brass': ('D9A94E', .6, .36), 'Flint': ('46536B', .0, .24), 'FlintLight': ('7F93A8', .0, .3), 'Rind': ('E6DAC3', .0, .92),
 'Plum': ('82506F', .0, .45), 'Basalt': ('4B4A55', .0, .78), 'Lava': ('FF6A1C', .0, .4, dict(glow=.85)), 'Tanne': ('3F7F5E', .0, .45), 'Bamboo': ('DDB362', .0, .5), 'Himmel': ('3E6CB5', .0, .38), 'Nuss': ('7E4B33', .0, .42), 'Moss': ('6C9A5B', .0, .48), 'Fuel': ('E8741A', .0, .35, dict(glow=.15)), 'Tank': ('4F9A97', .0, .45), 'Yellow': ('DDA032', .0, .5), 'Glow': ('FF9A2E', .0, .3, dict(glow=.8)), 'Plasma': ('8FF3EA', .0, .3, dict(glow=1.0)), 'GlassClear': ('DDF1F5', .0, .05, dict(alpha=.10)), 'Glass': ('9CCBDD', .0, .08, dict(alpha=.28)),
}
def flake(m, O, U, V, W, k_, d, mat='Accent'):
    """Schneeflocke, Aussenradius rund .13*k_"""
    for k in range(6):
        t = math.pi/6+math.pi/3*k; D = add(mul(U, math.cos(t)), mul(V, math.sin(t))); T = add(mul(U, -math.sin(t)), mul(V, math.cos(t)))
        m.extr(mat, [(0, -.012*k_), (.115*k_, -.012*k_), (.115*k_, .012*k_), (0, .012*k_)], d-.03, d+.014, O, D, T, W, bevel=.006, seg=2)
        for e in (-1, 1): m.extr(mat, [(0, -.009*k_), (.045*k_, -.009*k_), (.045*k_, .009*k_), (0, .009*k_)], d-.03, d+.011, add(O, mul(D, .068*k_)), norm(add(D, mul(T, e))), norm(add(T, mul(D, -e))), W, bevel=.005, seg=2)
def sweep(m, mat, P, W, wid, thk, r=.35, closed=False, n=4, crease=50):
    """Band mit abgerundetem Rechteckquerschnitt entlang P; W(i)/Vektor = Breitenrichtung, wid/thk = Zahl oder f(0..1)."""
    R = []; N = len(P); f = lambda v, t: v(t) if callable(v) else v
    for i in range(N+(1 if closed else 0)):
        q = i % N; a, b = (P[q-1], P[(q+1) % N]) if closed else (P[max(0, i-1)], P[min(N-1, i+1)]); T = norm(sub(b, a)); w = W(q) if callable(W) else W; w = norm(sub(w, mul(T, dot(w, T)))); u = cross(T, w); t = i/(N-1)
        h, k = f(wid, t)/2, f(thk, t)/2; e = min(h, k)*r*2*.98
        R.append([add(P[q], add(mul(w, x), mul(u, y))) for x, y in rect(-h, -k, h, k, e, n)])
    m.loft(mat, R, crease, caps=not closed)
def finish(m, folder, start):
    """GLB in Metern schreiben; --pruef PFAD schreibt zusaetzlich die 10-fache Pruefkopie, --schweben sucht lose Teile."""
    name = os.path.basename(folder); out = os.path.join(folder, name+'.glb')
    if '--pruef' in sys.argv: m.save(sys.argv[sys.argv.index('--pruef')+1], MATS)
    k = copy.deepcopy(m.nodes)
    for n in m.nodes.values(): n['at'] = mul(n['at'], .1); n['prims'] = {a: [(mul(p, .1), q) for p, q in v] for a, v in n['prims'].items()}
    m.save(out, MATS); m.nodes = k; print(m.tris(), 'Dreiecke,', os.path.getsize(out)//1024, 'KB')
    if '--schweben' in sys.argv: m.schwebend(start)
