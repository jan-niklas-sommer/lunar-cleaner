"""Deterministic event-based early-game economy sandbox, Python >=3.11.
Model assumptions are explicit; this is not a headless version of the game.
Run with --help. Import load_profile, Assumptions, simulate for E193.
"""
from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass
import hashlib
import json
import math
from pathlib import Path
import random
import sys
import tomllib

# Read the existing formulas, without editing the shared calculator or balancing.
TOOLS = Path(__file__).resolve().parents[1]
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))
sys.dont_write_bytecode = True  # Never write an import cache beside the read-only calculator.
from balancing import DATEI, feldzahl, leistung

SCHEMA = "eisplanet-progression/1"
STRATEGIES = ("instant", "save", "automation")
EPS = 1e-9
REQUIRED_TOOLS = {
    "atem", "feuerstock", "feuerzeug", "sturmfeuerzeug", "bunsenbrenner",
    "unkrautbrenner", "doppel_unkrautbrenner", "flammenwerfer",
    "grosser_flammenwerfer", "lava_gun", "lavawerfer", "plasmapistole",
    "plasmagewehr", "plasmawerfer",
}
REQUIRED_PROJECTILES = {"lava", "plasma", "plasmaball"}
ROBOTS = ("kleiner_roboter", "grosser_roboter")
ESTIMATE_LIMITS = [
    "Gleich grosse Durchschnitts-Hexe statt Kugelgeometrie/Teilpixel; ein gemeinsames Arbeitsfeld, danach naechstes.",
    "Aktivitaet und Ueberlappung sind explizite Annahmen, keine gemessenen menschlichen Spielgewohnheiten.",
    "Puls-/Schusswerkzeuge als mittlere Flaechenrate, keine Tick-, Kadenz- oder Flugzeit-Simulation; erster Impuls kann bis zu einem Intervall abweichen.",
    "Alle Spieler verwenden nach einmaligem Teamkauf das beste freigeschaltete Handwerkzeug; Kaufpause dient als gemeinsame Bedienzeit.",
    "Roboter: Kauf erst auf erreichtem offenen Eis (in Reichweite); maximal konfigurierte Anzahl je Typ, Zuweisung ans aktuelle Feld. Nach Abschluss inaktiv bis gemeinsamer Reise und ausdruecklicher Zuordnung; keine Arbeit waehrend Zuweisung.",
    "Roboter haben im aktuellen Spiel keinen modellierten Tank/Akku/Betriebslohn; Wege/Ueberschneidung und Bedienpausen begrenzen ihre Leistung. Fahrzeug-Helfer sind separat ausgeschlossen.",
    "Fahrzeuge, Helfer, Transport, Jetpack, Ausbaupfade und Versorgungsnetz/Verbrauch sind bewusst nicht im Kaufraum: keine kostenlose Fahrzeugleistung.",
    "Keine Kosten der Handwerkzeuge nach Kauf; keine Netzlatenz, Route/Kollision, Gueter-/Ladeplatzsimulation oder Missionsbelohnungen.",
    "Kaufheuristiken verwenden die momentane Flaechenrate (keine vorhergesagten Hex-Boni); keine global optimale Strategie behauptet.",
]


class ProfileError(ValueError):
    """Invalid or unsupported input, with path to the offending field."""


def table(obj, key, path=""):
    where = f"{path}.{key}" if path else key
    if not isinstance(obj, dict) or not isinstance(obj.get(key), dict):
        raise ProfileError(f"{where}: TOML-Tabelle fehlt oder unbekanntes Format")
    return obj[key]


def number(obj, key, path, *, zero=False, maximum=None):
    value = obj.get(key)
    where = f"{path}.{key}"
    if type(value) not in (int, float):
        raise ProfileError(f"{where}: Zahl erwartet")
    try:
        valid = math.isfinite(value) and (value >= 0 if zero else value > 0)
    except OverflowError:
        valid = False
    if not valid or (maximum is not None and value > maximum):
        interval = "[0" if zero else "(0"
        upper = maximum if maximum is not None else "unendlich"
        raise ProfileError(f"{where}: endlicher Wert in {interval}, {upper}] erwartet")
    return float(value)


@dataclass(frozen=True)
class Product:
    key: str
    price: float
    rate: float
    category: str


@dataclass(frozen=True)
class Profile:
    name: str
    sha256: str
    field_count: int
    field_area: float
    direct_per_field: float
    start_money: float
    money_per_m2: float
    pay_rest: bool
    base_bonus: float
    bonus_step: float
    walk_speed: float
    spawn_walk_m: float
    tools: tuple[Product, ...]
    robots: tuple[Product, ...]
    unsupported: tuple[tuple[str, str], ...]
    ignored_sections: tuple[str, ...]


def parse_profile(d: dict, *, name="in-memory", digest="") -> Profile:
    """Parse the subset used by this model; never rewrite or patch the input."""
    w, e = table(d, "welt"), table(d, "wirtschaft")
    m, base = table(d, "bewegung"), table(d, "homebase")
    t, pr, a = (table(d, k) for k in ("werkzeuge", "projektile", "automatisierung"))
    for required, records, path in ((REQUIRED_TOOLS, t, "werkzeuge"), (REQUIRED_PROJECTILES, pr, "projektile")):
        if missing := required - records.keys():
            raise ProfileError(f"{path}: fehlende Spiel-IDs: {', '.join(sorted(missing))}")
    radius = number(w, "radius_m", "welt")
    ziel = number(w, "hex_ziel_m2", "welt")
    try:
        area = 4 * math.pi * radius ** 2
        if not math.isfinite(area) or not math.isfinite(area / ziel) or area / ziel > 100_000:
            raise ValueError
        fields = feldzahl(area, ziel)
        if fields > 100_000:
            raise ValueError
    except (ValueError, OverflowError):
        raise ProfileError("welt.hex_ziel_m2: Geometrie ungueltig, maximal 100.000 Felder") from None
    if area <= 0:
        raise ProfileError("welt.radius_m: Oberflaeche numerisch unterlaufen")
    completion = number(w, "abschluss_prozent", "welt", maximum=100) / 100
    number(w, "gasfeld_chance_pro_hex", "welt", zero=True, maximum=1)
    start = number(e, "startgeld", "wirtschaft")
    currency = number(e, "geld_pro_m2", "wirtschaft")
    rest = e.get("restflaeche_bezahlen")
    if type(rest) is not bool:
        raise ProfileError("wirtschaft.restflaeche_bezahlen: Boolean erwartet")
    bonus = number(e, "bonus_grundwert", "wirtschaft", zero=True)
    step = number(e, "bonus_anstieg", "wirtschaft", zero=True)
    if not math.isfinite(area * currency + fields * (bonus + fields * step) + start):
        raise ProfileError("wirtschaft: Gesamteinnahmen nicht endlich")
    for key in sorted(pr):
        path = f"projektile.{key}"
        row = table(pr, key, "projektile")
        number(row, "flaeche_m2", path)
        number(row, "tempo_m_pro_s", path)

    tools = []
    for key in sorted(t):
        tool, path = table(t, key, "werkzeuge"), f"werkzeuge.{key}"
        price = number(tool, "preis", path)
        number(tool, "reichweite_m", path)
        for k in ("m2_pro_s", "intervall_s", "breite_m"):
            if k in tool:
                number(tool, k, path)
        if "projektil" in tool:
            if "m2_pro_s" in tool or "breite_m" in tool:
                raise ProfileError(f"{path}: Projektilformat unvereinbar mit Dauerwerkzeug")
            projectile = tool["projektil"]
            if not isinstance(projectile, str) or projectile not in pr:
                raise ProfileError(f"{path}.projektil: unbekannte ID")
            number(tool, "intervall_s", path)
        else:
            number(tool, "m2_pro_s", path)
            if key in ("atem", "feuerstock"):
                number(tool, "intervall_s", path)
            elif "intervall_s" in tool:
                raise ProfileError(f"{path}.intervall_s: bei Dauerwerkzeugen ohne Wirkung")
            if key != "atem":
                number(tool, "breite_m", path)
        # Existing calculator is the canonical shared rate formula.
        rate = leistung(tool, pr)
        if not math.isfinite(rate) or rate <= 0 or not math.isfinite(rate * currency):
            raise ProfileError(f"{path}: Leistung oder Flaechenlohn ungeeignet")
        tools.append(Product(key, price, float(rate), "tool"))
    breath = next(p for p in tools if p.key == "atem")
    if start < breath.price:
        raise ProfileError("wirtschaft.startgeld: reicht nicht fuer werkzeuge.atem.preis")

    bots = []
    for key in ROBOTS:
        row, path = table(a, key, "automatisierung"), f"automatisierung.{key}"
        price = number(row, "preis", path)
        rate = number(row, "breite_m", path) * number(row, "tempo_m_pro_s", path)
        if not math.isfinite(rate * currency) or rate <= 0:
            raise ProfileError(f"{path}: Leistung ungeeignet")
        bots.append(Product(key, price, rate, "robot"))
    # Unmodelled economic candidates are listed, not falsely reported as
    # never affordable. Their gameplay requires supply/transport/path state.
    vehicles = table(d, "fahrzeuge")
    unsupported = [(f"vehicle:{key}", "transport/supply/driver model absent") for key in sorted(vehicles)]
    for key in sorted(vehicles):
        v = table(vehicles, key, "fahrzeuge")
        number(v, "preis", f"fahrzeuge.{key}")
        for path, values in (("width", "breite_m"), ("speed", "tempo_m_pro_s")):
            stages = v.get(values)
            if not isinstance(stages, list) or len(stages) != 4:
                raise ProfileError(f"fahrzeuge.{key}.{values}: vier Stufen erwartet")
            for i, stage in enumerate(stages):
                number({"value": stage}, "value", f"fahrzeuge.{key}.{values}[{i}]", zero=path == "width")
            for stage in range(1, 4):
                if stages[stage] != stages[stage - 1]:
                    unsupported.append((f"upgrade:{key}:{path}:{stage}", "vehicle not modelled"))
    unsupported += [(f"automation:{key}", "supply/vehicle helper not modelled") for key in sorted(a.keys() - set(ROBOTS))]
    unsupported += [("equipment:jetpack", "route/flight model absent")]
    unsupported += [(f"supply:{key}", "vehicle and supply network not modelled") for key in ("gasanschluss", "pipeline", "solarzelle", "speicher")]
    walk = number(m, "gehtempo_m_pro_s", "bewegung")
    length = number(base, "deck_length_m", "homebase")
    ramp = number(base, "ramp_length_m", "homebase")
    height = number(base, "deck_height_m", "homebase")
    # Actual spawn code: deck_length/7; forward along -z to deck edge + ramp
    # and one metre past its toe (first-minute fixture's open-ice target).
    start_walk = length / 7 + length / 2 + math.hypot(ramp, height) + 1
    used = {"welt", "wirtschaft", "bewegung", "homebase", "werkzeuge", "projektile", "automatisierung", "fahrzeuge"}
    return Profile(name, digest, fields, area / fields, area / fields * completion,
                   start, currency, rest, bonus, step, walk, start_walk,
                   tuple(sorted(tools, key=lambda x: (x.price, x.key))), tuple(bots),
                   tuple(unsupported), tuple(sorted(d.keys() - used)))


def load_profile(path: str | Path = DATEI) -> Profile:
    path = Path(path)
    if path.suffix.lower() != ".toml":
        raise ProfileError(f"{path}: unbekanntes Dateiformat; volle balancing.toml erwartet")
    try:
        raw = path.read_bytes()
        data = tomllib.loads(raw.decode("utf-8-sig"))
    except (OSError, UnicodeError, tomllib.TOMLDecodeError) as exc:
        raise ProfileError(f"{path}: TOML lesen: {exc}") from exc
    return parse_profile(data, name=path.name, digest=hashlib.sha256(raw).hexdigest())


@dataclass(frozen=True)
class Assumptions:
    players: int = 1
    duration_s: float = 7200.
    strategy: str = "instant"
    seed: int = 0
    activity: float = .85
    hand_overlap: float = .08
    duo_overlap: float = .12
    robot_activity: float = .8
    robot_overlap: float = .15
    variation: float = .10
    setup_s: float = 1.5
    start_walk_m: float | None = None  # None = from station dimensions
    field_travel_m: float | None = None  # None = 10% of sqrt(mean area)
    purchase_delay_s: float = .35
    robot_assignment_s: float = 2.
    robot_limit_per_kind: int = 1
    planning_s: float = 300.
    target: str | None = None

    def validate(self, profile):
        if type(self.players) is not int or self.players not in (1, 2):
            raise ValueError("players: 1 (Solo) oder 2 (Duo)")
        if self.strategy not in STRATEGIES:
            raise ValueError(f"strategy: {', '.join(STRATEGIES)} erwartet")
        if type(self.seed) is not int:
            raise ValueError("seed: ganze Zahl erwartet")
        if type(self.robot_limit_per_kind) is not int or not 0 <= self.robot_limit_per_kind <= 100:
            raise ValueError("robot_limit_per_kind: ganze Zahl 0..100")
        for key in ("activity", "hand_overlap", "duo_overlap", "robot_activity", "robot_overlap", "variation"):
            if not isinstance(getattr(self, key), (int, float)) or not 0 <= getattr(self, key) <= 1:
                raise ValueError(f"{key}: 0..1 erwartet")
        for key in ("duration_s", "planning_s", "setup_s", "purchase_delay_s", "robot_assignment_s", "start_walk_m", "field_travel_m"):
            val = getattr(self, key)
            if val is None and key in ("start_walk_m", "field_travel_m"):
                continue
            if type(val) not in (float, int) or not math.isfinite(val) or val < 0:
                raise ValueError(f"{key}: endlicher nichtnegativer Wert erwartet")
            if key in ("duration_s", "planning_s") and val == 0:
                raise ValueError(f"{key}: >0 erwartet")
        if self.target is not None and self.target not in {p.key for p in (*profile.tools, *profile.robots)}:
            raise ValueError(f"target: unbekannte oder nicht modellierte ID {self.target!r}")


def _purchase_net(*, baseline, gain, price, window, wait, shopping, assignment):
    """Cash delta vs continuing to work, at current team earnings per second.

    Both paths earn baseline while saving up. Once shopping begins, the
    purchasing team stops earning anything until shopping and assignment end.
    As in the event loop, the price is paid at the *end* of shopping. Ignore
    future shop choices, field changes and bonuses in this local comparison.
    """
    if wait > window:
        return 0.  # No interaction or transaction before the horizon.
    remaining = window - wait
    if shopping > remaining:
        return -baseline * remaining  # The purchase has not completed.
    idle = min(remaining, shopping + assignment)
    return gain * (remaining - idle) - baseline * idle - price


def simulate(profile: Profile, cfg: Assumptions = Assumptions(), *, include_events=True, sample_times=()) -> dict:
    """Deterministic event engine; O(purchases + completed fields), no per-frame loop.

    Each uninterrupted interval ends at a purchase threshold, a field
    completion, or the requested horizon. Bonus payments may trigger several
    affordable purchases at the same instant (with explicit purchase pauses).
    """
    cfg.validate(profile)
    samples = list(sample_times)
    if any(type(x) not in (int,float) or not math.isfinite(x) or not 0 <= x <= cfg.duration_s for x in samples):
        raise ValueError("sample_times: finite numeric times within the horizon expected")
    samples = sorted(set(samples))
    sample_i = 0
    ledger_samples = []
    rng = random.Random(cfg.seed)
    def jitter(x):
        return min(1., max(0., x * (1 + rng.uniform(-cfg.variation, cfg.variation))))
    activities = [jitter(cfg.activity) for _ in range(2)][:cfg.players]
    robot_activity = jitter(cfg.robot_activity)
    human_factor = (activities[0] + (activities[1] * (1 - cfg.duo_overlap) if cfg.players == 2 else 0)) * (1 - cfg.hand_overlap)
    robot_factor = robot_activity * (1 - cfg.robot_overlap)
    tool = next(p for p in profile.tools if p.key == "atem")
    bots = {p.key: 0 for p in profile.robots}
    bought = {tool.key: 0.}
    counts = {p.key: 0 for p in (*profile.tools, *profile.robots)}
    counts[tool.key] = 1
    t = direct = auto = earned_bonus = human_m2 = robot_m2 = 0.
    spent = tool.price
    cash = peak_cash = profile.start_money - spent
    completed = 0
    field_progress = 0.
    start_walk = profile.spawn_walk_m if cfg.start_walk_m is None else cfg.start_walk_m
    field_walk = .1 * math.sqrt(profile.field_area) if cfg.field_travel_m is None else cfg.field_travel_m
    time_spent = dict(start=0., travel=0., assignment=0., shopping=0., work=0.)
    purchase_events = []
    wait_seconds = {}
    last_plan = None
    final_plan = None
    events = []
    candidates = (*profile.tools, *profile.robots)

    def event(kind, **data):
        if include_events:
            events.append(dict(time_s=t, kind=kind, **data))

    def capture(at, new_direct=0., carried=False):
        # Read-only observation of the exact current economic state. During a
        # continuous work interval only fresh direct earnings accrue. On its
        # endpoint field bonuses and purchases are included before sampling.
        income = (direct + new_direct) * profile.money_per_m2 + (auto * profile.money_per_m2 if profile.pay_rest else 0.) + earned_bonus
        ledger_samples.append(dict(time_s=at, income_total=income, spent=spent,
                                   cash=cash + new_direct * profile.money_per_m2,
                                   direct_m2=direct + new_direct, completed_hexes=completed,
                                   carried_after_end=carried))

    def sample_before(end, rate=0.):
        nonlocal sample_i
        # Strictly before the boundary: an instant transaction at the exact
        # sample time is observed on the next interval (right-continuous).
        while sample_i < len(samples) and samples[sample_i] < end:
            at = samples[sample_i]
            extra = max(0., at - t) * rate
            capture(at, min(extra, max(0., profile.direct_per_field - field_progress)) if rate else 0.)
            sample_i += 1

    def pause(seconds, source):
        nonlocal t
        dt = min(max(0., cfg.duration_s - t), seconds)
        if sample_i < len(samples): sample_before(t + dt)
        t += dt
        time_spent[source] += dt
        return dt >= seconds - EPS

    def rates():
        return (tool.rate * human_factor,
                sum(bots[p.key] * p.rate for p in profile.robots) * robot_factor)

    def available():
        # Tool licences are shared and purchased once. Robots are repeatable
        # only up to the stated finite assumption, not unlimited bot spam.
        hand = [p for p in profile.tools if p.key not in bought and p.rate * human_factor > tool.rate * human_factor + EPS]
        auto_candidates = [p for p in profile.robots if bots[p.key] < cfg.robot_limit_per_kind and p.rate * robot_factor > EPS]
        return hand, auto_candidates

    def choice(rate):
        hand, auto_candidates = available()
        if not hand and not auto_candidates:
            return None
        def wait(p):
            gap = max(0., p.price - cash)
            return 0. if gap <= EPS else gap / (rate * profile.money_per_m2) if rate > EPS else math.inf
        def gain(p):
            return ((p.rate - tool.rate) * human_factor if p.category == "tool" else p.rate * robot_factor)
        if cfg.strategy == "instant":
            # The next price-ordered better hand tool; bots are considered
            # after that ladder is exhausted. No implicit skip to the best.
            return min(hand or auto_candidates, key=lambda p: (p.price, p.key))
        window = min(cfg.planning_s, cfg.duration_s - t)
        if cfg.strategy == "automation":
            # Prioritize the first of each deployable bot when it can be
            # financed within the next explicit planning interval.
            first_bots = [p for p in auto_candidates if bots[p.key] == 0 and wait(p) <= window]
            if first_bots:
                return min(first_bots, key=lambda p: (p.price, p.key))
        pool = hand + auto_candidates
        def score(p):
            return _purchase_net(
                baseline=rate * profile.money_per_m2, gain=gain(p) * profile.money_per_m2,
                price=p.price, window=window, wait=wait(p), shopping=cfg.purchase_delay_s,
                assignment=cfg.robot_assignment_s if p.category == "robot" else 0.)
        best = max(pool, key=lambda p: (score(p), -p.price, p.key))
        # If no candidate repays within the short plan, work towards the
        # earliest affordable improvement, while still allowing a stalled run.
        return best if score(best) > 0 else min(pool, key=lambda p: (wait(p), p.price, p.key))

    event("start", budget=profile.start_money, initial_cost=tool.price, cash=cash)
    reason = "horizon"
    if cfg.target == "atem":
        reason = "target_reached"
    else:
        arrived = pause(cfg.setup_s + start_walk / profile.walk_speed, "start")
        if arrived:
            event("arrive", distance_m=start_walk)
        while arrived and t <= cfg.duration_s and completed < profile.field_count:
            h, r = rates()
            rate = h + r
            next_purchase = choice(rate)
            final_plan = next_purchase
            plan = next_purchase.key if next_purchase else None
            if plan != last_plan:
                event("plan", key=plan, cash=cash)
                last_plan = plan
            if next_purchase and cash + max(EPS, next_purchase.price * 1e-12) >= next_purchase.price:
                affordable = t
                gain = ((next_purchase.rate - tool.rate) * human_factor if next_purchase.category == "tool" else next_purchase.rate * robot_factor)
                delay = cfg.purchase_delay_s
                if delay > cfg.duration_s - t:
                    pause(delay, "shopping")
                    break
                pause(delay, "shopping")
                cash = max(0., cash - next_purchase.price)
                spent += next_purchase.price
                counts[next_purchase.key] += 1
                if next_purchase.category == "tool":
                    tool = next_purchase
                else:
                    bots[next_purchase.key] += 1
                bought.setdefault(next_purchase.key, t)
                purchase = dict(time_s=t, affordable_s=affordable, key=next_purchase.key,
                                category=next_purchase.category, cost=next_purchase.price,
                                cash_after=cash, direct_m2=direct, completed_hexes=completed,
                                marginal_effective_m2_s=gain,
                                payback_work_s=(next_purchase.price/(gain*profile.money_per_m2) if gain > EPS else None))
                purchase_events.append(purchase)
                event("purchase", **{k: v for k, v in purchase.items() if k != "time_s"})
                final_plan = None
                if next_purchase.key == cfg.target:
                    reason = "target_reached"
                    break
                if next_purchase.category == "robot":
                    arrived = pause(cfg.robot_assignment_s, "assignment")
                continue
            if t >= cfg.duration_s:
                break
            if not math.isfinite(rate * profile.money_per_m2):
                raise ValueError("Rate/Teamlohn nicht endlich: Profil oder Roboterlimit pruefen")
            if rate <= EPS:
                reason = "stalled_no_productive_rate"
                event("blocked", reason=reason, target=next_purchase.key if next_purchase else None)
                break
            next_field_s = max(0., profile.direct_per_field - field_progress) / rate
            next_buy_s = (max(0., next_purchase.price - cash) / (rate * profile.money_per_m2)
                          if next_purchase else math.inf)
            dt = min(next_field_s, next_buy_s, cfg.duration_s - t)
            increment = min(max(0., profile.direct_per_field - field_progress), dt * rate)
            # Guard a pathological floating-point threshold from an endless loop.
            if t + dt == t and next_field_s > EPS and next_buy_s > EPS:
                reason = "stalled_precision"
                break
            if sample_i < len(samples): sample_before(t + dt, rate)
            t += dt
            time_spent["work"] += dt
            if plan is not None:
                wait_seconds[plan] = wait_seconds.get(plan, 0.) + dt
            direct += increment
            field_progress += increment
            human_m2 += increment * h / rate
            robot_m2 += increment * r / rate
            cash += increment * profile.money_per_m2
            # Field completion before buying, matching the ledger payout.
            if next_field_s <= dt + 1e-11:
                rest = max(0., profile.field_area - profile.direct_per_field)
                bonus = profile.base_bonus + completed * profile.bonus_step
                auto += rest
                cash += bonus + (rest * profile.money_per_m2 if profile.pay_rest else 0.)
                earned_bonus += bonus
                completed += 1
                peak_cash = max(cash, peak_cash)
                event("hex", completed=completed, direct_m2=profile.direct_per_field,
                      auto_m2=rest, bonus=bonus, cash=cash)
                field_progress = 0.
                if completed == profile.field_count:
                    reason = "planet_completed"
                    break
                # No free teleport: finish field, travel together, assign bots.
                arrived = pause(field_walk / profile.walk_speed, "travel")
                if arrived and any(bots.values()):
                    arrived = pause(cfg.robot_assignment_s, "assignment")
            peak_cash = max(cash, peak_cash)

    while sample_i < len(samples):
        at = samples[sample_i]
        capture(at, carried=at > t + EPS)
        sample_i += 1
    by_area = direct * profile.money_per_m2
    by_rest = auto * profile.money_per_m2 if profile.pay_rest else 0.
    income = by_area + by_rest + earned_bonus
    state = {}
    never = []
    unreachable = []
    for p in candidates:
        if counts[p.key]:
            state[p.key] = "purchased"
        else:
            never.append(p.key)
            if p.category == "robot" and cfg.robot_limit_per_kind == 0:
                state[p.key] = "disabled_by_assumption"
            elif peak_cash + max(EPS, p.price * 1e-12) < p.price:
                state[p.key] = "not_affordable"
                unreachable.append(p.key)
            elif p.category == "tool" and p.rate <= tool.rate:
                state[p.key] = "skipped_or_dominated"
            else:
                state[p.key] = "affordable_never_selected"
    event("stop", reason=reason, cash=cash)
    return dict(schema=SCHEMA, profile=profile.name, profile_sha256=profile.sha256,
                assumptions=asdict(cfg), limits=ESTIMATE_LIMITS,
                ignored_profile_sections=list(profile.ignored_sections),
                effective=dict(player_activity=activities, robot_activity=robot_activity,
                               human_rate_multiplier=human_factor, robot_rate_multiplier=robot_factor,
                               start_walk_m=start_walk, field_travel_m=field_walk),
                end_reason=reason, elapsed_s=t, field_count=profile.field_count,
                mean_hex_m2=profile.field_area, completed_hexes=completed,
                direct_m2=direct, auto_m2=auto, human_m2=human_m2, robot_m2=robot_m2,
                start_budget=profile.start_money, initial_breath_cost=next(p.price for p in profile.tools if p.key=="atem"),
                income=dict(direct_area=by_area, automatic_rest=by_rest, hex_bonus=earned_bonus, total=income),
                spent=spent, cash=cash, peak_cash=peak_cash, time_s=time_spent,
                best_tool=tool.key, robots=bots, buy_time_s=bought, purchase_counts=counts,
                purchases=purchase_events, candidate_status=state, time_working_towards_s=wait_seconds,
                catalog={p.key: dict(price=p.price, nominal_m2_s=p.rate, category=p.category) for p in candidates},
                end_goal=(dict(key=final_plan.key, cost=final_plan.price,
                               gap=max(0., final_plan.price-cash)) if final_plan and reason != "planet_completed" else None),
                never_selected=never, never_affordable=unreachable,
                not_modelled=dict(profile.unsupported), events=events, ledger_samples=ledger_samples)


def print_report(r):
    print(f"Profil {r['profile']} / SHA256 {r['profile_sha256']} | {r['assumptions']['players']} Spieler | {r['assumptions']['strategy']} | Seed {r['assumptions']['seed']}")
    print("Szenario, KEINE gemessene Spielzeit:")
    for key, value in r["effective"].items():
        print(f"  {key}: {value}")
    for limit in r["limits"]:
        print(f"  Annahme: {limit}")
    print(f"\nStart {r['start_budget']:.2f} - Atem {r['initial_breath_cost']:.2f} (ein Teamkauf)")
    print(f"{'Zeit s':>10} {'Kauf':27} {'Preis':>12} {'Rest':>12} {'Hex':>5}")
    for p in r["purchases"]:
        print(f"{p['time_s']:10.2f} {p['key']:27} {p['cost']:12.2f} {p['cash_after']:12.2f} {p['completed_hexes']:5}")
    print(f"\nEnde: {r['end_reason']} nach {r['elapsed_s']:.2f} s, {r['completed_hexes']}/{r['field_count']} Hexe")
    print(f"Direkt {r['direct_m2']:.3f} m² (Mensch {r['human_m2']:.3f}, Roboter {r['robot_m2']:.3f}); automatisch {r['auto_m2']:.3f} m²")
    print("Einnahmen:", ", ".join(f"{key}={value:.2f}" for key, value in r["income"].items()))
    print(f"Ausgaben {r['spent']:.2f} | Konto {r['cash']:.2f} | hoechstes freies Budget {r['peak_cash']:.2f}")
    print("Zeit s:", ", ".join(f"{key}={value:.2f}" for key, value in r["time_s"].items()))
    print("Am Ende geplantes Upgrade:", r["end_goal"] or "-")
    print("Nicht gekauft:", ", ".join(r["never_selected"]) or "-")
    print("Per Annahme deaktiviert:", ", ".join(
        key for key, status in r["candidate_status"].items() if status == "disabled_by_assumption") or "-")
    print("Nie bezahlbar:", ", ".join(r["never_affordable"]) or "-")
    print("Nicht modelliert:", ", ".join(r["not_modelled"]))


def parser():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--profile", default=str(DATEI), help="volle TOML, nur lesend")
    p.add_argument("--players", type=int, choices=(1, 2), default=1)
    p.add_argument("--duration-s", type=float, default=7200.)
    p.add_argument("--strategy", choices=STRATEGIES, default="instant")
    p.add_argument("--seed", type=int, default=0)
    for name in ("activity", "hand_overlap", "duo_overlap", "robot_activity", "robot_overlap", "variation",
                 "setup_s", "start_walk_m", "field_travel_m", "purchase_delay_s", "robot_assignment_s", "planning_s"):
        p.add_argument("--" + name.replace("_", "-"), type=float, default=getattr(Assumptions(), name))
    p.add_argument("--robot-limit-per-kind", type=int, default=1)
    p.add_argument("--target", help="stoppe nach Kauf dieser modellierten Spiel-ID")
    p.add_argument("--format", choices=("text", "json"), default="text")
    p.add_argument("--summary-only", action="store_true", help="keine Hex-Ereignisliste (Käufe bleiben)")
    p.add_argument("--sample-times", default="", help="optionale kommagetrennte Zeitpunkte in Sekunden für Kontostände")
    return p


def main():
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    p = parser()
    args = vars(p.parse_args())
    try:
        profile = load_profile(args.pop("profile"))
        output = args.pop("format")
        summary = args.pop("summary_only")
        timestamps = [float(x) for x in args.pop("sample_times").split(",") if x]
        result = simulate(profile, Assumptions(**args), include_events=not summary, sample_times=timestamps)
        if output == "json":
            print(json.dumps(result, ensure_ascii=False, indent=2, allow_nan=False))
        else:
            print_report(result)
    except (ValueError, OverflowError, TypeError) as exc:
        p.exit(2, f"Simulation: {exc}\n")


if __name__ == "__main__":
    main()