"""Compare the attachment contract of two audited models without treating LOD triangle reduction as damage."""
import math


def compare_anchors(reference,variant,tolerance_m=5e-5):
    """Match named contractual nodes by full hierarchy path and compare local/world matrices.
    Returns explicit issues, not a visibility/clipping proof.
    """
    issues=[]
    ra,va=reference["anchors"],variant["anchors"]
    for key in sorted(ra.keys()|va.keys()):
        first={a["path"]:a for a in ra.get(key,[])}
        second={a["path"]:a for a in va.get(key,[])}
        if first.keys()!=second.keys():
            issues.append((key,f"Missing/reparented or added attachment paths: expected {sorted(first)}, actual {sorted(second)}"))
            continue
        for path,x in first.items():
            y=second[path]
            delta=max(abs(a-b) for field in ("local_matrix","world_matrix") for a,b in zip(x[field],y[field]))
            if not math.isfinite(delta) or delta>tolerance_m:
                issues.append((path,f"Local/world matrix deviation {delta:.8g} exceeds {tolerance_m:.8g}"))
    return issues


def attach_result(reference,variant):
    problems=compare_anchors(reference,variant)
    variant["anchor_comparison"]={"reference":reference["file"],"pass":not problems,
                                  "matched_name_count":len(reference["anchors"].keys() & variant["anchors"].keys())}
    if not problems:return
    for obj,detail in problems:
        variant["diagnostics"].append(dict(severity="error",code="LOD_ANCHOR_CONTRACT",file=variant["file"],object=obj,
                                          material="-",primitive=None,detail=detail))
    variant["counts"]["error"]=variant["counts"].get("error",0)+len(problems)
    variant["static_pass"]=False