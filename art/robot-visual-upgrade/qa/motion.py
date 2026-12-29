"""Mechanische Anschläge und Verbindungszonen für die beiden Heizkopfrigs."""

from itertools import combinations, pairwise, product

import numpy as np
from contact import Surface, dot


def belt_clearance(belt, center, wheel):
    """Vollkreis des Rads gegen den kleinsten Innenradius der Banddreiecke."""
    yz = belt[:, :, 1:] - center[1:]
    edges = np.roll(yz, -1, axis=1) - yz
    side = yz[..., 0] * edges[..., 1] - yz[..., 1] * edges[..., 0]
    if ((side > 0).all(1) | (side < 0).all(1)).any():
        return -np.inf  # Die projizierte Radachse liegt in einer Bandfläche.
    t = np.clip(-dot(yz, edges) / np.maximum(dot(edges, edges), 1e-18), 0, 1)
    inner = np.linalg.norm(yz + t[..., None] * edges, axis=2).min()
    radius = np.linalg.norm(wheel[:, :, 1:] - center[1:], axis=2).max()
    return inner - radius


def check_belts(tri, groups, labels, size, parts, centers, errors):
    """Beide Laufbänder sind Teil desselben Ground-Netzes wie die Schutzbleche."""
    names = np.array(labels)
    belts = np.unique(groups[names == "Ground/Tread"])
    if len(belts) != 2:
        errors.append(f"{len(belts)} statt zwei getrennte Bänder")
        return [], Surface(parts["Ground"])
    gaps = []
    stationary = Surface(tri[np.char.startswith(names, "Ground/") & ~np.isin(groups, belts)])
    for k in belts:
        belt = Surface(tri[groups == k])
        hits = belt.crossings(stationary)
        if len(hits):
            errors.append(f"Band durchdringt Fahrgestell bei {(hits[0] * size).round(6)} m")
        count = 0
        for key, wheel in parts.items():
            if not key.startswith("WheelSpin_"):
                continue
            x = wheel[:, :, 0]
            if belt.lo[0] > x.max() or belt.hi[0] < x.min():
                continue
            count += 1
            gap = belt_clearance(belt.tri, centers[key], wheel)
            if not -2e-7 <= gap <= 0.00015:
                errors.append(f"Abstand Band / {key}: {gap * size * 1000:.5f} mm")
            gaps.append(round(float(gap * size * 1000), 5))
        if count != 3:
            errors.append(f"Band {k} ohne drei passende Rollen")
    return gaps, stationary


def rx(degrees):
    c, s = np.cos(np.radians(degrees)), np.sin(np.radians(degrees))
    return np.array([[1, 0, 0], [0, c, -s], [0, s, c]])


def ry(degrees):
    c, s = np.cos(np.radians(degrees)), np.sin(np.radians(degrees))
    return np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]])


def rz(degrees):
    c, s = np.cos(np.radians(degrees)), np.sin(np.radians(degrees))
    return np.array([[c, -s, 0], [s, c, 0], [0, 0, 1]])


def maximum(a, b, low, high):
    """Maximum von a cos(w) + b sin(w), für Intervalle innerhalb ±90°."""
    l, h = np.radians([low, high])
    angle = np.arctan2(b, a)
    edges = np.maximum(a * np.cos(l) + b * np.sin(l), a * np.cos(h) + b * np.sin(h))
    return np.where((angle >= l) & (angle <= h), np.hypot(a, b), edges)


def minimum_height(xyz, lower=-75, upper=9):
    """Minimum von y cos(p) − z sin(p) auf dem gesamten Neigeintervall."""
    _, y, z = xyz.reshape(-1, 3).T
    return -maximum(-y, z, lower, upper).max()


def outlet_radius(tri, outlet):
    """Die Stirnfläche der Lippe muss um den HeatOutlet zentriert sein."""
    relative = tri - outlet
    front = relative[(np.abs(relative[..., 2]) < 1e-6).all(1)]
    if not len(front) or relative[..., 2].min() < -1e-6:
        return None
    # Die innere Kante jedes Ringsegments liegt an der Öffnung. Ein
    # einseitig verschobener, verkippter oder geschlossener Ring fällt auf.
    points = np.unique(front[..., :2].reshape(-1, 2), axis=0)
    radii = np.linalg.norm(points, axis=1)
    rim = points[np.abs(radii - radii.min()) < 1e-6]
    if len(rim) < 3 or np.linalg.norm(rim.mean(0)) > 1e-6:
        return None
    rim = rim[np.argsort(np.arctan2(rim[:, 1], rim[:, 0]))]
    sides = np.roll(rim, -1, axis=0) - rim
    return ((rim[:, 0] * sides[:, 1] - rim[:, 1] * sides[:, 0]) / np.linalg.norm(sides, axis=1)).min()


def rear_z(xyz, yaw, pitched):
    """Hinterste Z-Lage bei beliebiger Kombination von Yaw und Pitch."""
    x, y, z = xyz.reshape(-1, 3).T
    # cos(yaw) bleibt positiv, daher darf das Z-Maximum der Neigung
    # zuerst gebildet werden.
    if pitched:
        z = maximum(z, y, -75, 9)
    return maximum(z, -x, -yaw, yaw).max()


def radial_bound(xyz, center, yaw, pitched):
    """Horizontaler Abstand zur Mitte einschließlich beider Schwenkachsen.

    Für feste Drehung ist der quadrierte Abstand konvex in der geneigten
    Z-Koordinate. Das Maximum liegt daher an einem ihrer beiden Extremwerte.
    """
    x, y, z = xyz.reshape(-1, 3).T
    cx, _, cz = center
    peaks = (maximum(z, y, -75, 9), -maximum(-z, -y, -75, 9)) if pitched else (z,)
    return max(
        np.sqrt(
            (cx**2 + cz**2 + x * x + p * p + 2 * maximum(cx * x + cz * p, cx * p - cz * x, -yaw, yaw)).max()
        )
        for p in peaks
    )


def sideways_radius(xyz, yaw, pitched):
    """Konservative Schranke auch für unabhängig gegeneinander gerichtete Köpfe.

    Die Drehung um X erhält den Abstand zur X-Achse. Selbst beim gesamten
    möglichen Z-Ausschlag liegt das seitliche Maximum entweder am Anschlag
    oder bei atan2(|z|, |x|). Mehrere Zwischenwinkel sind hier nicht nötig.
    """
    v = np.abs(xyz.reshape(-1, 3))
    x, z = v[:, 0], v[:, 2]
    if pitched:
        z = np.linalg.norm(v[:, 1:], axis=1)
    angle = np.minimum(np.arctan2(z, x), np.radians(yaw))
    return (x * np.cos(angle) + z * np.sin(angle)).max()


def mount(points, joint):
    """Nur die tatsächlichen Lagersitze im jeweiligen lokalen System zulassen."""
    x, y, z = points.T
    eps = 2e-6
    if joint == "hinge":
        return (np.hypot(y, z) <= 0.020 + eps) & (abs(x) <= 0.095 + eps)
    if joint == "fork":
        return (y >= 0.125 - eps) & (y <= 0.160 + eps) & (np.hypot(x, z) <= 0.051 + eps)
    if joint == "axle":
        return (np.hypot(y, z) <= 0.040 + eps) & (abs(x) >= 0.18 - eps) & (abs(x) <= 0.44 + eps)
    if joint == "suspension":
        return (abs(x) <= 0.21 + eps) & (abs(z - 0.04) <= 0.24 + eps) & (y >= 0.30 - eps) & (y <= 0.40 + eps)
    if joint == "eyelid":
        return (abs(x) <= 0.045) & (abs(y) <= 0.055) & (abs(z) <= 0.015)
    raise ValueError(f"Unknown joint {joint}")


def sweep(parts, centers, size, radius, height, chassis_without_belts, errors):
    """Koordinaten in der E46-Grundpose, metrische Ausgabe für beide Modelle."""
    large = "NozzleYaw_2" in centers
    yaw_max = 16 if large else 30
    suffixes = ["", "_2", "_3"] if large else [""]
    wheels = sorted(k for k in parts if k.startswith("WheelSpin_"))
    eyes = ["Blink_L", "Blink_R"]
    shell = "BodySpring"
    rest = {k: Surface(v) for k, v in parts.items()}
    messages = {}
    stats = {"sampled_poses": 0, "joint_checks": {}, "contacts_outside_mounts": 0}
    extent = np.zeros(2)

    def wrong(message, pos):
        messages.setdefault(message, pos)

    def clearance(k, obj, pose):
        xyz = obj.tri.reshape(-1, 3)
        extent[0] = max(extent[0], np.linalg.norm(xyz[:, [0, 2]], axis=1).max())
        extent[1] = max(extent[1], obj.hi[1])
        if obj.lo[1] < -1e-5:
            wrong(f"Boden durchdrungen: {k}", pose)

    def check(i, a, j, b, pose, joint=None, origin=0, rot=None):
        hits = a.crossings(b)
        pair = f"{i} / {j}"
        if joint:
            count = stats["joint_checks"]
            count[joint] = count.get(joint, 0) + 1
            if len(hits):
                local = hits - origin
                if rot is not None:
                    local = local @ rot
                hits = hits[~mount(local, joint)]
            elif not a.attached(b):
                wrong(f"Verbindung offen: {pair}", pose)
        if len(hits):
            stats["contacts_outside_mounts"] += 1
            point = (hits[0] * size).round(6).tolist()
            wrong(f"Schnitt: {pair}", f"{pose}, bei {point} m")

    # Das ganze bewegliche Deck inklusive beider Augen wird gepaart mit
    # Hebe-, Roll- und Nickanschlag sowie den beiden Blinzelgrenzen.
    fixed = rest["Ground"]
    clearance("Ground", fixed, "Ruhe")
    bounds = extent.copy()
    all_deck = np.concatenate([parts[shell], *(parts[k] for k in eyes)])
    spring = centers[shell]
    # Volle Karosseriegrenzen inklusive kürzestem Augenhub. Die Länge
    # eines Vektors bleibt beim Nicken und Rollen gleich.
    shapes = [all_deck] + [(parts[k] - centers[k]) * [1, 0.12, 1] + centers[k] for k in eyes]
    deck = np.concatenate(shapes).reshape(-1, 3) - spring
    x, y, z = deck.T
    bounds[0] = max(bounds[0], np.linalg.norm(deck, axis=1).max() + np.hypot(spring[0], spring[2]))
    top = maximum(maximum(y, x, -1.2, 1.2), -z, -1.2, 1.2).max()
    bounds[1] = max(bounds[1], top + spring[1] + 0.004)
    deck_poses = []
    for pitch, roll, lift in product((-1.2, 0, 1.2), (-1.2, 0, 1.2), (-0.004, 0, 0.004)):
        r = rx(pitch) @ rz(roll)
        body = Surface((all_deck - spring) @ r.T + spring + [0, lift, 0])
        label = f"Nicken {pitch} Rollen {roll} Hub {lift}"
        clearance(shell, body, label)
        check(shell, body, "Ground", fixed, label, "suspension")
        deck_poses.append((label, body))
    for k in eyes:
        c = centers[k]
        for blink in (0.12, 0.5, 1.0):
            eye = Surface((parts[k] - c) * [1, blink, 1] + c)
            check(k, eye, shell, rest[shell], f"Blinzeln {blink}", "eyelid", c)
            other = eyes[1] if k == eyes[0] else eyes[0]
            check(k, eye, other, rest[other], f"Blinzeln {blink}")
    stats["sampled_poses"] += len(deck_poses) + 3

    wheel_envelopes = {}
    for k in wheels:
        c = centers[k]
        vx = parts[k].reshape(-1, 3)
        radii = np.linalg.norm((vx - c)[:, 1:], axis=1)
        r = radii.max()
        bounds[0] = max(bounds[0], np.hypot(vx[:, 0], np.abs(c[2]) + radii).max())
        bounds[1] = max(bounds[1], r + c[1])
        if c[1] - r < -1e-6:
            wrong(f"Rad erreicht Boden: {k}", f"Radius {r}")
        wheel_envelopes[k] = (rest[k].lo[0], rest[k].hi[0], c, r)
    for i, j in combinations(wheels, 2):
        a, b, c, r = wheel_envelopes[i]
        p, q, d, s = wheel_envelopes[j]
        if a < q and p < b and np.linalg.norm(c[1:] - d[1:]) < r + s - 1e-5:
            wrong(f"Rad-Schwenkhüllen überschneiden sich: {i} / {j}", "Vollkreis")
    for angle in range(0, 360, 15):
        for k in wheels:
            c = centers[k]
            wheel = Surface((parts[k] - c) @ rx(angle).T + c)
            pose = f"Rad {angle}°"
            clearance(k, wheel, pose)
            # Das Rad läuft tangential an der Bandinnenseite. Die reale
            # Bandgeometrie war bereits gegen den vollen Rotationskörper
            # geprüft. Für Achsen und Träger bleiben die Einzelstellungen.
            check(k, wheel, "Ground", chassis_without_belts, pose, "axle", c * [0, 1, 1])
            for label, body in deck_poses:
                check(k, wheel, shell, body, pose + " " + label)
    stats["sampled_poses"] += 24

    yaw_angles = np.linspace(-yaw_max, yaw_max, 9)
    work_pitch = -np.degrees(
        np.arctan2(centers["NozzleYaw"][1], centers["NozzleYaw"][2] - centers["Effect"][2])
    )
    pitch_angles = [-75, work_pitch, -70, -60, -50, -40, -30, -20, -10, 0, 5, 9]
    stats["work_pitch_degrees"] = round(float(work_pitch), 5)
    stats["emission_rays"] = 0
    envelopes, gaps = [], []
    for s in suffixes:
        yaw_node, head = "NozzleYaw" + s, "NozzlePivot" + s
        c = centers[yaw_node]
        fork, tip = parts[yaw_node] - c, parts[head] - c
        bounds[0] = max(bounds[0], radial_bound(fork, c, yaw_max, False), radial_bound(tip, c, yaw_max, True))
        bounds[1] = max(bounds[1], c[1] + max(fork[..., 1].max(), -minimum_height(-tip)))
        spread = max(sideways_radius(fork, yaw_max, False), sideways_radius(tip, yaw_max, True))
        envelopes.append((c[0] - spread, c[0] + spread))
        gap = c[1] + min(minimum_height(tip), fork[..., 1].min())
        gaps.append(gap)
        if gap <= 0:
            wrong(f"Kein Düsenfreigang: {head}", f"y = {gap}")
        # Austrittsanker an der Lippe mit zurückliegendem Auslass.
        start = centers["HeatOutlet" + s]
        opening = outlet_radius(parts[head], start)
        if opening is None or opening <= 0.001:
            wrong(f"Austrittsanker nicht im Zentrum der Lippe: {head}", f"Radius = {opening}")
        stats["rim_radius" + s + "_mm"] = None if opening is None else round(opening * size * 1000, 4)
        _, _, _, depth = rest[head].tree.ray_cast(start, [0, 0, 1])
        if depth is None or depth < 0.001:
            wrong(f"Verschlossener oder fehlender Auslass: {head}", f"Tiefe = {depth}")
        stats["recess" + s + "_mm"] = None if depth is None else round(depth * size * 1000, 4)
        z_back = c[2] + max(rear_z(fork, yaw_max, False), rear_z(tip, yaw_max, True))
        for k, (_, _, d, radius_wheel) in wheel_envelopes.items():
            if z_back >= d[2] - radius_wheel:
                wrong(f"Rad und Kopf nicht durch Z trennbar: {k} / {head}", f"z = {z_back}")
        for yaw in yaw_angles:
            r = ry(yaw)
            y = Surface(fork @ r.T + c)
            pose = f"Yaw {yaw:g}°"
            clearance(yaw_node, y, pose)
            check(yaw_node, y, "Ground", fixed, pose, "fork", c)
            for label, body in deck_poses:
                check(yaw_node, y, shell, body, pose + " " + label)
            for pitch in pitch_angles:
                orient = r @ rx(pitch)
                p = Surface(tip @ orient.T + c)
                label = f"{pose} Pitch {pitch}°"
                clearance(head, p, label)
                check(head, p, yaw_node, y, label, "hinge", c, r)
                check(head, p, "Ground", fixed, label)
                for desc, body in deck_poses:
                    check(head, p, shell, body, label + " " + desc)
                # Die Mündungsachse ist die lokale -Z-Achse des HeatOutlet.
                # Nur den sichtbaren Strahl gegen die lokale Aufstandsebene
                # prüfen. Dies erzeugt keinen spielmechanischen Kontakt.
                direction = -orient[:, 2]
                if direction[1] <= -0.75:
                    outlet = orient @ (start - c) + c
                    distance = outlet[1] / -direction[1]
                    stats["emission_rays"] += 1
                    for target in (p, y, fixed):
                        if target.tree.ray_cast(outlet, direction, distance)[0] is not None:
                            wrong(f"Blockierte Mündungsachse: {head}", label)
                    if yaw == 0 and pitch == work_pitch:
                        ground = outlet + direction * distance
                        expected = [c[0], 0, centers["Effect"][2]]
                        if not np.allclose(ground, expected, atol=1e-6, rtol=0):
                            wrong(f"Abweichung vom Effektstreifen: {head}", label)
    stats["sampled_poses"] += len(yaw_angles) * len(pitch_angles)
    stats["head_poses_per_head"] = len(yaw_angles) * len(pitch_angles)
    stats["minimum_head_ground_mm"] = round(float(min(gaps)) * size * 1000, 4)
    if len(envelopes) > 1:
        margin = min(b[0] - a[1] for a, b in pairwise(envelopes))
        stats["min_independent_joint_gap_mm"] = round(float(margin) * size * 1000, 4)
        if margin <= 0:
            wrong("Köpfe ohne unabhängigen seitlichen Freiraumnachweis", f"X-Hüllen {envelopes}")
    stats["sampled_radius_height_m"] = (extent * size).round(6).tolist()
    stats["bound_radius_height_m"] = (bounds * size).round(6).tolist()
    if (extent > bounds + 1e-6).any():
        wrong("Hüllenschranke unterschritten", f"{extent * size} m gegen {bounds * size} m")
    if bounds[0] * size > radius or bounds[1] * size > height:
        wrong("E268-Hülle nicht belegt", f"{bounds * size} m gegen {[radius, height]} m")
    errors.extend(f"{reason}: {pose}" for reason, pose in messages.items())
    return stats
