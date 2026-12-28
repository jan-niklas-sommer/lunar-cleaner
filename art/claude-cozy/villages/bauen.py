"""Baut alle Modelle des Dorfes. python -B bauen.py [filter ...] [--lod N]   (parallel, schreibt daten/*.json fuer Pruefung und Manifest)"""
import concurrent.futures as cf, sys
from dorfkit import *
from haeuser import HAEUSER, NEBEN
try: from details import DETAILS
except ImportError: DETAILS = {}
ALLE = {**{k: ('haeuser', f) for k, f in HAEUSER.items()}, **{k: ('nebengebaeude', f) for k, f in NEBEN.items()}, **{k: ('details', f) for k, f in DETAILS.items()}}
def eins(j):
    k, l = j; o, f = ALLE[k]; m, s = ausgeben(f, o, k, l); d = os.path.join(HIER, 'daten'); r = lambda v: round(v, 4) if isinstance(v, float) else [r(x) for x in v] if isinstance(v, (list, tuple)) else {a: r(x) for a, x in v.items()} if isinstance(v, dict) else v
    if l == 0: os.makedirs(d, exist_ok=True); json.dump(r(dict(ordner=o, beschreibung=(f.__doc__ or '').strip(), kaesten=m.kasten, zylinder=m.rund, tueren=m.tueren, ziele=m.ziele)), open(os.path.join(d, k+'.json'), 'w', encoding='utf-8', newline='\n'), indent=1, ensure_ascii=False)
    return k, l, m.tris(), m.f.tris(), len(m.zapf), s
if __name__ == '__main__':
    A = [a for a in sys.argv[1:] if not a.startswith('--') and not a.isdigit()]; L = [int(sys.argv[sys.argv.index('--lod')+1])] if '--lod' in sys.argv else [0, 1, 2]; J = [(k, l) for l in L for k in ALLE if not A or any(a in k for a in A)]
    with cf.ProcessPoolExecutor(min(6, len(J))) as ex:
        R = [(j, ex.submit(eins, j)) for j in J]
        for j, r in R:
            try: print(*r.result(), flush=True)
            except Exception as e: print('FEHLER', j, repr(e), str(getattr(e, '__cause__', ''))[-420:], flush=True)
