"""Read the actual E77 native first-minute log and compare with the ideal rate.
No game runs, patches, or benchmark claims; compare logged fixture input to the
analytical continuous-rate model and bound the instantaneous first-pulse error.
"""
from datetime import datetime
import json
from pathlib import Path
import re
from progression import DATEI, Assumptions, load_profile, simulate

ROOT = Path(__file__).resolve().parents[2]
LOG = ROOT / "docs" / "abnahme" / "e77-polish" / "first-minute.txt"


def verify():
    p = load_profile()
    log = LOG.read_text(encoding="utf-8")
    def match(pattern):
        found = re.search(pattern, log, flags=re.MULTILINE)
        if not found:
            raise ValueError(f"{LOG}: missing evidence {pattern}")
        return found
    first = match(r"^(\S+).*native first breath on open ice")
    afford = match(r"^(\S+).*normal first upgrade affordable at ([\d.]+)s ledger=([\d.]+)")
    purchase = match(r"^(\S+).*first tool purchase confirmed from normal income ([\d.]+)s ledger=([\d.]+)")
    wall_to_afford = (datetime.fromisoformat(afford[1]) - datetime.fromisoformat(first[1])).total_seconds()
    measured_route = float(afford[2]) - wall_to_afford
    observed_buy_delay = float(purchase[2]) - float(afford[2])
    if not (measured_route >= 0 and observed_buy_delay >= 0 and float(afford[3]) == .3
            and float(purchase[3]) == 0 and "affordable=true bought=true" in log):
        raise ValueError("fixture evidence inconsistent with the known E77 purchase")
    ideal = dict(activity=1., hand_overlap=0., variation=0., target="feuerstock")
    analytical = simulate(p, Assumptions(**ideal, start_walk_m=0., setup_s=0., purchase_delay_s=0.))
    geom_prediction = simulate(p, Assumptions(**ideal))
    fixture_prediction = simulate(p, Assumptions(**ideal, start_walk_m=0., setup_s=measured_route,
                                                 purchase_delay_s=observed_buy_delay))
    import tomllib
    pulse = tomllib.loads(DATEI.read_text(encoding="utf-8"))["werkzeuge"]["atem"]["intervall_s"]
    diff = fixture_prediction["elapsed_s"] - float(purchase[2])
    if not abs(diff) <= pulse + .1:
        raise ValueError(f"fixture mismatch {diff:.3f}s exceeds first pulse +0.1s sampling allowance")
    return dict(reference=str(LOG.relative_to(ROOT)), profile_sha256=p.sha256,
                measured=dict(affordable_s=float(afford[2]), purchase_s=float(purchase[2]),
                              first_breath_relative_s=measured_route, menu_delay_s=observed_buy_delay,
                              observed_income=float(afford[3])),
                ideal_no_travel_s=analytical["elapsed_s"],
                geometry_only_prediction_s=geom_prediction["elapsed_s"],
                fixture_inputs_continuous_prediction_s=fixture_prediction["elapsed_s"],
                error_s=diff, pulse_interval_s=pulse,
                limitation="Measured route/menu inputs are calibration for this fixture only. "
                "Continuous rate loses the immediate first pulse. No validation of later-game/duo/robot pacing. "
                "E91's 0201-first-attempt failed; deterministic assumptions cannot predict aiming failures.")


if __name__ == "__main__":
    print(json.dumps(verify(), indent=2, allow_nan=False))
