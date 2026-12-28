"""Offline export and geometric articulation checks for vehicle art only.
Not a physics/real-world construction test. Uses the same original renderer geometry.
"""
import json, struct, math, sys
from pathlib import Path
from vehicle_models import offroad, airplane, implement_truck, hovercraft, spaceship, rotate, add, sub, mul, norm, dot, cross, triangles, MAT, EMIT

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
    # Compare emitted primitive counts and material choices to the authored
    # geometry, rather than only testing the Python model left in memory.
    exported={}
    for mesh in doc["meshes"]:
        for primitive in mesh["primitives"]:
            name=doc["materials"][primitive["material"]]["name"]
            count=doc["accessors"][primitive["indices"]]["count"]
            assert count%3==0
            exported[name]=exported.get(name,0)+count//3
    authored={}
    for (_,name),tris in m.groups.items():
        authored[name]=authored.get(name,0)+len(tris)
    assert authored==exported,(m.key,"emitted geometry/material mismatch")
    materials={mat["name"]:mat for mat in doc["materials"]}
    for name in ("dial_face","dial_tick","dial_label","dial_warn"):
        expected=[v*EMIT[name] for v in MAT[name][0]]
        actual=materials[name]["emissiveFactor"]
        assert all(abs(a-b)<1e-8 for a,b in zip(actual,expected)),name
    assert "dial_tick" in exported and "dial_face" in exported
    assert m.lod or "dial_label" in exported
    for name in ("liner","liner_floor","panel","frame"):
        assert not materials[name].get("emissiveFactor") and not materials[name].get("doubleSided",False)
    def luminance(rgb):return sum(a*b for a,b in zip(rgb,(.2126,.7152,.0722)))
    face=luminance(materials["dial_face"]["emissiveFactor"])
    tick=luminance(materials["dial_tick"]["emissiveFactor"])
    label=luminance(materials["dial_label"]["emissiveFactor"])
    assert (tick+.05)/(face+.05)>4.5 and (label+.05)/(face+.05)>4.0
    if not m.lod:
        print(f"  emitted dial artwork emissive-only relative luminance ratios: ticks {(tick+.05)/(face+.05):.2f}:1, labels {(label+.05)/(face+.05):.2f}:1 (not rendered contrast)")
    if m.cockpit_audit:
        assert len(m.cockpit_audit)==1
        lined,glass,reveal,wall=m.cockpit_audit[0]
        assert glass>0 and lined>0 and reveal>0 and wall>0
        assert exported["glass"]==2*glass, "overlapping/missing glaze faces"
        assert exported["liner"]+exported["liner_floor"]>=2*lined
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
    mins=[]; maxes=[]; contact_y=[]
    for i,node in enumerate(m.nodes):
        if not node["name"].startswith("Joint_Wheel_F"):continue
        parent=m.nodes[parents[i]]
        assert parent["name"].startswith("Joint_Steer_")
        for steer in (-.42,-.21,0,.21,.42):
            for roll in (0,math.pi/6,math.pi/3,math.pi/2):
                for p in all_points(m,i):
                    q=rotate(rotate(p,"x",roll),"y",steer)
                    w=add(q,parent["translation"])
                    contact_y.append(w[1])
                    # Cab tilts in runtime independently of axle contact. Sample
                    # the complete opposing signed pitch/roll limits and wheel sweep.
                    for pitch in (-.014,0,.014):
                        for lean in (-.013,0,.013):
                            local=rotate(rotate(w,"z",-lean),"x",-pitch)
                            mins.append(abs(local[0]))
                            maxes.append(math.hypot(local[1]-cy,local[2]-parent["translation"][2]))
    inner_gap=min(mins)-inner
    arch_gap=arch-max(maxes)
    assert inner_gap>0 and arch_gap>0,(inner_gap,arch_gap)
    assert -.021<min(contact_y)<.010,min(contact_y)
    return inner_gap,arch_gap,min(contact_y)

def pilot_bounds(stem,folder="player"):
    """Read the actual exported original seated GLB, including joint transforms."""
    sys.path.insert(0,str(ROOT/"tools"))
    from model_art import rotate as quat_rotate
    p=ROOT/"assets"/"models"/folder/(stem+".glb")
    blob=p.read_bytes();n=struct.unpack_from("<I",blob,12)[0]
    doc=json.loads(blob[20:20+n]);data=blob[20+n+8:]
    parents={c:i for i,node in enumerate(doc["nodes"]) for c in node.get("children",[])}
    def world(v,i):
        node=doc["nodes"][i]
        local=add(quat_rotate(node.get("rotation",(0,0,0,1)),v),node.get("translation",(0,0,0)))
        return world(local,parents[i]) if i in parents else local
    bounds=[];pick={"Helmet":[],"Boot":[],"Backpack":[],"Tread":[]}
    for i,node in enumerate(doc["nodes"]):
        if "mesh" not in node:continue
        for prim in doc["meshes"][node["mesh"]]["primitives"]:
            accessor=doc["accessors"][prim["attributes"]["POSITION"]]
            view=doc["bufferViews"][accessor["bufferView"]]
            start=view.get("byteOffset",0)+accessor.get("byteOffset",0)
            stride=view.get("byteStride",12)
            pts=[world(struct.unpack_from("<fff",data,start+j*stride),i) for j in range(accessor["count"])]
            bounds.extend(pts)
            for tag in pick:
                if tag in node["name"]:pick[tag].extend(pts)
    eye=world((0,0,0),next(i for i,node in enumerate(doc["nodes"]) if node["name"]=="PilotCamera"))
    return bounds,pick,eye

def pilot_clearance(m,pilot,pick,eye):
    by={node["name"]:node for node in m.nodes}
    seat=by["Seat_Driver"]["translation"]
    assert by["Seat_Helper"]["translation"]==seat
    assert math.dist(add(seat,eye),by["Camera"]["translation"])<1e-6
    # Envelope values from the actual source geometry: top of footwell,
    # conservative underside of roof/wing, and side sill at shoulder height.
    floor,roof,halfwidth={
        "g_klasse":(.66,2.28,.758),
        "cessna":(.94,2.56,.605),
        "unimog":(1.23,2.85,.94),
        "hovercraft":(.862,4.0,1.10),
        "raumschiff":(1.62,3.265,1.235),
    }[m.key]
    sole=min(p[1] for p in pick["Boot"]+pick["Tread"])
    top=max(p[1] for p in pilot)
    pack=max(p[2] for p in pick["Backpack"])
    footgap=seat[1]+sole-floor
    headgap=roof-(seat[1]+top)
    packgap=.4165-pack
    sidegap=halfwidth-max(abs(x+seat[0]) for x,y,z in pilot)
    assert min(footgap,headgap,packgap,sidegap)>0,(m.key,footgap,headgap,packgap,sidegap)
    # Exact anchors are sampled through the complete +/-1.05 rad control motion.
    # This assesses wrist reach, not every dynamic suit triangle/mesh collision.
    worst=0.
    for side,name in [(-1,"ControlGrip_L"),(1,"ControlGrip_R")]:
        shoulder=add(seat,(side*.28,.45,0))
        grip=by[name]["translation"];control=by["Joint_Control"]["translation"]
        for i in range(25):
            turn=-1.05+2.10*i/24
            target=add(control,rotate(grip,"z",turn))
            worst=max(worst,math.dist(target,shoulder))
    assert worst<.579,(m.key,worst)
    print(f"  seated rig/suit envelope: footwell {footgap:.3f}m, head {headgap:.3f}m, pack backplate {packgap:.3f}m, side {sidegap:.3f}m; peak wrist reach {worst:.3f}/0.579m; actual eye anchor match")

def cockpit_rays(m):
    """From the real exported eye, confirm one recessed windshield, a free
    horizontal line, and positive inward-facing cover at the previously
    open nose/cabin. This is a face-culling geometry check, not a game render.
    """
    if not m.cockpit_audit:return
    eye=next(node["translation"] for node in m.nodes if node["name"]=="Camera")
    geometry=list(triangles(m))
    def ray(yaw,pitch,opaque_only):
        direction=(math.sin(yaw)*math.cos(pitch),math.sin(pitch),-math.cos(yaw)*math.cos(pitch))
        hits=[]
        for a,b,c,n,kind in geometry:
            if (opaque_only and MAT[kind][3]<1) or (MAT[kind][3]==1 and dot(n,direction)>=-1e-8):
                continue
            e1=sub(b,a); e2=sub(c,a); p=cross(direction,e2); det=dot(e1,p)
            if abs(det)<1e-9:continue
            inv=1/det; s=sub(eye,a); u=dot(s,p)*inv
            if u<0 or u>1:continue
            q=cross(s,e1); v=dot(direction,q)*inv
            if v<0 or u+v>1:continue
            dist=dot(e2,q)*inv
            if dist>.05:hits.append((dist,kind))
        return sorted(hits)
    horizon=ray(0,0,False)
    assert len(horizon)==1 and horizon[0][1]=="glass",(m.key,m.lod,horizon)
    assert not ray(0,0,True), "opaque face blocks forward horizon"
    # Cessna: overhead cabin liner now truly visible from below. Ship: real
    # side/floor lining and a panoramic upper nose at the normal -18° sightline.
    cover=ray(0,.65,True) if m.key=="cessna" else ray(-.9,-.7,True)
    if m.key=="raumschiff":
        work_sight=ray(0,-.32,False)
        assert len(work_sight)==1 and work_sight[0][1]=="glass" and not ray(0,-.32,True),work_sight
    assert cover and cover[0][1] in ("liner","liner_floor"),(m.key,m.lod,cover[:1])
    lined,window,reveal,wall=m.cockpit_audit[0]
    print(f"  recessed shell: {lined} lined / {window} glazed cells, {reveal} reveals, wall {wall:.3f}m; forward glass at {horizon[0][0]:.3f}m, opaque horizon clear; inward {cover[0][1]} at {cover[0][0]:.3f}m")

def fan_radius(m):
    i=next(i for i,node in enumerate(m.nodes) if node["name"]=="Joint_Propeller")
    return max(math.hypot(p[0],p[1]) for p in all_points(m,i))
def main():
    # The helper keeps the original suit envelope these procedural cabs were
    # built for. The winter figures share one geometry in both team colours.
    host,_,heye=pilot_bounds("host_seated")
    guest,_,geye=pilot_bounds("guest_seated")
    driver,pick,eye=pilot_bounds("helper","bots")
    assert host==guest and eye==geye==heye
    for factory in (offroad,airplane,implement_truck,hovercraft,spaceship):
        hi,lo=factory(False),factory(True)
        a,na,ba=validate_glb(hi);b,nb,bb=validate_glb(lo)
        assert a==b,hi.key
        assert nb<na and bb<ba,(hi.key,na,nb)
        print(f"{hi.key}: {na:,} / {nb:,} triangles; {ba:,} / {bb:,} bytes; matching {len(a)} named nodes")
        pilot_clearance(hi,driver,pick,eye)
        pilot_clearance(lo,driver,pick,eye)
        cockpit_rays(hi)
        cockpit_rays(lo)
        if hi.key in ("g_klasse","unimog"):
            gap,arch,contact=wheel_clearance(hi, .525 if hi.key=="g_klasse" else .64, .56 if hi.key=="g_klasse" else .76, .43 if hi.key=="g_klasse" else .62)
            print(f"  sampled steering/rotation: chassis lateral clearance {gap:.3f}m, fender profile clearance {arch:.3f}m, tire contact offset {contact:.3f}m")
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
