"""python -B bauen.py [filter ...] [--lod N]   baut alle Naturmodelle in drei Stufen"""
import concurrent.futures as cf, importlib, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from naturkit import *
def alle():
    A = {}
    for mod, name in (('baeume', 'BAEUME'), ('pflanzen', 'PFLANZEN'), ('gestein', 'GESTEIN')):
        if os.path.exists(os.path.join(HIER, mod+'.py')): A.update(getattr(importlib.import_module(mod), name))
    return A
def eins(j): k, l = j; b, H, R = alle()[k]; return ausgeben(b, k, l, H, R)
if __name__ == '__main__':
    F = [a for a in sys.argv[1:] if not a.startswith('--') and not a.isdigit()]; L = [int(sys.argv[sys.argv.index('--lod')+1])] if '--lod' in sys.argv else [0, 1, 2]; J = [(k, l) for l in L for k in alle() if not F or any(a in k for a in F)]; T = {}; f = 0
    with cf.ProcessPoolExecutor(min(8, len(J))) as ex:
        for j, r in [(j, ex.submit(eins, j)) for j in J]:
            try: T.setdefault(j[0], []).append(r.result())
            except Exception as e: f = 1; print('FEHLER', j, repr(e), str(getattr(e, '__cause__', ''))[-900:], flush=True)
    for k, v in T.items(): print(k, [t for t, _ in v], *[s for _, s in v])
    sys.exit(f)
