"""Deterministic route estimates for ForestSurfaceV1, via tools/balancing.py."""
import math
from dataclasses import dataclass

from ..progression import number, parse_profile, table

IDS = ("g_klasse", "cessna", "unimog", "hovercraft", "ufo")


def validate(data):
    fleet = table(data, "waldflotte")
    if type(fleet.get("version")) is not int or fleet["version"] != 1:
        raise ValueError("waldflotte.version muss 1 sein")
    n = fleet.get("face_resolution")
    if type(n) is not int or not 16384 <= n <= 262144 or n & (n - 1):
        raise ValueError("waldflotte.face_resolution muss eine Zweierpotenz von 16384 bis 262144 sein")
    pulse = number(fleet, "pulse_s", "waldflotte")
    tiers = fleet.get("tiers")
    if not isinstance(tiers, list) or len(tiers) != len(IDS):
        raise ValueError("waldflotte.tiers braucht fünf Fahrzeuge")
    price, power = 0.0, -1.0
    for tier, key in zip(tiers, IDS, strict=True):
        path = f"waldflotte.tiers.{key}"
        if not isinstance(tier, dict) or tier.get("id") != key:
            raise ValueError(f"{path}.id fehlt oder steht an falscher Stelle")
        for field in ("price", "work_speed_m_s", "travel_speed_m_s", "acceleration_m_s2",
                      "width_m", "capacity_kwh", "drive_kw", "heat_kw", "charge_kw", "price_per_kwh"):
            unused = key == "g_klasse" and field in ("work_speed_m_s", "width_m", "heat_kw")
            if number(tier, field, path, zero=unused) and unused:
                raise ValueError(f"{path}.{field} muss beim Transportfahrzeug 0 sein")
        if key == "g_klasse":
            for field in ("aim_m", "aux_y_m", "aux_z_m"):
                if number(tier, field, path, zero=True):
                    raise ValueError(f"{path}.{field} muss beim Transportfahrzeug 0 sein")
        fixed_bow = key in ("unimog", "hovercraft")
        lead = number(tier, "front_lead_m", path, zero=not fixed_bow)
        if (not fixed_bow and lead != 0) or (fixed_bow and lead - tier["front_z_m"] >= tier["aim_m"]):
            raise ValueError(f"{path}.front_lead_m unpassend für das Fahrzeug")
        movable = key not in ("g_klasse", "ufo")
        for field, end in (("aux_yaw_limit_deg", 180), ("aux_pitch_limit_deg", 90)):
            angle = number(tier, field, path, zero=not movable)
            if angle >= end or (not movable and angle != 0):
                raise ValueError(f"{path}.{field} außerhalb des Schwenkbereichs")
        if movable:
            pivot = number(tier, "aux_y_m", path)
            z = tier.get("aux_z_m")
            if type(z) not in (int, float) or not math.isfinite(z) or z >= 0:
                raise ValueError(f"{path}.aux_z_m muss vor der Fahrzeugmitte liegen")
            throw = number(tier, "aim_m", path) + z
            if throw <= 0 or (key != "cessna" and throw * math.tan(math.radians(tier["aux_pitch_limit_deg"])) <= pivot):
                raise ValueError(f"{path}.aim_m und aux_pitch_limit_deg erreichen die Spur nicht")
        share = number(tier, "front_share", path, zero=True)
        if share >= 1 or (share == 0) != (key in ("g_klasse", "ufo")):
            raise ValueError(f"{path}.front_share ungültig")
        if tier["travel_speed_m_s"] < tier["work_speed_m_s"]:
            raise ValueError(f"{path}.travel_speed_m_s kleiner als Arbeitstempo")
        if pulse * tier["work_speed_m_s"] > tier["width_m"]:
            raise ValueError(f"{path}.width_m zu klein für waldflotte.pulse_s")
        if tier["price"] <= price or rate(tier) <= power:
            raise ValueError(f"{path}.price und width_m × work_speed_m_s müssen steigen")
        price, power = tier["price"], rate(tier)
    return fleet


def rate(tier):
    # Front and auxiliary head draw from a single pulse budget.
    return 0.0 if tier["id"] == "g_klasse" else tier["width_m"] * tier["work_speed_m_s"]


def travel_s(tier, distance):
    """One leg, accelerating and braking symmetrically to/from rest."""
    speed, accel = tier["travel_speed_m_s"], tier["acceleration_m_s2"]
    if distance <= speed * speed / accel:
        return 2 * math.sqrt(distance / accel)
    return distance / speed + speed / accel


@dataclass(frozen=True)
class Result:
    active_s: float
    area: float
    energy: float
    cost: float
    charge_s: float
    cycle_s: float


def route(vehicles, pulse, duty, args, *, on_foot=None):
    """Synchronized passes with a return reserve. No new credit for shared area."""
    trips = [2 * travel_s(v, args.anfahrt_m) for v in vehicles]
    travel = max(trips)
    duration = args.einsatz_s
    for v, trip in zip(vehicles, trips, strict=True):
        remaining = v["capacity_kwh"] * 3600 - trip * v["drive_kw"]
        if remaining < 0:
            raise ValueError(f"{v['id']}.capacity_kwh reicht nicht für Hin- und Rückfahrt")
        duration = min(duration, remaining / (v["drive_kw"] + duty * v["heat_kw"]))
    rates = [rate(v) for v in vehicles]
    if on_foot:
        hand_rate, walk_speed = on_foot
        travel = max(travel, 2 * args.anfahrt_m / walk_speed)
        rates.append(hand_rate)
    shared = min(rates) * args.ueberlappung if len(rates) > 1 else 0
    unique_per_pulse = (sum(rates) - shared) * (1 - args.altanteil) * pulse
    # A timer of 0.3 s comprises three 0.1 s pulses despite binary rounding.
    pulses = math.floor(math.nextafter(duration * duty / pulse, math.inf))
    if args.rest_m2 is not None and unique_per_pulse and duty:
        needed = math.ceil(args.rest_m2 / unique_per_pulse)
        if needed <= pulses:
            pulses = needed
            duration = needed * pulse / duty
    area = pulses * unique_per_pulse
    if args.rest_m2 is not None:
        area = min(area, args.rest_m2)
    energy = cost = charge = 0.0
    for v, trip in zip(vehicles, trips, strict=True):
        kwh = ((trip + duration) * v["drive_kw"] + pulses * pulse * v["heat_kw"]) / 3600
        energy += kwh
        cost += kwh * v["price_per_kwh"]
        charge += 3600 * kwh / v["charge_kw"]
    return Result(duration, area, energy, cost, charge, travel + duration + charge)


def bericht_waldflotte(data, args):
    for key in ("altanteil", "ueberlappung", "manuell_anteil"):
        number(vars(args), key, "Route", zero=True, maximum=1)
    number(vars(args), "anfahrt_m", "Route", zero=True)
    number(vars(args), "einsatz_s", "Route")
    if args.rest_m2 is not None:
        number(vars(args), "rest_m2", "Route", zero=True)
    economy = parse_profile(data)
    fleet = validate(data)
    tiers = fleet["tiers"]
    hand = max((t for t in economy.tools if "m2_pro_s" in data["werkzeuge"][t.key]), key=lambda t: t.rate)
    breath = next(t for t in economy.tools if t.key == "atem")
    print(f"Waldflotte v{fleet['version']}, Weltprofil {fleet['face_resolution']} je Würfelseite. "
          "Rechenmodell ohne Rastermessung oder Bonus.")
    print(f"Hauch {breath.rate:g} m²/s · {hand.key} {hand.rate:g} m²/s · "
          f"erster Fahrzeugpreis in {tiers[0]['price'] / economy.money_per_m2 / hand.rate:.1f} s "
          "ab leerem Konto bei idealer Handarbeit.")
    print(f"Je Richtung {args.anfahrt_m:g} m · Arbeitsfenster {args.einsatz_s:g} s · "
          f"Altfläche {args.altanteil:.0%} · gemeinsame Spur {args.ueberlappung:.0%} · "
          f"manuell aktiv {args.manuell_anteil:.0%}")
    print("G-Klasse nur Transport. Im Duo unterstützt die vorige Arbeitsstufe, bei der Cessna das Handgerät.")
    print("Zyklus enthält beide Wege und serielles Nachladen. Kaufzeit in ganzen Zyklen ab leerem Konto.")
    if args.rest_m2 is not None:
        print(f"Einmaliger Restflächenlauf mit höchstens {args.rest_m2:g} m².")
    print("Fahrzeug    Modus Team Einsatz-s     Neu-m²   m²/min     kWh    Kosten Laden-s Zyklus-s  Kauf-s")
    for idx, tier in enumerate(tiers):
        modes = (("Auto", 1.0), ("Hand", args.manuell_anteil), ("Aus", 0.0)) if idx else (("Fahrt", 0.0),)
        for mode, duty in modes:
            for duo in ((False, True) if idx else (False,)):
                vehicles = [tier]
                foot = None
                if duo and idx > 1:
                    vehicles.append(tiers[idx - 1])
                elif duo:
                    foot = (hand.rate, economy.walk_speed)
                run = route(vehicles, fleet["pulse_s"], duty, args, on_foot=foot)
                gain = run.area * economy.money_per_m2 - run.cost
                buy = "–"
                if idx + 1 < len(tiers) and gain > 0 and args.rest_m2 is None:
                    buy = f"{math.ceil(tiers[idx + 1]['price'] / gain) * run.cycle_s:.1f}"
                per_min = 60 * run.area / run.cycle_s if run.cycle_s else 0
                print(f"{tier['id']:<11} {mode:5} {'Duo' if duo else 'Solo':4} "
                      f"{run.active_s:9.1f} {run.area:10.2f} {per_min:8.1f} {run.energy:7.2f} "
                      f"{run.cost:9.2f} {run.charge_s:7.1f} {run.cycle_s:8.1f} {buy:>7}")
