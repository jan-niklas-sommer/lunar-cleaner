"""Geometric error/seam checks in Blender, independent of modifier success."""
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from collections import Counter
import math


def faces(p):
    return [tuple(x) for x in zip(p["ids"][::3],p["ids"][1::3],p["ids"][2::3])]


def bary(p,a,b,c):
    v0=b-a;v1=c-a;v2=p-a
    d00=v0.dot(v0);d01=v0.dot(v1);d11=v1.dot(v1);d20=v2.dot(v0);d21=v2.dot(v1)
    den=d00*d11-d01*d01
    if abs(den)<1e-22:return None
    v=(d11*d20-d01*d21)/den;w=(d00*d21-d01*d20)/den;return 1-v-w,v,w


def seam_edges(p):
    if "uv" not in p:return set()
    def key(i):return tuple(round(x,6) for x in (*p["pos"][i],*p["uv"][i],*p["normal"][i]))
    edges=Counter()
    for f in faces(p):
        for a,b in zip(f,(f[1],f[2],f[0])):
            edges[tuple(sorted((key(a),key(b))))]+=1
    return {e for e,n in edges.items() if n==1}


def measure(a,b):
    if "ids" not in b or not b["ids"]:raise ValueError("No polygon result")
    aa=[Vector(p) for p in a["pos"]];bb=[Vector(p) for p in b["pos"]];fa=faces(a);fb=faces(b)
    tree_a=BVHTree.FromPolygons(aa,fa,all_triangles=True)
    tree_b=BVHTree.FromPolygons(bb,fb,all_triangles=True)
    errors=[];uv_errors=[]
    for src,dst,fs,fd,tree,p_src,p_dst in ((aa,bb,fa,fb,tree_b,a,b),(bb,aa,fb,fa,tree_a,b,a)):
        # Symmetric vertex probes plus interior barycentric samples on every
        # triangle. Not an exact Hausdorff proof; no silent free-space movement.
        for point in src:
            near=tree.find_nearest(point)
            if near[0] is None:raise ValueError("No nearest surface")
            errors.append(near[3])
        for f in fs:
            # Off-edge samples avoid undefined duplicate seam-side selection.
            for weights in ((1/3,1/3,1/3),(.64,.18,.18),(.18,.64,.18),(.18,.18,.64)):
                point=sum((src[i]*w for i,w in zip(f,weights)),Vector((0,0,0)))
                loc,n,idx,distance=tree.find_nearest(point)
                if loc is None:raise ValueError("No nearest triangle")
                errors.append(distance)
                if "uv" in p_src and "uv" in p_dst:
                    hit=fd[idx];t=bary(loc,*[dst[i] for i in hit])
                    if t:
                        uv0=[sum(p_src["uv"][i][c]*w for i,w in zip(f,weights)) for c in range(2)]
                        uv1=[sum(p_dst["uv"][i][c]*w for i,w in zip(hit,t)) for c in range(2)]
                        uv_errors.append(math.dist(uv0,uv1))
    errors.sort();uv_errors.sort()
    expected_edges=seam_edges(a);expected={v for edge in expected_edges for v in edge};changed_edges=len(expected_edges.symmetric_difference(seam_edges(b)))
    if expected:
        used=set(b["ids"])
        actual={tuple(round(x,6) for x in (*v,*b["uv"][i],*b["normal"][i])) for i,v in enumerate(b["pos"]) if i in used}
        missing=len(expected-actual)
    else:missing=0
    return {"max_surface_m":max(errors,default=0.),"p95_surface_m":errors[int(.95*(len(errors)-1))] if errors else 0.,
            "samples":len(errors),"uv_max":max(uv_errors,default=0.),"uv_p95":uv_errors[int(.95*(len(uv_errors)-1))] if uv_errors else 0.,
            "uv_seam_keys":len(expected),"uv_seam_missing":missing,"uv_seam_edges":len(expected_edges),"uv_seam_edges_changed":changed_edges}