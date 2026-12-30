"""Assemble an isolated camera build from archived Git blobs, never a game checkout.

Opt-in compilation accommodations are limited to the exact broken source pins.
No bypass of world validation, terrain, economy, user profiles or game assets.
"""
import argparse
from pathlib import Path
import subprocess
import hashlib
import json
import shutil
import sys
import zipfile

PIN = "546b4eb0593f4ee735841e65fee639b0b3eb05a2"
PAID = "cb18269055c43aba87b0616dcf756e516700c02a"
HERE = Path(__file__).resolve().parent
def sha(f):
    return hashlib.sha256(f.read_bytes()).hexdigest()
def run():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("repo", type=Path)
    ap.add_argument("out", type=Path)
    ap.add_argument("--rev", default=PIN)
    ap.add_argument("--compat", action="store_true", help="Only for internal takes on 546b4eb0 or cb182690. Never an official build.")
    ap.add_argument("--refresh-director", action="store_true")
    args = ap.parse_args()
    root, out = args.repo.resolve(strict=True), args.out.resolve()
    def git(*args):
        return subprocess.check_output(["git", "-C", str(root), *args])
    if root == out or root in out.parents or (out / ".git").exists():
        ap.error("Use a new private directory outside the repository")
    rev = git("rev-parse","--verify",args.rev+"^{commit}").decode().strip()
    if args.compat and rev not in (PIN,PAID):
        ap.error("Use a supported pin or a clean reference build")
    manifest = out / "film-build.json"
    if not args.refresh_director:
        out.mkdir(parents=True, exist_ok=False)
        archive = out/"sources.zip"
        git("-c", "core.autocrlf=false", "archive","--format=zip","-0","--output="+str(archive),rev,"--","src","examples","assets",
            "build.rs","Cargo.toml","Cargo.lock","tools/studio/locale/catalog.toml","docs/abnahme/E129-E130-station-authoring.toml")
        with zipfile.ZipFile(archive) as z:
            z.extractall(out)
        archive.unlink()
        details = dict(revision=rev, original_build=False, compatibility=args.compat, differences=[])
        def inject(file, source, replacement, reason):
            path = out/file
            original = path.read_bytes()
            assert original.count(source.encode()) == 1, (file, source)
            before = sha(path)
            path.write_bytes(original.replace(source.encode(), replacement.encode()))
            details["differences"].append(dict(file=file, before=before, after=sha(path), original=source, derived=replacement, reason=reason))
        if args.compat and rev==PAID:
            inject("examples/forest_planet_global_play.rs","file_path: root,","file_path: root.clone(),",
                   "E0382. Clone path string before the original AssetPlugin takes ownership.")
        if args.compat and rev==PIN:
            inject("examples/support/forest_session_industry_scene.rs",
                   "world.get::<IndustryModels>().and_then(|b|b.part(world,p.model))",
                   "world.get_resource::<IndustryModels>().and_then(|b|b.part(world,p.model))",
                   "E0061. Borrow the existing IndustryModels resource. No change to model or test.")
            line = 'pigment.chart = stamp(local, mask.data.as_mut().expect("rewritable habitat"));'
            inject("src/forest_planet/global_materials.rs", line, line + "\n        drop(mask);",
                   "E0499. Release AssetMut after its last use. No change to pigment bytes.")
        # Read-only native evidence, before results leave the dispatch scope.
        notice="native_book::accept_shop_result(world,&mut play,&tick);"
        inject("examples/forest_planet_global_play.rs",notice,
            notice+"\n                        campaign::witness(world,&tick);",
            "Observe actual accepted receipts, without changing a transaction.")
        if rev!=PAID:
            selection='let seed=bootstrap_join.as_ref().map_or(42,|t|t.seed());'
            inject("examples/forest_planet_global_play.rs",selection,
                'let seed=bootstrap_join.as_ref().map_or_else(campaign::requested_seed,|t|t.seed());',
                "Choose a seed for a fresh selected world. Guest always follows invite.")
            line='let selected_planet=NativePlanetSelection::requested(Path::new(&root),product_selected).expect("invalid selected native planet size");'
            inject("examples/forest_planet_global_play.rs",line,
                line+'\n    if campaign::scout(selected_planet.as_ref()){return AppExit::Success;}',
                "Optional CPU-only check for the original normal Homebase on fresh seeds, never writes a world.")
        inject("examples/forest_planet_global_play.rs","    app.run()",
            '    campaign::install(&mut app);\n    app.run()',
            "Attach the local capture systems to the original App before running it.")
        # A newer Main places the Windows subsystem attribute after allow(dead_code).
        # Preserve every crate attribute in its original position, before all items.
        entry = "examples/forest_planet_global_play.rs"
        lines = (out/entry).read_text(encoding="utf-8").splitlines()
        head = lines.index("#![allow(dead_code)]")
        while lines[head+1].startswith("#![") and lines[head+1].endswith("]"):
            head += 1
        inject(entry,lines[head],lines[head]+'\n#[path = "campaign/mod.rs"]\nmod campaign;',
            "Load the director in a separate module.")
    else:
        details = json.loads(manifest.read_text())
        if rev != details["revision"] or args.compat != details["compatibility"]:
            ap.error("Use a fresh build directory for another source pin")
        for d in {d["file"]: d for d in details["differences"]}.values():
            if sha(out/d["file"]) != d["after"]:
                ap.error("The derived source has changed. Use a fresh directory.")
    destination = out/"examples/campaign"
    destination.mkdir(parents=True,exist_ok=True)
    details["director"]={}
    inputs=HERE/"director"
    for f in inputs.rglob("*.rs"):
        name=f.relative_to(inputs)
        if rev==PAID:
            if name.parts[0]=="industry": name=name.relative_to("industry")
            elif name.as_posix() not in ("mod.rs","home.rs","rail.rs"): continue
        elif name.parts[0]=="industry": continue
        dest=destination/name
        dest.parent.mkdir(parents=True,exist_ok=True)
        data=f.read_bytes()
        if rev==PAID and name.as_posix()=="mod.rs":
            controller=data.decode().replace("mod duo;","").replace("mod lake;","")
            controller=controller.replace('            if mode.starts_with("lake-") { lake::step(world, film.ready, mode); return; }',"")
            controller=controller.replace('        if matches!(mode,"host"|"guest"){duo::step(world,clock,mode);}',"")
            controller=controller.replace("mod traufe;","").replace("            traufe::scan(world,film.ready);","").replace("    traufe::witness(tick,frame);","")
            controller=controller[:controller.index("pub(super) fn requested_seed()")]+controller[controller.index("pub(super) fn witness("):]
            data=controller.encode()
        if not dest.exists() or dest.read_bytes()!=data: dest.write_bytes(data)
        details["director"][dest.relative_to(out).as_posix()]=sha(dest)
    manifest.write_text(json.dumps(details,indent=2,ensure_ascii=False)+"\n",encoding="utf-8")
    print("INTERNAL",rev,"COMPAT" if args.compat else "ORIGINAL_WITH_CAMERA",out)
if __name__=="__main__":
    run()
