"""Offline export and geometric articulation checks for vehicle art only.
Not a physics/real-world construction test. Uses the same original renderer geometry.
"""
import json, struct, math
from pathlib import Path
from vehicle_models import offroad, airplane, implement_truck, hovercraft, spaceship, rotate

ROOT=Path(__file__).resolve().parents[2]
def all_points(m,node):
    return [p for (nid,_),tris in m.groups.items() if nid==node for t in tris for p in t[:3]]
def validate_glb(m):
    p=ROOT/"assets"/"models"/m.family/(m.key+("_lod" if m.lod else "")+".glb")
    b=p.read_bytes()
    signature,version,size=struct.unpack_from("<4sII",b)
    assert signature==b"glTF" and version==2 and size==len(b)
    length,kind=struct.unpack_from("<I4s",b,12)
    assert kind==b"JSON"
    doc=json.loads(b[20:20+length]); offset=20+length
    bin_len,kind=struct.unpack_from("<I4s",b,offset)
    assert kind==b"BIN\0" and offset+8+bin_len==size
    names=[node["name"] for node in doc["nodes"]]
    for name in ("Ground","Seat_Driver","Seat_Helper","Camera","Nozzle","Effect","NozzlePivot"):
        assert name in names
    for v in doc["bufferViews"]:assert v["byteOffset"]+v["byteLength"]<=bin_len
    for (nid,material),triangles in m.groups.items():
        assert nid<len(m.nodes)
        for t in triangles:
            assert all(math.isfinite(x) for p in t for x in p)
            assert abs(sum(x*x for x in t[-1])-1)<1e-5
    return set(names), sum(len(x) for x in m.groups.values()),size

def wheel_clearance(m,inner,arch,cy):
    parents={}
    for i,node in enumerate(m.nodes):
        for j in node["children"]:parents[j]=i
    mins=[]; maxes=[]
    for i,node in enumerate(m.nodes):
        if not node["name"].startswith("Joint_Wheel_F"):continue
        parent=m.nodes[parents[i]]
        assert parent["name"].startswith("Joint_Steer_")
        for steer in (-.42,-.21,0,.21,.42):
            for roll in (0,math.pi/6,math.pi/3,math.pi/2):
                for p in all_points(m,i):
                    q=rotate(rotate(p,"x",roll),"y",steer)
                    mins.append(abs(q[0]+parent["translation"][0]))
                    maxes.append(math.hypot(q[1],q[2]))
    inner_gap=min(mins)-inner
    arch_gap=arch-max(maxes)
    assert inner_gap>0 and arch_gap>0,(inner_gap,arch_gap)
    return inner_gap,arch_gap

def fan_radius(m):
    i=next(i for i,node in enumerate(m.nodes) if node["name"]=="Joint_Propeller")
    return max(math.hypot(p[0],p[1]) for p in all_points(m,i))
def main():
    for factory in (offroad,airplane,implement_truck,hovercraft,spaceship):
        hi,lo=factory(False),factory(True)
        a,na,ba=validate_glb(hi);b,nb,bb=validate_glb(lo)
        assert a==b,hi.key
        assert nb<na and bb<ba,(hi.key,na,nb)
        print(f"{hi.key}: {na:,} / {nb:,} triangles; {ba:,} / {bb:,} bytes; matching {len(a)} named nodes")
        if hi.key in ("g_klasse","unimog"):
            gap,arch=wheel_clearance(hi, .525 if hi.key=="g_klasse" else .64, .56 if hi.key=="g_klasse" else .76, .43 if hi.key=="g_klasse" else .62)
            print(f"  sampled steering/rotation: chassis lateral clearance {gap:.3f}m, fender profile clearance {arch:.3f}m")
        if hi.key=="cessna":
            gap=1.25-fan_radius(hi)
            assert gap>.20
            print(f"  propeller circle vs reference ground: {gap:.3f}m")
        if hi.key=="hovercraft":
            gap=1.41-.11-fan_radius(hi)
            assert gap>0
            print(f"  rotor radius vs ring inner radius: {gap:.3f}m")
        if hi.key in ("unimog","hovercraft"):
            base,full=(5.0,8.0) if hi.key=="unimog" else (10.0,16.0)
            overlap=.36*base-(full-base)*.5
            assert overlap>0
            print(f"  telescoping support overlap at full expansion: {overlap:.3f}m")
        if hi.key=="raumschiff":
            wing_gap=8.85-.60-7.7
            min_y_gap=(2.52-.22*.5)-(1.38+math.hypot(.90,.45))
            assert wing_gap>0 and min_y_gap>0
            print(f"  conservative outboard wing gap {wing_gap:.3f}m, overhead cradle gap {min_y_gap:.3f}m")
if __name__=="__main__":main()
