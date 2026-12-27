"""Read-only, stdlib-only measurements of the actual exported E40 GLBs, in metres."""
import json
import math
import struct
from pathlib import Path

ASSETS = Path(__file__).resolve().parents[3] / "assets" / "models"


def glb(path):
    b = (ASSETS / path).read_bytes()
    magic, version, total, length, chunk = struct.unpack_from("<4sIIII", b)
    assert (magic, version, total, chunk) == (b"glTF", 2, len(b), 0x4E4F534A)
    j = json.loads(b[20:20+length])
    size, bin_id = struct.unpack_from("<II", b, 20+length)
    assert bin_id == 0x004E4942
    data = b[28+length:28+length+size]

    def acc(i):
        a = j["accessors"][i]
        v = j["bufferViews"][a["bufferView"]]
        fmt = {5121:"B", 5123:"H", 5125:"I", 5126:"f"}[a["componentType"]]
        n = {"SCALAR":1, "VEC3":3, "VEC4":4}[a["type"]]
        f = struct.Struct("<"+str(n)+fmt)
        start = v.get("byteOffset",0)+a.get("byteOffset",0)
        return [f.unpack_from(data,start+k*v.get("byteStride",f.size)) for k in range(a["count"])]
    return j, acc


def geometry():
    j, acc = glb("registry/reference.glb")
    nodes = j["nodes"]
    def pick(name):
        return [n for n in nodes if n["name"]==name]
    def vertices(n):
        assert not any(key in n for key in ("rotation","scale","matrix"))
        shift = n.get("translation",(0,0,0))
        return [tuple(x+d for x,d in zip(p,shift)) for primitive in j["meshes"][n["mesh"]]["primitives"]
                for p in acc(primitive["attributes"]["POSITION"])]
    anim, = j["animations"]
    channel, = anim["channels"]
    pivot = nodes[channel["target"]["node"]]
    assert (anim["name"],pivot["name"],channel["target"]["path"])==("Fugenprobe","NozzlePivot","rotation")
    sampler = anim["samplers"][channel["sampler"]]
    assert sampler["interpolation"] == "LINEAR"
    times = [r[0] for r in acc(sampler["input"])]
    quats = acc(sampler["output"])
    assert times == [0,1,2,3,4] and all(abs(y)+abs(z)<1e-8 for x,y,z,w in quats)
    degrees = [math.degrees(2*math.atan2(x,w)) for x,y,z,w in quats]
    assert all(abs(a-b)<0.001 for a,b in zip(degrees,[0,-25,0,25,0]))
    # Rotation about X leaves every vertex's x unchanged, so this is a bound for the full sweep.
    shell = {nodes[i]["name"]:nodes[i] for i in pivot["children"] if "mesh" in nodes[i]}
    moving_width = max(abs(x) for name,n in shell.items() if name!="Decorative pivot pin" for x,y,z in vertices(n))
    inner_x = min(abs(x) for n in pick("Bearing collar")+pick("Bearing fork") for x,y,z in vertices(n))
    axial_gap = inner_x-moving_width
    # Inscribed rather than nominal bore: measure each polygon edge, not just its vertices.
    cx,cy,cz = pivot["translation"]
    collar = vertices(pick("Bearing collar")[0])
    inner_ring = sorted({(round(math.atan2(z-cz,y-cy),6),round(math.hypot(y-cy,z-cz),6))
                         for _,y,z in collar if math.hypot(y-cy,z-cz)<0.1})
    xy = [(math.cos(t)*r,math.sin(t)*r) for t,r in inner_ring]
    def dist(a,b):
        vx,vy=b[0]-a[0],b[1]-a[1]
        l=vx*vx+vy*vy
        t=max(0,min(1,-(a[0]*vx+a[1]*vy)/l)) if l>1e-12 else 0
        return math.hypot(a[0]+t*vx,a[1]+t*vy)
    bore = min(dist(a,b) for a,b in zip(xy,xy[1:]+xy[:1]))
    pin_radius = max(math.hypot(y,z) for _,y,z in vertices(shell["Decorative pivot pin"]))
    assert axial_gap>0.001 and bore-pin_radius>0.001
    print(f"reference.glb: Fugenprobe {times}s: {[round(a) for a in degrees]} degrees; moving shell/fork or collar >= {1000*axial_gap:.2f} mm, polygonal collar bore/pin >= {1000*(bore-pin_radius):.2f} mm across entire rotation.")
    # Whole exported shell (incl. lip and insert) vs every stationary mesh, using
    # conservative AABBs. Child points are pivot-local. Subtract the maximal
    # chord travel to nearest sample for a continuous, not just sampled, lower bound.
    def bounds(points):
        return tuple(min(c) for c in zip(*points)),tuple(max(c) for c in zip(*points))
    def box_distance(a,b):
        return math.sqrt(sum(max(0,al-bh,bl-ah)**2 for al,ah,bl,bh in zip(a[0],a[1],b[0],b[1])))
    stationary=[(n["name"],bounds(vertices(n))) for i,n in enumerate(nodes)
                if i not in pivot["children"] and "mesh" in n]
    moving=[(name,vertices(n)) for name,n in shell.items() if name!="Decorative pivot pin"]
    radius=max(math.hypot(y,z) for _,points in moving for _,y,z in points)
    gap=math.inf
    for step in range(201):
        angle=math.radians(-25+0.25*step);c,s=math.cos(angle),math.sin(angle)
        for name,points in moving:
            a=bounds([(cx+x,cy+c*y-s*z,cz+s*y+c*z) for x,y,z in points])
            gap=min(gap,*(box_distance(a,b) for _,b in stationary))
    continuous=gap-radius*math.radians(0.125)
    assert continuous>0.001
    print(f"3 moving exterior meshes vs {len(stationary)} stationary meshes: sampled AABB >= {1000*gap:.3f} mm, continuous conservative >= {1000*continuous:.3f} mm; axle-in-fork intentional, axial pin/bore covered above.")


if __name__ == "__main__":
    geometry()
