"""Posen der Figur wie im Spiel (Gehen, Werkzeug mit beiden Haenden, Blick, Sitzen) als Winkel fuer bogen.py und als Quaternionen fuer die Pruefung"""
from figurkit import np, ORT
def rx(a): c, s = np.cos(a), np.sin(a); return np.array([[1, 0, 0], [0, c, -s], [0, s, c.item()]], float)
def rz(a): c, s = np.cos(a), np.sin(a); return np.array([[c, -s, 0], [s, c, 0], [0, 0, 1]], float)
def ry(a): c, s = np.cos(a), np.sin(a); return np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]], float)
def bogen(a, b):
    a, b = a/np.linalg.norm(a), b/np.linalg.norm(b); v = np.cross(a, b); k = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]]); return np.eye(3)+k+k@k/(1+a@b)
def euler(M): return [float(np.arctan2(-M[1, 2], M[2, 2])), float(np.arcsin(np.clip(M[0, 2], -1, 1))), float(np.arctan2(-M[0, 1], M[0, 0]))]
def quat_(M):
    w = np.sqrt(max(0, 1+np.trace(M)))/2
    if w > 1e-3: return ((M[2, 1]-M[1, 2])/(4*w), (M[0, 2]-M[2, 0])/(4*w), (M[1, 0]-M[0, 1])/(4*w), w)
    i = int(np.argmax(np.diag(M))); q = np.zeros(4); j, k = (i+1) % 3, (i+2) % 3; q[i] = np.sqrt(max(0, 1+M[i, i]-M[j, j]-M[k, k]))/2; q[j] = (M[j, i]+M[i, j])/(4*q[i]); q[k] = (M[k, i]+M[i, k])/(4*q[i]); q[3] = (M[k, j]-M[j, k])/(4*q[i]); return tuple(q)
W0 = np.array([.070, -.047, .105]); UNTEN = np.array([0, -.27, -.015])                 # echtes Handgelenk neben dem Handknoten; Lage des Handknotens am Unterarm
def drall(M, a):
    """Verdrehung von M um die Achse a (Winkel), der Rest ist reiner Knick"""
    x, y, z, w = quat_(M); return 2*np.arctan2(np.dot((x, y, z), a/np.linalg.norm(a)), w) if w >= 0 else 2*np.arctan2(-np.dot((x, y, z), a/np.linalg.norm(a)), -w)
def dreh(a, w): a = a/np.linalg.norm(a); k = np.array([[0, -a[2], a[1]], [a[2], 0, -a[0]], [-a[1], a[0], 0]]); return np.eye(3)+np.sin(w)*k+(1-np.cos(w))*k@k
NAH = (1.6, .3, .2)                                # Hand dicht am Koerper: Ellbogen nach aussen
POL = (1., .4, .8, 1.5)
def arm(s, ziel, hand=np.eye(3)):
    """dieselbe Rechnung wie grip::tool_arm: der Unterarm fuehrt zum Handgelenk in der Aermeloeffnung, die Hand dreht sich dort (in Ruhe um 90 Grad gekippt). 'ort:' = Lage des Handknotens"""
    q = 'R' if s > 0 else 'L'; w = W0*(s, 1, 1); U = .31; L = UNTEN+rx(-np.pi/2)@w; l2 = np.linalg.norm(L); S = np.array([s*.28, 1.37, 0]); d = np.array(ziel)+hand@w-S; n = d/np.linalg.norm(d); D = np.clip(np.linalg.norm(d), abs(U-l2)+1e-4, U+l2-1e-4)
    p = np.array([s*POL[0], POL[1]+POL[2]*np.clip(hand[1, 2], 0, 1), POL[3]]); nah = np.clip((.36-D)/.10, 0, 1); p = p*(1-nah)+np.array([s*NAH[0], NAH[1], NAH[2]])*nah; p = p-n*(p@n); p /= np.linalg.norm(p); a = (U*U-l2*l2+D*D)/(2*D); E = S+n*a+p*np.sqrt(max(0, U*U-a*a)); H = S+n*D
    A = bogen(np.array([0, -1., 0]), E-S); B = bogen(L, H-E); B = B@dreh(L, (drall(B.T@hand@rx(np.pi/2), L)-drall(A.T@B, L))/2); h = B.T@hand; return {'Joint_Shoulder_'+q: A, 'Joint_Elbow_'+q: A.T@B, 'Joint_Hand_'+q: h, 'ort:Joint_Hand_'+q: L-h@w}
def gehen(t, kopf=0.):
    s = np.sin(t)*.43; return {'Joint_Head': rx(kopf), 'Joint_Shoulder_R': rz(.16)@rx(s), 'Joint_Shoulder_L': rz(-.16)@rx(-s), 'Joint_Elbow_R': rx(.23+abs(s)*.25), 'Joint_Elbow_L': rx(.23+abs(s)*.25), 'Joint_Hip_R': rx(-s), 'Joint_Hip_L': rx(s), 'Joint_Knee_R': rx(-max(s, 0)*.7), 'Joint_Knee_L': rx(min(s, 0)*.7)}
def luft(): return gehen(0)|{'Joint_Hip_R': rx(.24), 'Joint_Hip_L': rx(.24), 'Joint_Knee_R': rx(-.44), 'Joint_Knee_L': rx(-.44)}
def beide(r=(.20, 1.10, -.42), l=(-.05, 1.14, -.44), kopf=-.15, t=.6, neig=0.): return gehen(t, kopf)|arm(1, r, rx(neig))|arm(-1, l, rx(neig))
POSEN = {'Gehen links': gehen(np.pi/2), 'Gehen rechts': gehen(-np.pi/2), 'Zweihaendig': beide(), 'Werkzeug hoch': beide((.18, 1.42, -.46), (-.06, 1.44, -.42), .5, 0, .5), 'Werkzeug tief': beide((.18, .92, -.32), (-.04, .95, -.34), -.6, 0, -.5), 'Blick hoch': gehen(0, .7), 'Blick runter': gehen(0, -.7), 'Sprung': luft()}
def fuer_bogen(P): return {k: euler(M) for k, M in P.items() if k[:4] != 'ort:'}
def ort_bogen(P): return {k[4:]: [float(x) for x in M] for k, M in P.items() if k[:4] == 'ort:'}
