"""Read-only E247 native micro-snow geometry fixture verifier.

python -B tools/forest_micro_probe.py --proof <native-proof-directory> [--require-bevel] [--json]
python -B tools/forest_micro_probe.py --self-test

The seven original native screenshots and two logs must satisfy the agreed
forest_planet_micro_native fixture schema. This mechanically checks the
0.01 m² standard breath, initially opaque snow, partial depth, repeat/overlap
accounting, immutable support and persistent return. With --require-bevel it
also requires measured top-only contour geometry, zero vertical skirt triangles
and a bounded tapered fringe on both sites. Old mechanical proofs remain
readable, but do not pass that stronger gate. This is not a subjective image
review, production-renderer proof, GPU benchmark, process exit, or E247 acceptance.
"""
from __future__ import annotations

import argparse
import functools
import json
import math
import re
import tempfile
import unittest
from decimal import Decimal, InvalidOperation
from pathlib import Path, PurePosixPath

# Share the stricter E244 native PNG/file/log implementation already on Main.
# In particular, PNGs are decompressed and scanline filters reversed, not just
# header-checked or compared by compressed-file digest.
from forest_global_probe import (
    LOG_ERROR, OTHER_FAILURE, MAX_LOG_BYTES, MAX_PNG_BYTES, ProofError,
    digest, file_stamp, log_lines, png_info, read_file, require, synthetic_png,
)

SYNTHETIC = "SYNTHETIC_E247_MICRO_NATIVE_TEST_FIXTURE"
WINDOW = "Eisplanet - E247 native Mikro-Schneeprobe"
SHOTS = (
    "01-flat-before.png",
    "02-flat-after.png",
    "03-flat-overlap.png",
    "04-slope-before.png",
    "05-slope-partial.png",
    "06-slope-after.png",
    "07-flat-return.png",
)
MARKERS = (
    "MICRO_NATIVE_SITE", "MICRO_NATIVE_BREATH", "MICRO_NATIVE_REPEAT",
    "MICRO_NATIVE_OVERLAP", "MICRO_NATIVE_PARTIAL", "MICRO_NATIVE_RETURN",
    "MICRO_NATIVE_SHOT", "MICRO_NATIVE_COMPLETE", "MICRO_NATIVE_BEVEL",
)
# Recorded numerical reference, deliberately not used to configure the game.
BUDGET = Decimal("0.01")
BUDGET_TOL = Decimal("0.0001")  # E247 1% shortfall, never overspend
RADIUS = Decimal(str(math.sqrt(float(BUDGET)/math.pi)))
RADIUS_TOL = Decimal("0.00015")
REACH = Decimal("0.5")
REPEAT_TOL = Decimal("0.00000001")  # reported 8-decimal precision; practical zero
NOMINAL_DEPTH = Decimal("0.15")
DEPTH_TOL = Decimal("0.000003")    # float positions, not authority change
TANGENT_TOL = Decimal("0.000020")  # normal-only geometry movement
MIN_CLEAR = Decimal("0.004")      # existing contour CPU reference lower bound
CLEAR_SINGLE_TOL = Decimal("0.0000015")  # tangent vs spherical reference area
CLEAR_UNION_TOL = Decimal("0.000002")
LEDGER_TOL = Decimal("0.000002")
OVERLAP_SHIFT = Decimal("0.060")
SHIFT_TOL = Decimal("0.000001")
FLAT_MAX_SLOPE = Decimal("2")
SLOPE_MIN = Decimal("6")

SCHEMA = {
    "MICRO_NATIVE_SITE": {"site","seed","slope_deg","dry","earth_hash"},
    "MICRO_NATIVE_BREATH": {"site","budget_m2","changed_m2","radius_m","reach_m",
                            "clear_m2","partial_vertices","earth_unchanged","opaque"},
    "MICRO_NATIVE_REPEAT": {"site","new_area"},
    "MICRO_NATIVE_OVERLAP": {"site","changed_m2","shift_m","clear_before_m2","clear_after_m2"},
    "MICRO_NATIVE_PARTIAL": {"site","full_depth_m","min_depth_m","max_depth_m",
                             "clear_m2","max_tangent_m","opaque","earth_unchanged"},
    "MICRO_NATIVE_RETURN": {"site","same_mesh","same_snapshot","earth_unchanged","clear_m2"},
    "MICRO_NATIVE_SHOT": {"file"},
    "MICRO_NATIVE_COMPLETE": {"area_m2","balance","shots"},
    "MICRO_NATIVE_BEVEL": {"site","top_triangles","skirt_triangles","tapered_vertices",
                           "full_vertices","clear_m2","max_tangent_m","opaque","earth_unchanged"},
}
# Exact sequence agreed with native fixture author. Slope BREATH records the
# computed settled geometry metrics before it is displayed; PARTIAL witnesses
# the halfway opaque geometry, then two captures show halfway/settled.
ORDER = (
    ("MICRO_NATIVE_SITE","flat"), ("MICRO_NATIVE_SHOT",SHOTS[0]),
    ("MICRO_NATIVE_BREATH","flat"), ("MICRO_NATIVE_SHOT",SHOTS[1]),
    ("MICRO_NATIVE_REPEAT","flat"), ("MICRO_NATIVE_OVERLAP","flat"),
    ("MICRO_NATIVE_SHOT",SHOTS[2]), ("MICRO_NATIVE_SITE","slope"),
    ("MICRO_NATIVE_SHOT",SHOTS[3]), ("MICRO_NATIVE_BREATH","slope"),
    ("MICRO_NATIVE_PARTIAL","slope"), ("MICRO_NATIVE_SHOT",SHOTS[4]),
    ("MICRO_NATIVE_SHOT",SHOTS[5]), ("MICRO_NATIVE_RETURN","flat"),
    ("MICRO_NATIVE_SHOT",SHOTS[6]), ("MICRO_NATIVE_COMPLETE",""),
)
# A bevel-aware fixture reports geometry immediately after each measured breath.
# Require both sites, never accept a single site's evidence as complete.
BEVEL_ORDER = tuple(
    entry for pair in ORDER
    for entry in ((pair, ("MICRO_NATIVE_BEVEL", pair[1]))
                  if pair[0] == "MICRO_NATIVE_BREATH" else (pair,))
)
NUMBER = re.compile(r"[+-]?(?:[0-9]{1,12}(?:\.[0-9]{0,20})?|\.[0-9]{1,20})(?:[eE][+-]?[0-9]{1,3})?")
FIELD = re.compile(r"([a-z][a-z0-9_]*)=([^=\s]+)")


def number(row: dict[str, str], key: str) -> Decimal:
    raw=row[key]
    require(NUMBER.fullmatch(raw) is not None, f"Invalid native numerical field {key}={raw}")
    try:
        n=Decimal(raw)
    except InvalidOperation as exc:
        raise ProofError(f"Invalid native numerical field {key}={raw}") from exc
    require(n.is_finite(), f"Nonfinite native numerical field {key}={raw}")
    return n


def integer(row: dict[str,str],key:str)->int:
    raw=row[key]
    require(re.fullmatch(r"[0-9]{1,8}",raw) is not None,f"Invalid native integer {key}={raw}")
    return int(raw)


def true(row: dict[str,str],*keys:str)->None:
    for key in keys:
        require(row[key]=="true",f"Native geometry witness {key} was not true")


def read_markers(out_lines:list[str],err_lines:list[str],*,require_bevel:bool=False)->dict[tuple[str,str],dict[str,str]]:
    require(not any(line.strip().startswith(MARKERS) for line in err_lines),
            "Native proof marker unexpectedly present in stderr")
    observed:list[tuple[str,str]]=[]
    rows:dict[tuple[str,str],dict[str,str]]={}
    for raw in out_lines:
        line=raw.strip()
        tokens=line.split()
        if not tokens:continue
        marker=tokens[0]
        if any(m in line for m in MARKERS):
            require(marker in MARKERS,f"Malformed native marker prefix: {line}")
        if marker not in MARKERS:continue
        values:dict[str,str]={}
        for token in tokens[1:]:
            m=FIELD.fullmatch(token)
            require(m is not None,f"Malformed {marker} field: {token}")
            key,val=m.groups()
            require(key not in values,f"Duplicate {marker} field: {key}")
            values[key]=val
        require(set(values)==SCHEMA[marker],f"Missing or unexpected fields in {marker}: {sorted(values)}")
        discriminator=values.get("site",values.get("file",""))
        identity=(marker,discriminator)
        require(identity not in rows,f"Duplicate native marker: {identity}")
        rows[identity]=values
        observed.append(identity)
    bevel_present=any(marker=="MICRO_NATIVE_BEVEL" for marker,_ in observed)
    require(not require_bevel or bevel_present,
            "No measured bevel geometry: legacy mechanical proof cannot satisfy --require-bevel")
    expected=BEVEL_ORDER if bevel_present else ORDER
    require(tuple(observed)==expected,
            f"Missing, extra, or out-of-sequence native markers: expected {expected}; observed {observed}")
    return rows


def check_site(row:dict[str,str])->dict[str,object]:
    require(integer(row,"seed")==42,"Unexpected native fixture seed")
    true(row,"dry")
    slope=number(row,"slope_deg")
    if row["site"]=="flat":
        require(0<=slope<=FLAT_MAX_SLOPE,f"Flat fixture slope outside ≤2°: {slope}")
    else:
        require(SLOPE_MIN<=slope<=Decimal("45"),f"Sloped fixture must genuinely slope ≥6°: {slope}")
    require(re.fullmatch(r"[0-9a-f]{16}",row["earth_hash"]) is not None
            and row["earth_hash"]!="0"*16,"Invalid native immutable-earth FNV-1a witness")
    return {"site":row["site"],"seed":42,"slope_deg":str(slope),"dry":True,"earth_hash":row["earth_hash"]}


def check_breath(row:dict[str,str])->dict[str,object]:
    budget,change=number(row,"budget_m2"),number(row,"changed_m2")
    radius,reach=number(row,"radius_m"),number(row,"reach_m")
    clear=number(row,"clear_m2")
    require(budget==BUDGET,f"Wrong standard breath budget: {budget}")
    require(BUDGET-BUDGET_TOL<=change<=BUDGET,
            f"Standard breath changed area {change} outside [{BUDGET-BUDGET_TOL}, {BUDGET}]")
    require(abs(radius-RADIUS)<=RADIUS_TOL,f"Wrong standard breath radius: {radius}")
    require(0<reach<=REACH,f"Wrong actual standard breath reach: {reach}")
    require(MIN_CLEAR < clear <= change+CLEAR_SINGLE_TOL,
            f"Settled opaque geometry clear area {clear} inconsistent with {change} credited m²")
    partial=integer(row,"partial_vertices")
    require(0<partial<=262144,"Settled geometry must preserve a bounded partial-depth fringe")
    true(row,"earth_unchanged","opaque")
    return {"site":row["site"],"budget_m2":str(budget),"changed_m2":str(change),
            "radius_m":str(radius),"reach_m":str(reach),"clear_planar_m2":str(clear),
            "partial_vertices":partial,"earth_unchanged":True,"opaque":True}


def check_bevel(row:dict[str,str],breath:dict[str,object])->dict[str,object]:
    """Verify fixture geometry witnesses, not the appearance of a screenshot.

    This is deliberately separate from both ordinary area accounting and
    subjective review. Counts come from the rendered fixture mesh, which
    cannot certify production renderer wiring by itself.
    """
    top=integer(row,"top_triangles")
    skirt=integer(row,"skirt_triangles")
    tapered=integer(row,"tapered_vertices")
    full=integer(row,"full_vertices")
    clear=number(row,"clear_m2")
    tangent=number(row,"max_tangent_m")
    require(0<top<=524288,"Bevel must contain a bounded nonempty top mesh")
    require(skirt==0,"Bevel contains vertical skirt triangles")
    require(0<tapered<=3*top and 0<full<=3*top and tapered+full<=3*top,
            "Bevel needs both genuinely tapered and untouched full-depth vertices")
    require(abs(clear-Decimal(breath["clear_planar_m2"]))<=CLEAR_SINGLE_TOL,
            "Bevel changes the certified exact clear area")
    require(0<=tangent<=TANGENT_TOL,"Bevel displacement is not support-normal-only")
    true(row,"opaque","earth_unchanged")
    return {"site":row["site"],"top_triangles":top,"skirt_triangles":skirt,
            "tapered_vertices":tapered,"full_vertices":full,"clear_planar_m2":str(clear),
            "max_tangent_m":str(tangent),"opaque":True,"earth_unchanged":True}


def check_geometry(rows:dict[tuple[str,str],dict[str,str]])->dict[str,object]:
    flat_site=check_site(rows[("MICRO_NATIVE_SITE","flat")])
    slope_site=check_site(rows[("MICRO_NATIVE_SITE","slope")])
    require(flat_site["earth_hash"]!=slope_site["earth_hash"],
            "Flat and slope support hashes unexpectedly identify the same fixture")
    flat=check_breath(rows[("MICRO_NATIVE_BREATH","flat")])
    slope=check_breath(rows[("MICRO_NATIVE_BREATH","slope")])
    bevels=[]
    if ("MICRO_NATIVE_BEVEL","flat") in rows:
        bevels=[check_bevel(rows[("MICRO_NATIVE_BEVEL","flat")],flat),
                check_bevel(rows[("MICRO_NATIVE_BEVEL","slope")],slope)]
    flat_credit=Decimal(flat["changed_m2"])
    slope_credit=Decimal(slope["changed_m2"])
    flat_clear=Decimal(flat["clear_planar_m2"])

    repeat=number(rows[("MICRO_NATIVE_REPEAT","flat")],"new_area")
    require(0<=repeat<=REPEAT_TOL,f"Repeated standard breath credited nonzero area: {repeat}")
    overlap=rows[("MICRO_NATIVE_OVERLAP","flat")]
    overlap_credit=number(overlap,"changed_m2")
    shift=number(overlap,"shift_m")
    before_clear=number(overlap,"clear_before_m2")
    after_clear=number(overlap,"clear_after_m2")
    require(0<overlap_credit<flat_credit,
            f"Overlapping breath must credit only the new fraction, got {overlap_credit}")
    require(abs(shift-OVERLAP_SHIFT)<=SHIFT_TOL,f"Unexpected overlapping aim shift: {shift}")
    require(abs(before_clear-flat_clear)<=CLEAR_UNION_TOL,"Before-overlap geometry disagrees with settled flat breath")
    require(before_clear<after_clear<=flat_credit+repeat+overlap_credit+CLEAR_UNION_TOL,
            "Overlap did not enlarge the clear geometry or exposed uncredited area")

    part=rows[("MICRO_NATIVE_PARTIAL","slope")]
    full=number(part,"full_depth_m")
    min_depth,max_depth=number(part,"min_depth_m"),number(part,"max_depth_m")
    partial_clear=number(part,"clear_m2")
    tangential=number(part,"max_tangent_m")
    true(part,"opaque","earth_unchanged")
    require(abs(full-NOMINAL_DEPTH)<=DEPTH_TOL,"Wrong nominal snow-shell geometry depth")
    require(0<min_depth<full and min_depth<=max_depth and full-DEPTH_TOL<=max_depth<=full+DEPTH_TOL,
            f"Partial depth must shrink locally while untouched depth stays full: {min_depth}, {max_depth}")
    require(partial_clear==0,"Partially melted opaque snow has a prematurely clear hole")
    require(0<=tangential<=TANGENT_TOL,
            f"Snow depth moved tangentially rather than toward its support: {tangential}")

    returned=rows[("MICRO_NATIVE_RETURN","flat")]
    true(returned,"same_mesh","same_snapshot","earth_unchanged")
    return_clear=number(returned,"clear_m2")
    require(abs(return_clear-after_clear)<=CLEAR_UNION_TOL,
            f"Returned flat area geometry differs from previous overlap: {return_clear} vs {after_clear}")

    complete=rows[("MICRO_NATIVE_COMPLETE","")]
    total,balance=number(complete,"area_m2"),number(complete,"balance")
    expected=flat_credit+slope_credit+repeat+overlap_credit
    require(abs(total-expected)<=LEDGER_TOL,
            f"Completion area does not match all authoritative receipts: {total} != {expected}")
    require(abs(balance-total)<=LEDGER_TOL,"Completion balance does not match authoritative area ledger")
    require(integer(complete,"shots")==len(SHOTS),"Native fixture did not complete seven screenshot phases")
    return {
        "sites":[flat_site,slope_site],"breaths":[flat,slope],
        "bevel_geometry_witnessed":bool(bevels),"bevels":bevels,
        "repeat_new_area_m2":str(repeat),
        "overlap":{"changed_m2":str(overlap_credit),"shift_m":str(shift),
                   "clear_before_planar_m2":str(before_clear),"clear_after_planar_m2":str(after_clear)},
        "partial":{"full_depth_m":str(full),"min_depth_m":str(min_depth),"max_depth_m":str(max_depth),
                   "clear_planar_m2":str(partial_clear),"max_tangent_m":str(tangential),
                   "opaque":True,"earth_unchanged":True},
        "return":{"same_mesh":True,"same_snapshot":True,"earth_unchanged":True,
                  "clear_planar_m2":str(return_clear)},
        "complete":{"area_m2":str(total),"balance":str(balance),"shots":len(SHOTS)},
    }


def check_runtime(out_lines:list[str],err_lines:list[str])->dict[str,object]:
    all_lines=out_lines+err_lines
    adapters=[line for line in all_lines if "bevy_render::renderer: AdapterInfo" in line]
    require(len(adapters)==1,"Missing or duplicate native Bevy renderer adapter marker")
    adapter=adapters[0]
    name=re.search(r'\bname:\s*"([^"]+)"',adapter)
    backend=re.search(r"\bbackend:\s*([A-Za-z0-9_]+)",adapter)
    device=re.search(r"\bdevice_type:\s*([A-Za-z0-9_]+)",adapter)
    require(name is not None and backend is not None and device is not None,
            "Malformed native Bevy renderer adapter marker")
    require(device.group(1) in ("DiscreteGpu","IntegratedGpu"),"Micro proof lacks hardware GPU adapter marker")
    windows=[line for line in all_lines if "bevy_winit::system: Creating new window" in line and WINDOW in line]
    require(len(windows)==1,"Missing or duplicate native micro fixture window marker")
    saves=[]
    for source,lines in (("stdout",out_lines),("stderr",err_lines)):
        for idx,line in enumerate(lines):
            if "Screenshot saved to " not in line:continue
            path=line.split("Screenshot saved to ",1)[1].strip().strip('"')
            norm=PurePosixPath(path.replace("\\","/"))
            if norm.name in SHOTS:saves.append((source,idx,norm))
    for shot in SHOTS:
        require(sum(p.name==shot for _,_,p in saves)==1,
                f"Missing or duplicate original native screenshot save marker: {shot}")
    require(len(saves)==len(SHOTS),"Unexpected E247 micro screenshot save markers")
    require(tuple(p.name for _,_,p in saves)==SHOTS and len({source for source,_,_ in saves})==1,
            "Native micro screenshot saves out of sequence")
    require(len({p.parent for _,_,p in saves})==1,"Native screenshot saves point to different proof directories")
    return {"adapter_name":name.group(1),"backend":backend.group(1),"device_type":device.group(1),
            "native_window_marker":True,"screenshot_save_markers":list(SHOTS)}


def validate(proof:Path,*,allow_synthetic:bool=False,require_bevel:bool=False)->dict[str,object]:
    """Fail closed on missing/conflicting native evidence without any writes."""
    require(proof.is_dir(),f"Proof directory not found: {proof}")
    stamps:dict[str,tuple[int,int,int]]={}
    stdout=read_file(proof,"stdout.log",MAX_LOG_BYTES,stamps)
    stderr=read_file(proof,"stderr.log",MAX_LOG_BYTES,stamps)
    out_lines,err_lines=log_lines(stdout,"stdout.log"),log_lines(stderr,"stderr.log")
    synthetic=any(SYNTHETIC in line for line in out_lines+err_lines)
    require(not synthetic or allow_synthetic,"Synthetic fixture is not native evidence")
    failures=[line for line in out_lines+err_lines if LOG_ERROR.search(line) or OTHER_FAILURE.search(line)]
    require(not failures,f"Native log reports a failure: {failures[0] if failures else ''}")
    witnesses=check_geometry(read_markers(out_lines,err_lines,require_bevel=require_bevel))
    runtime=check_runtime(out_lines,err_lines)
    screens=[png_info(read_file(proof,n,MAX_PNG_BYTES,stamps),n) for n in SHOTS]
    require(len({(p["width"],p["height"],p["pixel_encoding"]) for p in screens})==1,
            "Native screenshot viewport dimensions or encoding changed")
    hashes=[s["decoded_pixel_sha256"] for s in screens]
    # Before -> settled, overlap -> before, and genuine opaque partial ->
    # settled must differ in actual decoded framebuffer pixels. The returned
    # camera can legitimately reproduce the exact overlap pixels; do not
    # mistake identical returned evidence for an error when persistence holds.
    pairs=((0,1),(1,2),(3,4),(4,5),(3,5),(0,6))
    for a,b in pairs:
        require(hashes[a]!=hashes[b],
                f"Native decoded pixels unchanged between {SHOTS[a]} and {SHOTS[b]}")
    for path,before in stamps.items():
        require(file_stamp(proof/path)==before,f"Proof changed during verification: {path}")
    return {
        "status":"pass",
        "scope":"synthetic self-test only" if synthetic else "supplied native micro log and original PNG integrity",
        "visual_acceptance":False,
        "production_renderer_verified":False,
        "bevel_required":require_bevel,
        "gpu_performance_measured":False,
        "process_exit_verified":False,
        "runtime":runtime,
        "reference":{"breath_budget_m2":str(BUDGET),"budget_shortfall_tolerance_m2":str(BUDGET_TOL),
            "radius_m":str(RADIUS),"nominal_snow_depth_m":str(NOMINAL_DEPTH),
            "repeat_tolerance_m2":str(REPEAT_TOL),"max_tangent_tolerance_m":str(TANGENT_TOL)},
        **witnesses,
        "pixel_comparisons":{"required_differences":[[SHOTS[a],SHOTS[b]] for a,b in pairs],
                             "return_pixels_equal_overlap":hashes[6]==hashes[2]},
        "logs":[{"path":"stdout.log","bytes":len(stdout),"sha256":digest(stdout)},
                {"path":"stderr.log","bytes":len(stderr),"sha256":digest(stderr)}],
        "screenshots":screens,
    }


@functools.lru_cache(maxsize=32)
def fixture_png(index:int)->bytes:
    return synthetic_png(20+index,mode=index%5)


def synthetic_fixture(root:Path,*,bevel:bool=False)->None:
    """Explicit synthetic fixture; never a source of native evidence."""
    lines=[
        SYNTHETIC,
        "MICRO_NATIVE_SITE site=flat seed=42 slope_deg=0.850000 dry=true earth_hash=0123456789abcdef",
        f"MICRO_NATIVE_SHOT file={SHOTS[0]}",
        "MICRO_NATIVE_BREATH site=flat budget_m2=0.010000000 changed_m2=0.009977000 radius_m=0.056419 reach_m=0.381000 clear_m2=0.006200000 partial_vertices=160 earth_unchanged=true opaque=true",
        f"MICRO_NATIVE_SHOT file={SHOTS[1]}",
        "MICRO_NATIVE_REPEAT site=flat new_area=0.00000000",
        "MICRO_NATIVE_OVERLAP site=flat changed_m2=0.006200000 shift_m=0.060 clear_before_m2=0.006200000 clear_after_m2=0.011900000",
        f"MICRO_NATIVE_SHOT file={SHOTS[2]}",
        "MICRO_NATIVE_SITE site=slope seed=42 slope_deg=9.750000 dry=true earth_hash=fedcba9876543210",
        f"MICRO_NATIVE_SHOT file={SHOTS[3]}",
        "MICRO_NATIVE_BREATH site=slope budget_m2=0.010000000 changed_m2=0.009990000 radius_m=0.056419 reach_m=0.380000 clear_m2=0.006500000 partial_vertices=170 earth_unchanged=true opaque=true",
        "MICRO_NATIVE_PARTIAL site=slope full_depth_m=0.150000 min_depth_m=0.075000 max_depth_m=0.150000 clear_m2=0.000000000 max_tangent_m=0.0000004 opaque=true earth_unchanged=true",
        f"MICRO_NATIVE_SHOT file={SHOTS[4]}",
        f"MICRO_NATIVE_SHOT file={SHOTS[5]}",
        "MICRO_NATIVE_RETURN site=flat same_mesh=true same_snapshot=true earth_unchanged=true clear_m2=0.011900000",
        f"MICRO_NATIVE_SHOT file={SHOTS[6]}",
        "MICRO_NATIVE_COMPLETE area_m2=0.026167000 balance=0.026167000 shots=7",
    ]
    if bevel:
        for site,clear in (("flat","0.006200000"),("slope","0.006500000")):
            breath_at=next(i for i,line in enumerate(lines) if line.startswith(f"MICRO_NATIVE_BREATH site={site} "))
            lines.insert(breath_at+1,f"MICRO_NATIVE_BEVEL site={site} top_triangles=3840 skirt_triangles=0 "
                         f"tapered_vertices=1020 full_vertices=7240 clear_m2={clear} "
                         "max_tangent_m=0.0000005 opaque=true earth_unchanged=true")
    (root/"stdout.log").write_text("\n".join(lines)+"\n",encoding="utf-8")
    (root/"stderr.log").write_text("\n".join([
        'INFO bevy_render::renderer: AdapterInfo { name: "SyntheticTestGPU", device_type: DiscreteGpu, backend: Vulkan }',
        f"INFO bevy_winit::system: Creating new window {WINDOW}",
        "WARN gilrs::gamepad: No mapping found for UUID test",
        "INFO local diagnostic max_tangent_error_m=0.0",
    ]+[f"INFO bevy_render::view::window::screenshot: Screenshot saved to SYNTHETIC/{name}" for name in SHOTS])+"\n",
    encoding="utf-8")
    for i,name in enumerate(SHOTS):
        # The return is intentionally identical to the overlap image in this
        # fixture, verifying that exact persistence is not rejected.
        (root/name).write_bytes(fixture_png(2 if i==6 else i))


class ProbeSelfTests(unittest.TestCase):
    def setUp(self)->None:
        temp=tempfile.TemporaryDirectory(prefix="SYNTHETIC-E247-MICRO-")
        self.addCleanup(temp.cleanup)
        self.root=Path(temp.name)
        synthetic_fixture(self.root)
    def verify(self)->dict[str,object]:
        return validate(self.root,allow_synthetic=True)
    def change(self,old:str,new:str,file:str="stdout.log")->None:
        path=self.root/file
        text=path.read_text(encoding="utf-8")
        self.assertIn(old,text)
        path.write_text(text.replace(old,new,1),encoding="utf-8")

    def test_valid_synthetic_and_identical_return_allowed(self)->None:
        report=self.verify()
        self.assertEqual(report["status"],"pass")
        self.assertEqual(report["scope"],"synthetic self-test only")
        self.assertFalse(report["visual_acceptance"])
        self.assertFalse(report["process_exit_verified"])
        self.assertTrue(report["pixel_comparisons"]["return_pixels_equal_overlap"])
        self.assertEqual(report,self.verify())

    def test_legacy_mechanical_pass_does_not_pass_stronger_bevel_gate(self)->None:
        self.assertFalse(self.verify()["bevel_geometry_witnessed"])
        with self.assertRaisesRegex(ProofError,"No measured bevel geometry"):
            validate(self.root,allow_synthetic=True,require_bevel=True)

    def test_both_measured_bevel_sites_preserve_clear_area_not_visual_approval(self)->None:
        synthetic_fixture(self.root,bevel=True)
        report=validate(self.root,allow_synthetic=True,require_bevel=True)
        self.assertTrue(report["bevel_geometry_witnessed"])
        self.assertFalse(report["visual_acceptance"])
        self.assertFalse(report["production_renderer_verified"])
        self.assertEqual([v["site"] for v in report["bevels"]],["flat","slope"])
        self.assertTrue(self.verify()["bevel_geometry_witnessed"])

    def test_bevel_requires_both_sites_even_when_optional(self)->None:
        synthetic_fixture(self.root,bevel=True)
        log=self.root/"stdout.log"
        log.write_text("\n".join(l for l in log.read_text(encoding="utf-8").splitlines()
                                 if not l.startswith("MICRO_NATIVE_BEVEL site=slope"))+"\n",encoding="utf-8")
        with self.assertRaisesRegex(ProofError,"out-of-sequence"):
            self.verify()

    def test_bevel_geometry_rejects_vertical_skirts_untapered_or_exaggerated_fringe(self)->None:
        cases=(("top_triangles=3840","top_triangles=0","top mesh"),
               ("skirt_triangles=0","skirt_triangles=1","vertical skirt"),
               ("tapered_vertices=1020","tapered_vertices=0","genuinely tapered"),
               ("full_vertices=7240","full_vertices=0","untouched"),
               ("tapered_vertices=1020","tapered_vertices=10000000","genuinely tapered"),
               ("full_vertices=7240 clear_m2=0.006200000","full_vertices=7240 clear_m2=0.009000000","clear area"),
               ("max_tangent_m=0.0000005","max_tangent_m=0.001","support-normal"),
               ("max_tangent_m=0.0000005 opaque=true","max_tangent_m=0.0000005 opaque=false","not true"))
        for old,new,msg in cases:
            synthetic_fixture(self.root,bevel=True);self.change(old,new)
            with self.assertRaisesRegex(ProofError,msg):
                self.verify()

    def test_synthetic_not_native_evidence(self)->None:
        with self.assertRaisesRegex(ProofError,"Synthetic"):
            validate(self.root)

    def test_bad_standard_breath_area_radius_reach(self)->None:
        cases=(("changed_m2=0.009977000","changed_m2=0.010001000","outside"),
               ("changed_m2=0.009977000","changed_m2=0.009899000","outside"),
               ("budget_m2=0.010000000","budget_m2=0.02","budget"),
               ("radius_m=0.056419","radius_m=0.56","radius"),
               ("reach_m=0.381000","reach_m=0.501","reach"))
        for old,new,msg in cases:
            synthetic_fixture(self.root);self.change(old,new)
            with self.assertRaisesRegex(ProofError,msg):
                self.verify()

    def test_repeat_and_overlap_accounting(self)->None:
        cases=(("new_area=0.00000000","new_area=0.00010000","Repeated"),
               ("changed_m2=0.006200000","changed_m2=0.009990000","new fraction"),
               ("shift_m=0.060","shift_m=0.016","shift"),
               ("clear_after_m2=0.011900000","clear_after_m2=0.020000000","uncredited"),
               ("clear_before_m2=0.006200000","clear_before_m2=0.004300000","disagrees"))
        for old,new,msg in cases:
            synthetic_fixture(self.root);self.change(old,new)
            with self.assertRaisesRegex(ProofError,msg):
                self.verify()

    def test_visible_clear_and_opaque_depth(self)->None:
        cases=(("clear_m2=0.006200000","clear_m2=0.011200000","clear area"),
               ("partial_vertices=160","partial_vertices=0","fringe"),
               ("min_depth_m=0.075000","min_depth_m=0.000000","Partial depth"),
               ("clear_m2=0.000000000","clear_m2=0.000100000","prematurely clear"),
               ("max_tangent_m=0.0000004","max_tangent_m=0.005","tangentially"),
               ("opaque=true","opaque=false","not true"))
        for old,new,msg in cases:
            synthetic_fixture(self.root);self.change(old,new)
            with self.assertRaisesRegex(ProofError,msg):
                self.verify()

    def test_distinct_immutable_level_and_slope_support(self)->None:
        cases=(("slope_deg=0.850000","slope_deg=7.100000","Flat fixture"),
               ("slope_deg=9.750000","slope_deg=0.500000","Sloped fixture"),
               ("earth_unchanged=true","earth_unchanged=false","not true"),
               ("earth_hash=fedcba9876543210","earth_hash=0123456789abcdef","same fixture"),
               ("dry=true","dry=false","not true"))
        for old,new,msg in cases:
            synthetic_fixture(self.root);self.change(old,new)
            with self.assertRaisesRegex(ProofError,msg):
                self.verify()

    def test_persistent_return_and_completion_ledger(self)->None:
        cases=(("same_snapshot=true","same_snapshot=false","not true"),
               ("same_mesh=true","same_mesh=false","not true"),
               ("earth_unchanged=true clear_m2=0.011900000","earth_unchanged=true clear_m2=0.001000000","Returned"),
               ("area_m2=0.026167000","area_m2=0.030000000","Completion area"),
               ("balance=0.026167000","balance=0.000000000","balance"),
               ("shots=7","shots=6","seven"))
        for old,new,msg in cases:
            synthetic_fixture(self.root);self.change(old,new)
            with self.assertRaisesRegex(ProofError,msg):
                self.verify()

    def test_missing_duplicate_and_wrong_marker_order(self)->None:
        self.change("MICRO_NATIVE_COMPLETE","MICRO_NATIVE_PENDING")
        with self.assertRaisesRegex(ProofError,"Missing, extra"):
            self.verify()
        synthetic_fixture(self.root)
        log=self.root/"stdout.log";text=log.read_text(encoding="utf-8")
        line=next(l for l in text.splitlines() if l.startswith("MICRO_NATIVE_REPEAT"))
        log.write_text(text+line+"\n",encoding="utf-8")
        with self.assertRaisesRegex(ProofError,"Duplicate"):
            self.verify()
        synthetic_fixture(self.root)
        lines=log.read_text(encoding="utf-8").splitlines()
        lines[2],lines[3]=lines[3],lines[2]
        log.write_text("\n".join(lines)+"\n",encoding="utf-8")
        with self.assertRaisesRegex(ProofError,"out-of-sequence"):
            self.verify()

    def test_original_png_missing_crc_and_decoded_phase_difference(self)->None:
        path=self.root/SHOTS[1];path.unlink()
        with self.assertRaisesRegex(ProofError,"Missing or nonregular"):
            self.verify()
        damaged=bytearray(fixture_png(1));damaged[29]^=0x01
        path.write_bytes(damaged)
        with self.assertRaisesRegex(ProofError,"PNG CRC"):
            self.verify()
        path.write_bytes(synthetic_png(20,mode=4,metadata=b"same decoded before pixel data"))
        with self.assertRaisesRegex(ProofError,"decoded pixels unchanged"):
            self.verify()

    def test_native_gpu_window_original_save_markers_and_errors(self)->None:
        for old,new,msg in (
            ("device_type: DiscreteGpu","device_type: Cpu","hardware GPU"),
            (WINDOW,"unrelated window","window marker"),
            (f"Screenshot saved to SYNTHETIC/{SHOTS[4]}",f"Screenshot missing {SHOTS[4]}","save marker")):
            synthetic_fixture(self.root);self.change(old,new,"stderr.log")
            with self.assertRaisesRegex(ProofError,msg):
                self.verify()
        for error in ("WARN render: shader compilation failed","ERROR bevy_asset: texture missing",
                      "thread 'main' panicked at src/micro.rs:1","GPUValidationError: invalid bind group"):
            synthetic_fixture(self.root)
            p=self.root/"stderr.log";p.write_text(p.read_text(encoding="utf-8")+error+"\n",encoding="utf-8")
            with self.assertRaisesRegex(ProofError,"reports a failure"):
                self.verify()


def main()->int:
    parser=argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter)
    source=parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--proof",type=Path,help="directory with real native stdout/stderr and seven PNGs")
    source.add_argument("--self-test",action="store_true",help="run explicitly synthetic unit tests")
    parser.add_argument("--require-bevel",action="store_true",help="require both measured top-only bevel witnesses; reject the old skirt fixture")
    parser.add_argument("--json",action="store_true",help="print deterministic detailed JSON")
    args=parser.parse_args()
    if args.self_test:
        suite=unittest.defaultTestLoader.loadTestsFromTestCase(ProbeSelfTests)
        return 0 if unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful() else 1
    try:
        report=validate(args.proof,require_bevel=args.require_bevel)
    except (ProofError,OSError) as exc:
        if args.json:print(json.dumps({"status":"fail","error":str(exc)},sort_keys=True))
        else:print(f"E247_MICRO_PROBE_FAIL {exc}")
        return 1
    if args.json:
        print(json.dumps(report,indent=2,sort_keys=True))
    else:
        print("E247_MICRO_PROBE_PASS mechanical checks only; visual/performance/exit approval separate")
        if report["bevel_geometry_witnessed"]:
            print("Bevel geometry witnessed on both fixture sites; production renderer and visual approval remain separate")
            for bevel in report["bevels"]:
                print(f"{bevel['site']} bevel: top={bevel['top_triangles']} skirts={bevel['skirt_triangles']} "
                      f"tapered={bevel['tapered_vertices']} full={bevel['full_vertices']}")
        else:
            print("No bevel geometry witness: legacy mechanical proof only (use --require-bevel to fail closed)")
        for breath,site in zip(report["breaths"],report["sites"]):
            print(f"{site['site']} slope={site['slope_deg']}°: standard credit={breath['changed_m2']} m², "
                  f"clear opaque shell={breath['clear_planar_m2']} m²")
        print(f"Repeat={report['repeat_new_area_m2']} m²; overlap={report['overlap']['changed_m2']} m²; "
              f"partial depth={report['partial']['min_depth_m']} m; returned clear={report['return']['clear_planar_m2']} m²")
        for screen in report["screenshots"]:
            print(f"{screen['path']} {screen['width']}x{screen['height']} sha256={screen['sha256']}")
    return 0


if __name__=="__main__":
    raise SystemExit(main())
