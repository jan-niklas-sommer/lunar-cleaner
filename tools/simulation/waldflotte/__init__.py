"""Deterministic route estimates for ForestSurfaceV1, via tools/balancing.py."""
import math
from dataclasses import dataclass

from ..progression import number, parse_profile, table

IDS = ("g_klasse", "cessna", "unimog", "hovercraft", "ufo")


def can_heat(tier):
    return tier["id"] in ("unimog", "hovercraft", "ufo")


def heat_kw(tier):
    return tier["heat_kw"] if can_heat(tier) else 0.0


def player_energy_free(fleet):
    """Strict explicit E288 policy. Missing marker selects historical estimates."""
    value = fleet.get("energy_free_players", False)
    if type(value) is not bool:
        raise ValueError("waldflotte.energy_free_players muss boolesch sein")
    return value


def validate(data):
    fleet = table(data, "waldflotte")
    player_energy_free(fleet)
    if type(fleet.get("version")) is not int or fleet["version"] != 1:
        raise ValueError("waldflotte.version muss 1 sein")
    n = fleet.get("face_resolution")
    if type(n) is not int or not 16384 <= n <= 262144 or n & (n - 1):
        raise ValueError("waldflotte.face_resolution muss eine Zweierpotenz von 16384 bis 262144 sein")
    pulse = number(fleet, "pulse_s", "waldflotte")
    for field in ("manual_slew_rad_s", "auto_slew_rad_s", "auto_scan_s", "manual_mouse_rad_px",
                  "auto_smooth_s", "auto_dwell_s", "auto_spray_deg",
                  "min_flight_speed_m_s", "clearance_m"):
        number(fleet, field, "waldflotte")
    if fleet["auto_spray_deg"] >= 90:
        raise ValueError("waldflotte.auto_spray_deg muss kleiner als 90° sein")
    tiers = fleet.get("tiers")
    if not isinstance(tiers, list) or len(tiers) != len(IDS):
        raise ValueError("waldflotte.tiers braucht fünf Fahrzeuge")
    price, power = 0.0, -1.0
    for tier, key in zip(tiers, IDS, strict=True):
        path = f"waldflotte.tiers.{key}"
        if not isinstance(tier, dict) or tier.get("id") != key:
            raise ValueError(f"{path}.id fehlt oder steht an falscher Stelle")
        for field in ("price", "travel_speed_m_s", "acceleration_m_s2",
                      "capacity_kwh", "drive_kw", "charge_kw", "price_per_kwh"):
            number(tier, field, path)

        def required_if(field, enabled):
            value = number(tier, field, path, zero=not enabled)
            if value and not enabled:
                raise ValueError(f"{path}.{field} muss bei diesem Modell 0 sein")
            return value

        for field in ("work_speed_m_s", "width_m", "heat_kw"):
            required_if(field, can_heat(tier))
        flying = key in ("cessna", "ufo")
        for field in ("climb_m_s", "work_altitude_m", "max_altitude_m"):
            required_if(field, flying)
        if flying and not fleet["clearance_m"] <= tier["work_altitude_m"] <= tier["max_altitude_m"]:
            raise ValueError(f"{path}.work_altitude_m außerhalb des gültigen Flugbereichs")
        if key == "cessna" and fleet["min_flight_speed_m_s"] > tier["travel_speed_m_s"]:
            raise ValueError(f"waldflotte.min_flight_speed_m_s größer als {path}.travel_speed_m_s")

        fixed_bow = key in ("unimog", "hovercraft")
        front = required_if("front_width_m", key != "ufo")
        aim = required_if("aim_m", fixed_bow)
        share = required_if("front_share", fixed_bow)
        fan = required_if("front_fan_m", fixed_bow)
        lead = required_if("front_lead_m", fixed_bow)
        if share >= 1:
            raise ValueError(f"{path}.front_share lässt dem Zusatzgerät kein Budget")
        if fixed_bow and not front < fan <= tier["width_m"]:
            raise ValueError(f"{path}.front_fan_m muss über front_width_m und höchstens bei width_m liegen")
        front_z = tier.get("front_z_m")
        if type(front_z) not in (int, float) or not math.isfinite(front_z) or (
                front_z != 0 if key == "ufo" else front_z >= 0):
            raise ValueError(f"{path}.front_z_m ungültig")
        if fixed_bow and lead - front_z >= aim:
            raise ValueError(f"{path}.front_lead_m unpassend für das Fahrzeug")
        pivot = required_if("aux_y_m", fixed_bow)
        z = tier.get("aux_z_m")
        if type(z) not in (int, float) or not math.isfinite(z) or (z >= 0 if fixed_bow else z != 0):
            raise ValueError(f"{path}.aux_z_m ungültig")
        limits = tier.get("aux_clearance_deg")
        if (not isinstance(limits, list)
                or any(not isinstance(row, list) or len(row) != 2 or
                       any(type(v) not in (int, float) or not math.isfinite(v) for v in row)
                       or not 0 <= row[1] < 90 for row in limits)
                or fixed_bow and (not limits or limits[0][0] != 0 or limits[-1][0] != 180
                                  or any(a[0] >= b[0] for a, b in zip(limits, limits[1:])))
                or not fixed_bow and limits):
            raise ValueError(f"{path}.aux_clearance_deg außerhalb des mechanischen Bereichs")
        if aim > 60:
            raise ValueError(f"{path}.aim_m überschreitet die Reichweite der Kontaktabfrage")
        if required_if("aux_yaw_limit_deg", fixed_bow) > 180:
            raise ValueError(f"{path}.aux_yaw_limit_deg außerhalb des Schwenkbereichs")
        for field in ("aux_pitch_limit_deg", "aux_rise_limit_deg"):
            if required_if(field, fixed_bow) >= 90:
                raise ValueError(f"{path}.{field} außerhalb des Neigebereichs")
        if fixed_bow and (aim + z) * math.tan(math.radians(tier["aux_pitch_limit_deg"])) <= pivot:
            raise ValueError(f"{path}.aim_m und aux_pitch_limit_deg erreichen die Spur nicht")
        if tier["travel_speed_m_s"] < tier["work_speed_m_s"]:
            raise ValueError(f"{path}.travel_speed_m_s kleiner als Arbeitstempo")
        if pulse * tier["work_speed_m_s"] > tier["width_m"]:
            raise ValueError(f"{path}.width_m zu klein für waldflotte.pulse_s")
        if tier["price"] <= price:
            raise ValueError(f"{path}.price muss steigen")
        if can_heat(tier) and rate(tier) <= power:
            raise ValueError(f"{path}.width_m × work_speed_m_s muss für Arbeitsfahrzeuge steigen")
        price, power = tier["price"], rate(tier)
    return fleet


def rate(tier):
    # Front and auxiliary head draw from a single pulse budget.
    return tier["width_m"] * tier["work_speed_m_s"] if can_heat(tier) else 0.0


def split_rate(tier):
    total = rate(tier)
    front = total * tier["front_share"]
    return front, total - front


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


def route(vehicles, pulse, duty, args, *, on_foot=None, energy_free_players=False):
    """Synchronized modeled passes; shared area counted only once.
    Legacy callers keep their historical battery/return reserve contract. A new
    E288 fleet uses the same bounded work window and source pulses, but neither
    journey, work nor return is gated by storage, a tank, tariff or battery.
    The return leg remains a conservative route/reposition assumption only.
    """
    if type(energy_free_players) is not bool:
        raise ValueError("energy_free_players must be bool")
    trips = [2 * travel_s(v, args.anfahrt_m) for v in vehicles]
    travel = max(trips)
    duration = args.einsatz_s
    for v, trip in zip(vehicles, trips, strict=True):
        if energy_free_players:
            continue
        remaining = v["capacity_kwh"] * 3600 - trip * v["drive_kw"]
        if remaining < 0:
            raise ValueError(f"{v['id']}.capacity_kwh reicht nicht für Hin- und Rückfahrt")
        duration = min(duration, remaining / (v["drive_kw"] + duty * heat_kw(v)))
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
        if energy_free_players:
            continue
        kwh = ((trip + duration) * v["drive_kw"] + pulses * pulse * heat_kw(v)) / 3600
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
    free = player_energy_free(fleet)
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
    print("G-Klasse und Cessna nur Transport. Im Duo unterstützt die vorige Arbeitsstufe, "
          "beim Unimog das Handgerät.")
    print(f"Automatik alle {fleet['auto_scan_s']:g} s bei {fleet['auto_slew_rad_s']:g} rad/s · "
          f"Dämpfung {fleet['auto_smooth_s']:g} s · Halten {fleet['auto_dwell_s']:g} s · "
          f"Dachfreigabe bis {fleet['auto_spray_deg']:g}° · Maus {fleet['manual_mouse_rad_px']:g} rad/px")
    for tier in tiers:
        if tier["front_fan_m"]:
            front, head = split_rate(tier)
            print(f"{tier['name']} · Frontfächer {tier['front_fan_m']:g} m · Ziel bis {tier['aim_m']:g} m · "
                  f"Front {front:g} + Dach {head:g} = {rate(tier):g} m²/s")
    if free:
        print("E288: Spielerfahrzeuge ohne Lade- oder Tankstopp. Modellfenster plus beide Wege; keine Energie- oder Tarifkosten.")
    else:
        print("Zyklus enthält beide Wege und serielles Nachladen. Kaufzeit in ganzen Zyklen ab leerem Konto.")
    if args.rest_m2 is not None:
        print(f"Einmaliger Restflächenlauf mit höchstens {args.rest_m2:g} m².")
    print("Fahrzeug    Modus Team Einsatz-s     Neu-m²   m²/min" +
          (" Zyklus-s  Kauf-s" if free else "     kWh    Kosten Laden-s Zyklus-s  Kauf-s"))
    for idx, tier in enumerate(tiers):
        working = can_heat(tier)
        modes = (("Auto", 1.0), ("Hand", args.manuell_anteil), ("Aus", 0.0)) if working else (
            ("Flug" if tier["id"] == "cessna" else "Fahrt", 0.0),)
        for mode, duty in modes:
            for duo in ((False, True) if working else (False,)):
                vehicles = [tier]
                foot = None
                if duo and can_heat(tiers[idx - 1]):
                    vehicles.append(tiers[idx - 1])
                elif duo:
                    foot = (hand.rate, economy.walk_speed)
                run = route(vehicles, fleet["pulse_s"], duty, args, on_foot=foot, energy_free_players=free)
                gain = run.area * economy.money_per_m2 - run.cost
                buy = "–"
                if idx + 1 < len(tiers) and gain > 0 and args.rest_m2 is None:
                    buy = f"{math.ceil(tiers[idx + 1]['price'] / gain) * run.cycle_s:.1f}"
                per_min = 60 * run.area / run.cycle_s if run.cycle_s else 0
                prefix = (f"{tier['id']:<11} {mode:5} {'Duo' if duo else 'Solo':4} "
                          f"{run.active_s:9.1f} {run.area:10.2f} {per_min:8.1f}")
                energy = "" if free else f" {run.energy:7.2f} {run.cost:9.2f} {run.charge_s:7.1f}"
                print(f"{prefix}{energy} {run.cycle_s:8.1f} {buy:>7}")
