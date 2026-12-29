"""Schwimmen und Treiben im Entenring, dieselbe Rechnung wie src/forest_planet/global_swim_pose.rs. python -B schwimmposen.py prueft den Freigang ueber einen ganzen Zug.
pose(phase, zug) : phase in rad, zug 0 = treiben, 1 = paddeln. Alles im Figurraum (Fuss 0, vorn -Z); der Koerper kippt um ANKER, der Ring liegt flacher, weil ihn das Wasser traegt."""
import sys
from posen import *
from posen import W0
from figurkit import load
ANKER = np.array([0, 1., .055]); NEIG = (np.radians(4), np.radians(21)); RING = (np.radians(1.5), np.radians(7)); WASSER = .96
mische = lambda a, b, t: np.array(a, float)*(1-t)+np.array(b, float)*t
def wellen(p): return np.sin(p), np.cos(p)
def hand(s, p, zug, ein=0.):
    """Handgelenk und Handdrehung im ungekippten Raum. Paddeln: vorn eintauchen, neben dem Ring nach hinten druecken, ueber Wasser zurueck"""
    S, C = wellen(p+(np.pi if s < 0 else 0)*zug)
    treib = np.array([.645+.015*C, 1.130+.015*C, -.120+.105*S]); padd = np.array([.615-.065*S-.020*C, 1.118+.068*C, -.235-.170*S])
    o = mische(treib, padd, zug); o[0] *= s
    tief = mische(.50+.10*C, .62-.34*S-.10*C, zug); gier = mische(.55-.30*S, .16+.10*S, zug)-ein; roll = mische(1.15+.25*S, 1.30, zug)
    return o, ry(-s*gier)@rx(-tief)@rz(s*roll)
POL = (1.1, 1.15, .75)
def arm_wasser(s, wo, h):
    """Zwei-Knochen-Arm mit hohem Ellbogen, damit der Aermel ueber dem Ring bleibt. wo = Handgelenk im Koerperraum"""
    q = 'R' if s > 0 else 'L'; w = W0*(s, 1, 1); U = .31; L = UNTEN+rx(-np.pi/2)@w; l2 = np.linalg.norm(L); S = np.array([s*.28, 1.37, 0]); d = wo-S; n = d/np.linalg.norm(d); D = np.clip(np.linalg.norm(d), abs(U-l2)+1e-4, U+l2-1e-4)
    p = np.array([s*POL[0], POL[1], POL[2]]); p = p-n*(p@n); p /= np.linalg.norm(p); a = (U*U-l2*l2+D*D)/(2*D); E = S+n*a+p*np.sqrt(max(0, U*U-a*a)); H = S+n*D
    A = bogen(np.array([0, -1., 0]), E-S); B = bogen(L, H-E); B = B@dreh(L, (drall(B.T@h@rx(np.pi/2), L)-drall(A.T@B, L))/2); g = B.T@h
    return {'Joint_Shoulder_'+q: A, 'Joint_Elbow_'+q: A.T@B, 'Joint_Hand_'+q: g, 'ort:Joint_Hand_'+q: L-g@w}, np.linalg.norm(d)-(U+l2)
def pose(p, zug):
    neig = NEIG[0]*(1-zug)+NEIG[1]*zug; K = rx(-neig); o = {'Joint_Head': rx(neig*.80)@ry(.10*np.sin(p*.5)*(1-zug))}; reich = -1
    for s in (1, -1):
        wo, h = hand(s, p, zug); a, r = arm_wasser(s, K.T@(wo-ANKER)+ANKER, K.T@h); o |= a; reich = max(reich, r); q = 'R' if s > 0 else 'L'; S = np.sin(p+(np.pi if s < 0 else 0)); C = np.cos(p+(np.pi if s < 0 else 0))
        o['Joint_Hip_'+q] = rz(s*mische(.10, .03, zug))@rx(mische(.26+.20*S, -.16+.26*S, zug)); o['Joint_Knee_'+q] = rx(-mische(.62+.24*C, .34+.22*C, zug))
    return o, neig, RING[0]*(1-zug)+RING[1]*zug, reich
def wurzel(neig): R = rx(-neig); return R, ANKER-R@ANKER
def ichhand(s, p, zug, f):
    """Haltung des Paddelns, damit nie das offene Aermelende zu sehen ist; beim Treiben wabern beide Haende klein und gemeinsam."""
    q = p+(np.pi*zug if s < 0 else 0); S, C = np.sin(q), np.cos(q); m = lambda a, b: a+(b-a)*zug
    wo = np.array([s*m(.600-.030*S, .615-.065*S-.020*C), m(1.150+.018*C, 1.118+.068*C-.01*f), m(-.375-.060*S, -.355-.170*S)])
    return wo, ry(-s*(m(.16+.12*S, .16+.10*S)-.62))@rx(-m(.50-.10*S-.05*C, .62-.34*S-.10*C))@rz(s*1.30)
def ego(p, zug, blick):
    """Ich-Ansicht: Ring, Jacke und Haende ruecken bei geradem Blick gemeinsam ins Bild und beim Hinunterschauen an ihren echten Ort. -> Versatz (die Jacke folgt nur nach vorn), Neigung, Ringneigung, {seite: (Griffknoten, Drehung)}"""
    f = np.clip(-blick/np.radians(38), 0, 1); f = 1-f*f*(3-2*f); v = np.array([0, .20, -.32])*f; neig = NEIG[0]*(1-zug)+np.radians(9)*zug; H = {}
    for s in (1, -1): wo, h = ichhand(s, p, zug, f); H[s] = (wo-h@(W0*(s, 1, 1))+v, h)
    return v, neig, RING[0]*(1-zug)+RING[1]*zug, H
def pruefen(n=16):
    import geo; from schwimmring import RX, RZ, R as SR, KY, KZ, KR; aus = 0
    HIER_ = __import__('os').path.dirname(__import__('os').path.abspath(__file__)); D = load(HIER_+'/host_lod1.glb')
    for zug in (0, .5, 1):
        tief = {}
        for i in range(n):
            P, neig, rn, reich = pose(TAU_*i/n, zug); q = {k: quat_(M) for k, M in P.items() if k[:4] != 'ort:'}; idx = {x['name']: j for j, x in enumerate(D[0]['nodes'])}
            for k, v in P.items():
                if k[:4] == 'ort:': D[0]['nodes'][idx[k[4:]]]['translation'] = [float(x) for x in v]
            Kw, t = wurzel(neig); Rr = rx(-rn)
            for pf, mt, T in geo.welt(D, q):
                v = np.unique(T.reshape(-1, 3), axis=0); v = (v@Kw.T+t-ANKER)@Rr; a = np.arctan2(v[:, 0]/RX, -v[:, 2]/RZ)
                for _ in range(3): c = np.c_[RX*np.sin(a), -RZ*np.cos(a)]; tg = np.c_[RX*np.cos(a), RZ*np.sin(a)]; a = a+((v[:, [0, 2]]-c)*tg).sum(1)/(tg**2).sum(1)
                c = np.c_[RX*np.sin(a), -RZ*np.cos(a)]; d = np.sqrt(((v[:, [0, 2]]-c)**2).sum(1)+v[:, 1]**2)-SR; d = d-.016*(np.abs(np.abs(a)-1.75) < .42)*(v[:, 1] > 0); k = np.linalg.norm(v-np.array([0, KY, KZ]), axis=1)-KR; d = np.minimum(d, k); g = 'Rucksack' if 'Rucksack' in pf else 'Hand' if 'Hand' in pf or mt.startswith('Hand') else 'Arm' if False else mt; j = d.argmin(); x = v[j]+ANKER
                if d[j] < tief.get(g, (9,))[0]: tief[g] = (round(float(d[j]), 4), i, [round(float(y), 2) for y in x])
        b = sorted(tief.items(), key=lambda z: z[1][0])[:5]; print('Zug', zug, 'Reichweite', round(reich, 3), *b, sep='\n  '); aus += b[0][1][0] < .002
    for q in (1, -1):                              # Ich-Haende samt Aermelende gegen den mitgerueckten Ring
        T = np.concatenate([np.unique(x[2].reshape(-1, 3), axis=0) for x in geo.welt(HIER_+f"/hand_{'r' if q > 0 else 'l'}.glb")]); w = []
        for zug, bl in [(z, b) for z in (0, .25, .5, .75, 1) for b in (0, -.33, -.7)]:
            for i in range(n):
                v, ne, rn, H = ego(TAU_*i/n, zug, bl); x = (T@H[q][1].T+H[q][0]-v-ANKER)@rx(-rn); a = np.arctan2(x[:, 0]/RX, -x[:, 2]/RZ)
                for _ in range(3): c = np.c_[RX*np.sin(a), -RZ*np.cos(a)]; tg = np.c_[RX*np.cos(a), RZ*np.sin(a)]; a = a+((x[:, [0, 2]]-c)*tg).sum(1)/(tg**2).sum(1)
                c = np.c_[RX*np.sin(a), -RZ*np.cos(a)]; d = np.sqrt(((x[:, [0, 2]]-c)**2).sum(1)+x[:, 1]**2)-SR; j = d.argmin(); w.append((round(float(d[j]), 4), zug, i, [round(float(y), 2) for y in x[j]]))
        print('Ich-Hand', q, sorted(w)[:3]); aus += min(w)[0] < .002
    return aus
TAU_ = 2*np.pi
if __name__ == '__main__': sys.exit(pruefen())
