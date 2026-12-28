"""Independent candidate-vs-source geometric attachment review.

Read-only counterpart artifact. No runtime edits and no simulated Bevy claim.
Exact triangle SAT over broadphase grid of the exported meshes in sampled
canonical avatar locomotion poses. Expected back/body padding contact remains
allowed; moving arm/leg/helmet and outer decorative pod intersections listed.
"""
import argparse,json,math
from collections import defaultdict, Counter
from pathlib import Path
import build as g

def tri_bounds(t):
    return tuple(min(p[i] for p in t) for i in range(3)),tuple(max(p[i] for p in t) for i in range(3))
def cells(bounds,step=.06):
    lo,hi=bounds
    for i in range(math.floor(lo[0]/step),math.floor(hi[0]/step)+1):
        for j in range(math.floor(lo[1]/step),math.floor(hi[1]/step)+1):
            for k in range(math.floor(lo[2]/step),math.floor(hi[2]/step)+1):yield i,j,k
def interval(p,ax):
    s=[g.dot(x,ax) for x in p];return min(s),max(s)
def intersect(a,b):
    # triangle SAT, including coplanar edge/normal axes that detect disjoint
    # triangles in their own plane. Touch tolerance = 0.1 micrometre.
    ea=[g.sub(a[(i+1)%3],a[i]) for i in range(3)]
    eb=[g.sub(b[(i+1)%3],b[i]) for i in range(3)]
    na=g.cross(ea[0],ea[1]); nb=g.cross(eb[0],eb[1])
    axes=[na,nb]+[g.cross(x,y) for x in ea for y in eb]+[g.cross(x,na) for x in ea]+[g.cross(x,nb) for x in eb]
    for ax in axes:
        n2=g.dot(ax,ax)
        if n2<1e-22:continue
        eps=1e-7*math.sqrt(n2)
        lo,hi=interval(a,ax);l,h=interval(b,ax)
        if hi<l-eps or h<lo-eps:return False
    return True
def category(d):
    result={}
    def go(i,tag="body"):
        n=d["nodes"][i]; name=n.get("name","")
        if "Joint_Shoulder" in name:tag="arm_R" if name.endswith("_R") else "arm_L"
        elif "Joint_Hip" in name:tag="leg_R" if name.endswith("_R") else "leg_L"
        elif name=="Joint_Head":tag="helmet"
        # Older and new body back components are exact intended interface.
        elif "backpack" in name.lower():tag="back_mount"
        result[i]=tag
        for c in n.get("children",[]):go(c,tag)
    for i in d["scenes"][d.get("scene",0)]["nodes"]:go(i)
    return result
def collision(body,pack,bd,pd):
    cat=category(bd); lookup=defaultdict(list); bounds=[]
    pack_lo,pack_hi=g.bounds(pack)
    for i,(_,t,*_) in enumerate(body):
        lo,hi=tri_bounds(t);bounds.append((lo,hi))
        if any(hi[j]<pack_lo[j] or lo[j]>pack_hi[j] for j in range(3)):continue
        for c in cells((lo,hi)):lookup[c].append(i)
    hit=set();counts=Counter(); pod_hit=set();tested=0
    for pid,t,*_ in pack:
        lo,hi=tri_bounds(t)
        candidates={j for c in cells((lo,hi)) for j in lookup[c]}
        for k in candidates:
            l,h=bounds[k]
            if any(hi[i]<l[i]-1e-7 or h[i]<lo[i]-1e-7 for i in range(3)):continue
            bid,v,*_=body[k];tested+=1
            if intersect(t,v):
                name=pd["nodes"][pid]["name"];body_name=bd["nodes"][bid]["name"]
                hit.add((cat[bid],body_name,name)); counts[cat[bid]]+=1
                if cat[bid].startswith(("arm","leg","helmet")):pod_hit.add((cat[bid],body_name,name))
    return {"potential_triangle_pairs_tested":tested,"intersection_pair_counts_by_body_category":dict(counts),"intersecting_mesh_pairs":sorted(hit),"moving_or_helmet_intersections":sorted(pod_hit)}

def body_pose(stride):
    # Actual no-tool locomotion arm rotations, canonical maximum stride ±.43.
    # Feet not relevant to pack; include knee/hip for full actual view.
    return {"Joint_Shoulder_R":g.compose(g.quat((0,0,1),.16),g.quat((1,0,0),stride)),
            "Joint_Shoulder_L":g.compose(g.quat((0,0,1),-.16),g.quat((1,0,0),-stride)),
            "Joint_Elbow_R":g.quat((1,0,0),.23+abs(stride)*.25),
            "Joint_Elbow_L":g.quat((1,0,0),.23+abs(stride)*.25),
            "Joint_Hip_R":g.quat((1,0,0),-stride),
            "Joint_Hip_L":g.quat((1,0,0),stride),
            "Joint_Knee_R":g.quat((1,0,0),-max(stride,0)*.7),
            "Joint_Knee_L":g.quat((1,0,0),-min(stride,0)*.7)}
def run(candidate):
    oldhost=g.ROOT/"assets/models/player/host.glb";od,ob=g.load(oldhost);nd,nb=g.load(candidate)
    op,opb=g.load(g.SOURCES["jetpack"]);np,npb=g.load(g.HERE/"jetpack_lod0.glb")
    offset=(0,1.18,.31);r=[];panels=[]
    for stride,pivot in ((-.43,0.),(-.215,-.12),(0.,0.),(0.,-.24),(.215,-.12),(.43,-.24)):
        pose=body_pose(stride);bp=g.pose_for("jetpack",pivot)
        oldbody=g.triangles(od,ob,pose);newbody=g.triangles(nd,nb,pose)
        oldpack=g.triangles(op,opb,bp,offset);newpack=g.triangles(np,npb,bp,offset)
        before=collision(oldbody,oldpack,od,op);after=collision(newbody,newpack,nd,np)
        added=set(map(tuple,after["moving_or_helmet_intersections"]))-set(map(tuple,before["moving_or_helmet_intersections"]))
        r.append({"stride_rad":stride,"decorative_pivot_rad":pivot,"source":before,"candidate":after,"new_moving_or_helmet_intersections":sorted(added)})
        print(stride,pivot,"source/candidate moving intersections",len(before["moving_or_helmet_intersections"]),len(after["moving_or_helmet_intersections"]),"added",sorted(added),flush=True)
        if stride in (-.43,.43) or (stride==0 and pivot==-.24):
            eye=(1.8,.65,2.7) if stride<0 else (-1.9,.65,2.6) if stride>0 else (2.8,.48,.1)
            panels.append(g.raster(oldbody+oldpack,eye,w=380,h=420))
            panels.append(g.raster(newbody+newpack,eye,w=380,h=420))
    # Top row source; lower row exact new host candidate + gear.
    g.sheet(g.HERE/"review/jetpack-new-host-fit.png",panels[::2]+panels[1::2],380,420,3)
    report={"baseline_host_sha256":g.sha(oldhost),"counterpart_host_sha256":g.sha(candidate),"candidate_pack_sha256":g.sha(g.HERE/"jetpack_lod0.glb"),
            "method":"CPU triangle SAT at six canonical no-tool locomotion / decorative pivot samples. Body back mount pad contacts intentionally overlap. Source and candidate visible shape of pack unchanged. Does not certify unmeasured poses or Bevy gameplay.",
            "samples":r}
    (g.HERE/"review/jetpack-new-host-fit.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print("New moving-pair intersection set:",sorted({tuple(x) for sample in r for x in sample["new_moving_or_helmet_intersections"]}),flush=True)
if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("--host-candidate",type=Path,required=True);run(p.parse_args().host_candidate)
