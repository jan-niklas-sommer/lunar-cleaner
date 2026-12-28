"""Schnellansicht: python shot.py ziel.jpg gruppe/name px,py,pz,tx,ty,tz[;...] [k] [boden] [w,h] [zusatz-json]"""
import sys, os, json
if os.environ.get('E240_DEPS'): sys.path.insert(0, os.environ['E240_DEPS'])
from bogen import viele
a = sys.argv; z = json.loads(a[7]) if len(a) > 7 else {}
viele([(a[1], [dict(g='claude-cozy/infrastructure/'+n+('' if n.endswith('.glb') else '_lod0.glb'), **z) for n in a[2].split('+')], [[float(q) for q in v.split(',')] for v in a[3].split(';')], dict(k=float(a[4]) if len(a) > 4 else 4, boden=float(a[5]) if len(a) > 5 else 0, w=int(a[6].split(',')[0]) if len(a) > 6 else 640, h=int(a[6].split(',')[1]) if len(a) > 6 else 560, hoch=1))])
