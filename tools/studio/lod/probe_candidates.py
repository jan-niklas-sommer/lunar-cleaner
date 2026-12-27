"""Exploratory read-only harness (real project primitives) for Blender LOD selection."""
import json,sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"export"))
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"lint"))
from glb_manifest import read_glb
from accessors import Decoder

def main():
    out=Path(sys.argv[1]);out.mkdir(parents=True,exist_ok=False)
    root=Path(sys.argv[2])
    plan=[]
    choices=[
        ("vehicle","models/transport/g_klasse.glb",[("Ground","steel"),("Joint_Chassis","frame"),("Joint_Chassis","dial_label"),("Joint_Chassis","steel"),("Joint_Chassis","Vehicle Exterior Paint sage")]),
        ("tree","nature/models/pine_b.glb",[("PineTree_2","PineTree_Bark / matte cool palette")]),
        ("machine","models/supply/solarzelle.glb",[("Cable boot at mast","rubber"),("Post","steel"),("Protected cable spine","rubber")]),
        ("fungus","nature/models/fungus_cluster.glb",[("fungus_cluster","stem"),("fungus_cluster","gill"),("fungus_cluster","cap_copper"),("fungus_cluster","cap_teal")]),
    ]
    for name,file,allowed in choices:
        d,b=read_glb(root/file,True);dec=Decoder(d,b)
        for i,node in enumerate(d["nodes"]):
            if "mesh" not in node:continue
            for j,p in enumerate(d["meshes"][node["mesh"]]["primitives"]):
                mat=d["materials"][p["material"]]["name"]
                if (node.get("name"),mat) not in allowed:continue
                attrs=p["attributes"];pos=dec.read(attrs["POSITION"]);normal=dec.read(attrs["NORMAL"])
                ids=[r[0] for r in dec.read(p["indices"])] if "indices" in p else list(range(len(pos)))
                base={"key":f"{name}:{i}:{j}:{node['name']}:{mat}","pos":pos,"normal":normal,"ids":ids}
                if "TEXCOORD_0" in attrs:base["uv"]=dec.read(attrs["TEXCOORD_0"])
                for angle in (.05,2.,5.,12.):
                    plan.append(dict(base,key=base["key"]+f":p{angle}",mode="planar",angle=angle))
                if "uv" not in base:
                    for ratio in (.7,.45):
                        plan.append(dict(base,key=base["key"]+f":c{ratio}",mode="collapse",ratio=ratio))
    (out/"input.json").write_text(json.dumps({"primitives":plan}),encoding="utf-8")
if __name__=="__main__":main()