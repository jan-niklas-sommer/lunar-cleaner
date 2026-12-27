#!/usr/bin/env python3
"""Eight-direction orthographic silhouette IoU, matched projection across actual GLBs."""
import json, math
import numpy as np
from PIL import Image,ImageDraw
import validate as v
rows=[]
ANGLES=list(range(0,360,45))
for m in json.loads((v.HERE/'manifest.json').read_text())['models']:
    t=[np.concatenate([x for _,x in v.read_glb(v.HERE/l['file'])[1]]) for l in m['lods']]
    ratios=[[],[]]
    for degrees in ANGLES:
        a=math.radians(degrees);cam=np.array([math.cos(a),.2,math.sin(a)]);cam/=np.linalg.norm(cam);right=np.cross([0,1,0],cam);right/=np.linalg.norm(right);up=np.cross(cam,right)
        pp=[np.stack([x@right,x@up],axis=-1) for x in t];both=np.concatenate(pp);lo=both.reshape(-1,2).min(0);hi=both.reshape(-1,2).max(0);scale=172/(hi-lo).max();offset=(lo+hi)/2
        masks=[]
        for p in pp:
            q=(p-offset)*scale+96;im=Image.new('1',(192,192));draw=ImageDraw.Draw(im)
            for tri in q:draw.polygon([tuple(x) for x in tri],fill=1)
            masks.append(np.asarray(im,dtype=bool))
        for i in [1,2]:ratios[i-1].append(float((masks[0]&masks[i]).sum()/(masks[0]|masks[i]).sum()))
    row={'model':m['key'],'lod1_iou':ratios[0],'lod2_iou':ratios[1],'min_iou':[min(r) for r in ratios],'mean_iou':[sum(r)/len(r) for r in ratios]};rows.append(row);print(m['key'],[round(x,3) for x in row['min_iou']])
(v.HERE/'silhouette.json').write_text(json.dumps({'method':'actual GLB geometry rasterized into eight identical projection frames per asset at 192x192, elevation ~11 degrees; intersection over union LOD1/2 vs LOD0. Not gameplay transition proof.','azimuth_degrees':ANGLES,'models':rows},indent=2)+'\n')
if min(min(x['min_iou']) for x in rows)<.80:raise SystemExit('Silhouette change exceeds local acceptance target .80 IoU')
