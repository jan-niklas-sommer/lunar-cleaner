"""Zieht den reinen Zeichencode des Laderings aus planet.rs und rechnet ihn ohne Bevy.

python -B tools/ui_art/ring_probe.py <planet.rs> <zielordner>
Schreibt ring.rgba, schnee.rgba, plaetze.json und (alter Stand) natur-*.rgba.
Kein Cargo, kein Spielbuild: eine einzelne rustc-Datei.
"""
import pathlib, re, subprocess, sys
src = pathlib.Path(sys.argv[1]).read_text(encoding="utf-8")
out = pathlib.Path(sys.argv[2]); out.mkdir(parents=True, exist_ok=True)
body = src[src.index("const RING_SIZE"):src.index("#[derive(Component)]\npub(super) struct Turntable")]
body = body.replace("#[derive(Component)]\n", "").replace("Component, ", "")
body = body.replace("pub(super) ", "")
body = re.sub(r"^const \w+: Color = .*?;\n", "", body, flags=re.M)

def drop(head):
    global body
    m = re.search(head, body, re.M)
    if not m: return
    i = body.index("{", m.end() - 1); d = 0
    for j in range(i, len(body)):
        d += (body[j] == "{") - (body[j] == "}")
        if d == 0: break
    body = body[:m.start()] + body[j + 1:]

for h in (r"^fn ring_atlas\(\)[^{]*", r"^fn snow_atlas\(\)[^{]*", r"^fn nature_image\([^{]*", r"^fn nature_image_node\([^{]*",
          r"^fn spawn_nature\([^{]*", r"^fn nature_pose\([^{]*", r"^struct NatureDecoration ", r"^fn nature_cell\([^{]*"):
    drop(h)
body = re.sub(r"^const NATURE_ATLAS_SIZE.*?;\n", "", body, flags=re.M)
old = "fn nature_pixel" in body
main = """
struct Rect; impl Rect{fn new(_:f32,_:f32,_:f32,_:f32)->Self{Rect}}
fn main(){let d=std::env::args().nth(1).unwrap();
 let mut r=vec![];for y in 0..RING_SIZE{for x in 0..RING_SIZE{r.extend(RingSample::at(x,y).map_or([0;4],|s|s.rgba(RING_STEPS)));}}std::fs::write(format!("{d}/ring.rgba"),r).unwrap();
 let mut r=vec![];for y in 0..SNOW_TILE{for x in 0..SNOW_TILE{r.extend(snow_pixel(x as f32+0.5,SNOW_ORIGIN_Y+y as f32+0.5,SNOW_MAX_STEP));}}std::fs::write(format!("{d}/schnee.rgba"),r).unwrap();
 let mut j=vec![];for p in nature_placements(){let(l,t)=placement_rect(p);j.push(format!("{{\\"kind\\":\\"{:?}\\",\\"x\\":{l},\\"y\\":{t},\\"w\\":{},\\"h\\":{},\\"tilt\\":{},\\"deg\\":{},\\"tint\\":{:?}}}",p.kind,p.width,p.height,p.tilt,p.degree,p.tint));}
 std::fs::write(format!("{d}/plaetze.json"),format!("[{}]",j.join(","))).unwrap();
 OLD }
"""
main = main.replace("OLD", """for(n,k)in (0..9).map(|i|(format!("Ice({i})"),NatureKind::Ice(i))).chain([("Grass".into(),NatureKind::Grass),("Leaf".into(),NatureKind::Leaf)]){let mut r=vec![];for y in 0..80{for x in 0..80{r.extend(nature_pixel(k,x as f32+0.5,y as f32+0.5));}}std::fs::write(format!("{d}/natur-{n}.rgba"),r).unwrap();}""" if old else "")
f = out / "probe.rs"; f.write_text("#![allow(dead_code,unused)]\n" + body + main, encoding="utf-8")
subprocess.run(["rustc", "--edition=2021", "-Copt-level=1", "-o", str(out / "probe.exe"), str(f)], check=True)
subprocess.run([str(out / "probe.exe"), str(out)], check=True)
