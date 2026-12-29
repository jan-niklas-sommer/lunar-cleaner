"""E281 HD bank: bounded offline woody collision-envelope measurement.

Actual model-space triangle clipping and horizontal section loops, not a
placement/spacing radius. Multiple grounded woody shells are legitimate.
Conservative XZ cells preserve separated branches and limiting height bands.
Open/ambiguous sections remain explicit unsupported diagnostics. No native
collider, rigid-body, ground support, or LOD activation is asserted here.
"""
from __future__ import annotations

import math
from collections import defaultdict
from test_forest_tree_anchors import slab_points, woody_components

# Mirrors global_decor_render::nature_species and DecorBodyPose::plant;
# layout.rs scale_hint is .80 + .45 * rand01. These are geometry diagnostics
# for the GLOBAL path, not the legacy local preview's .90..1.50 scale.
GLOBAL_SCALE_CAP = {
    "conifers/pine_a": 1.25, "conifers/pine_b": 1.25,
    "conifers/pine_sparse": 1.25, "conifers/pine_sapling": .48,
    "conifers/creeping_mountain_pine": .66,
    "trees/broadleaf_canopy": 1.25, "trees/frost_willow_a": .62,
    "trees/frost_willow_b": .54, "trees/frost_willow_c": .48,
    "trees/birch_a": 1.25, "trees/birch_b": 1.25,
    "trees/mountain_birch": .56, "trees/dead_tree": 1.,
}
# Exact movement_settings, not a new game balance proposal.
STAND_BODY = 1.74
CROUCH_BODY = .65
STEP = .25
JUMP_HEIGHT = 4.5**2 / (2 * 9.81)
CELL_M = .075
BAND_M = .15
# Deliberately non-f32 horizontal planes: avoid exact artist-vertex plane
# coincidences without altering measured geometry or per-LOD band identity.
PLANE_OFFSET = .000123456789
GROUND_BAND = .03
EPS = 1e-6
MAX_GRID_SIDE = 512
MAX_CELLS_PER_BAND = 32768
MAX_SPANS_PER_BAND = 2048
MAX_SECTION_EDGES = 32768


def global_scale_bounds(stem):
    cap = GLOBAL_SCALE_CAP[stem]
    return min(.80, cap), min(1.25, cap)


def plane(k):
    return k * BAND_M + PLANE_OFFSET


def clip_axis(poly, axis, bound, above):
    if not poly:
        return []
    out = []
    for a, b in zip(poly, poly[1:] + poly[:1]):
        ain = a[axis] >= bound if above else a[axis] <= bound
        bin = b[axis] >= bound if above else b[axis] <= bound
        if ain:
            out.append(a)
        if ain != bin:
            t = (bound-a[axis])/(b[axis]-a[axis])
            c = [x+t*(y-x) for x, y in zip(a, b)]
            c[axis] = bound
            out.append(tuple(c))
    return out


def projected_slab(tri, lo, hi):
    clipped = clip_axis(clip_axis(list(tri), 1, lo, True), 1, hi, False)
    return [(v[0], v[2]) for v in clipped]


def section_loops(group, y):
    """Weld shared triangle section endpoints; require actual closed cycles.

    This works for open-bottom meshes at positive height. Distinct grounded
    components and overlapping shells need not have one unique winding ray.
    Coplanar or non-manifold cross-sections are never called solid bounds.
    """
    points, edges = {}, set()
    for tri in group:
        below = [p[1] < y for p in tri]
        if all(below) or not any(below):
            continue
        hit = []
        for a, b in zip(tri, tri[1:] + tri[:1]):
            if (a[1] < y) == (b[1] < y):
                continue
            t = (y-a[1])/(b[1]-a[1])
            p = (a[0]+t*(b[0]-a[0]), a[2]+t*(b[2]-a[2]))
            key = tuple(round(v / EPS) for v in p)
            points.setdefault(key, p)
            hit.append(key)
        if len(hit) != 2:
            return None
        if hit[0] == hit[1]:
            # Collapse a sub-weld-length edge, but retain the exact clipped
            # triangle surface. The remaining graph must still close.
            continue
        edges.add(tuple(sorted(hit)))
        if len(edges) > MAX_SECTION_EDGES:
            return None
    if not edges:
        return []
    neighbors = defaultdict(set)
    for a, b in edges:
        neighbors[a].add(b)
        neighbors[b].add(a)
    if any(len(ns) != 2 for ns in neighbors.values()):
        return None
    todo, loops = set(edges), []
    while todo:
        start, cur = min(todo)
        prev, loop, visited = start, [start], {start}
        todo.remove((start, cur))
        while cur != start:
            if cur in visited:
                return None
            loop.append(cur)
            visited.add(cur)
            nxt = next(iter(neighbors[cur] - {prev}))
            edge = tuple(sorted((cur, nxt)))
            if edge not in todo:
                return None
            todo.remove(edge)
            prev, cur = cur, nxt
        polygon = [points[k] for k in loop]
        if len(polygon) < 3 or abs(sum(a[0]*b[1]-a[1]*b[0]
                for a,b in zip(polygon,polygon[1:]+polygon[:1]))) <= EPS**2:
            return None
        loops.append(polygon)
    return loops


def hull(points):
    """Ground support witness only; NEVER use this convex hull as collision."""
    p = sorted(set(points))
    def side(a,b,c):
        return (b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])
    def half(seq):
        out = []
        for v in seq:
            while len(out) >= 2 and side(out[-2], out[-1], v) <= 0.:
                out.pop()
            out.append(v)
        return out
    return half(p)[:-1] + half(reversed(p))[:-1] if len(p) >= 3 else p


def ground_witness(groups):
    grounded, bases, sections = 0, [], []
    for group in groups:
        pts = [(v[0],v[2]) for tri in group
               for v in slab_points(tri,-GROUND_BAND,GROUND_BAND)]
        if not pts:
            continue
        # Any independently grounded wood shell with an actual positive
        # closed section qualifies. Multiple roots/buttresses are expected.
        proof = []
        for y in (.02+PLANE_OFFSET,.08+PLANE_OFFSET,.15+PLANE_OFFSET):
            loops = section_loops(group,y)
            if loops:
                proof = [{"y_m":y,"closed_loops":len(loops)}]
                break
        if not proof:
            continue
        grounded += 1
        bases.extend(pts)
        sections.extend(proof)
    footprint = hull(bases)
    # The Ground pivot can be between several real rooted supports, but a
    # floating/off-pivot mesh does not acquire an invented radial collider.
    centered = len(footprint) >= 3 and all(
        (b[0]-a[0])*(-a[1])-(b[1]-a[1])*(-a[0]) >= -EPS
        for a,b in zip(footprint,footprint[1:]+footprint[:1]))
    return {"rooted_components":grounded,"origin_in_ground_support_hull":centered,
            "near_ground_hull_xz_m":footprint,"positive_sections":sections,
            "basal_extent_m":max((math.hypot(*p) for p in bases),default=0.)}


def cell_range(lo, hi):
    a, b = math.floor((lo-EPS)/CELL_M), math.floor((hi+EPS)/CELL_M)
    if b-a+1 > MAX_GRID_SIDE or max(abs(a),abs(b)) > MAX_GRID_SIDE:
        raise ValueError("measured collision grid exceeds bound")
    return range(a,b+1)


def add_span(cells,z,xs):
    cells.update((x,z) for x in xs)
    if len(cells) > MAX_CELLS_PER_BAND:
        raise ValueError("measured collision band exceeds cell budget")


def project_convex(cells, poly):
    """Actual clipped convex surface intersects each occupied XZ cell."""
    if not poly:
        return
    for z in cell_range(min(v[1] for v in poly),max(v[1] for v in poly)):
        row=clip_axis(clip_axis(poly,1,z*CELL_M-EPS,True),1,(z+1)*CELL_M+EPS,False)
        if row:
            add_span(cells,z,cell_range(min(v[0] for v in row),max(v[0] for v in row)))


def fill_loop(cells,loop):
    # Boundary cells are conservative. Interior uses scanline parity, not a
    # convex footprint that could fill the space between splayed branches.
    edges=list(zip(loop,loop[1:]+loop[:1]))
    for a,b in edges:
        project_convex(cells,[a,b])
    for z in cell_range(min(p[1] for p in loop),max(p[1] for p in loop)):
        center=(z+.5)*CELL_M
        xs=sorted(a[0]+(center-a[1])*(b[0]-a[0])/(b[1]-a[1])
                  for a,b in edges if (a[1] <= center < b[1]) or (b[1] <= center < a[1]))
        if len(xs)%2:
            raise ValueError("ambiguous closed section parity")
        for lo,hi in zip(xs[::2],xs[1::2]):
            # All center-contained cells; every other intersecting cell must
            # meet a boundary already included above. Separate loops union.
            add_span(cells,z,cell_range(lo,hi))


def row_spans(cells):
    rows=defaultdict(list)
    for x,z in cells:
        rows[z].append(x)
    out=[]
    for z in sorted(rows):
        ordered=sorted(rows[z]); start=end=ordered[0]
        for x in ordered[1:]:
            if x==end+1:
                end=x
            else:
                out.append([z,start,end]);start=end=x
        out.append([z,start,end])
    if len(out)>MAX_SPANS_PER_BAND:
        raise ValueError("measured collision band exceeds row-span budget")
    return out


def cells_from(spans):
    return {(x,z) for z,a,b in spans for x in range(a,b+1)}


def collision_diagnostic(wood, scales):
    groups=woody_components([("wood",tri) for tri in wood])
    support=ground_witness(groups)
    result={"status":"unsupported_ground_support","global_scale_min_max":list(scales),
            "ground_support":support,"cell_m":CELL_M,"band_m":BAND_M,
            "standing_body_m":STAND_BODY,"crouched_body_m":CROUCH_BODY,
            "step_assist_m":STEP,"jump_height_m":JUMP_HEIGHT}
    if not support["origin_in_ground_support_hull"]:
        return result
    # Retain low roots; bands cover standing/crouching and ordinary jump at
    # every actual global scale. Step limits are separate exact values, not
    # removal of physical roots; caller uses actual foot/body interval.
    smallest,largest=scales
    end=math.ceil((STAND_BODY+JUMP_HEIGHT)/smallest/BAND_M)
    result["model_y_bounds_m"]=[plane(-1),plane(end)]
    result["step_y_range_m"]=[STEP/largest,STEP/smallest]
    try:
        # Only intersecting triangles enter each band/section. Do not scan
        # every whole HD tree for every horizontal plane.
        buckets=defaultdict(list)
        cut_buckets=defaultdict(lambda:defaultdict(list))
        for component,group in enumerate(groups):
            for tri in group:
                lo,hi=min(v[1] for v in tri),max(v[1] for v in tri)
                first=max(-1,math.floor((lo-PLANE_OFFSET)/BAND_M))
                last=min(end-1,math.floor((hi-PLANE_OFFSET)/BAND_M))
                for k in range(first,last+1):
                    buckets[k].append(tri)
                first_cut=max(-1,math.ceil((lo-PLANE_OFFSET)/BAND_M))
                last_cut=min(end,math.floor((hi-PLANE_OFFSET)/BAND_M))
                for k in range(first_cut,last_cut+1):
                    cut_buckets[k][component].append(tri)
        sections={}
        for k in range(-1,end+1):
            loops,unknown=[],0
            for group in cut_buckets[k].values():
                cross=section_loops(group,plane(k))
                if cross is None:
                    unknown+=1
                else:
                    loops.extend(cross)
            cells=set()
            for loop in loops:
                fill_loop(cells,loop)
            sections[k]=(cells,unknown)
        bands=[]
        for k in range(-1,end):
            cells=sections[k][0] | sections[k+1][0]
            if len(cells)>MAX_CELLS_PER_BAND:
                raise ValueError("measured combined section exceeds cell budget")
            for tri in buckets[k]:
                project_convex(cells,projected_slab(tri,plane(k),plane(k+1)))
            unknown=sections[k][1]+sections[k+1][1]
            bands.append({"band":k,"unclosed_boundary_components":unknown,
                          "cell_count":len(cells),"spans":row_spans(cells)})
        result["bands"]=bands
        result["status"]=("unsupported_open_sections" if any(b["unclosed_boundary_components"] for b in bands)
                          else "candidate_banded_collision_measured")
    except ValueError as exc:
        result.update(status="unsupported_measurement_budget_or_section",reason=str(exc))
    return result


def union_collision(lods):
    """Stable all-LOD union candidate, not an accepted invisible collider."""
    if len(lods)!=3 or any(r["status"]!="candidate_banded_collision_measured" for r in lods):
        return {"status":"unsupported_one_or_more_lods"}
    first=lods[0]
    keys=["global_scale_min_max","cell_m","band_m","model_y_bounds_m","step_y_range_m"]
    if any(any(r[k]!=first[k] for k in keys) or len(r["bands"])!=len(first["bands"])
           for r in lods):
        return {"status":"unsupported_incompatible_lod_bounds"}
    result={k:first[k] for k in keys}
    result["bands"]=[]
    try:
        for corresponding in zip(*(r["bands"] for r in lods)):
            k=corresponding[0]["band"]
            if any(r["band"]!=k for r in corresponding):
                raise ValueError("incompatible LOD band identity")
            sets=[cells_from(r["spans"]) for r in corresponding]
            joined=set.union(*sets)
            if len(joined)>MAX_CELLS_PER_BAND:
                raise ValueError("stable LOD union exceeds cell budget")
            result["bands"].append({"band":k,"cell_count":len(joined),"spans":row_spans(joined),
                "union_extra_cells_vs_lod":[len(joined-c) for c in sets]})
    except ValueError as exc:
        return {"status":"unsupported_lod_union_budget", "reason":str(exc)}
    result["status"]="candidate_stable_lod_union_measured"
    return result
