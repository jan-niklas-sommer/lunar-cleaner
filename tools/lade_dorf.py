"""Original fieldbook miniatures. Dimensions given in thousandths of globe radius."""


def _prism(m, points, back, front, paint):
    """CCW profile, star-shaped about the first vertex, extruded along +Z."""
    a = [(x / 1000, y / 1000, back / 1000) for x, y in points]
    b = [(x / 1000, y / 1000, front / 1000) for x, y in points]
    for i in range(1, len(a) - 1):
        m.tri(a[0], a[i + 1], a[i], paint)
        m.tri(b[0], b[i], b[i + 1], paint)
    for i in range(len(a)):
        m.tri(a[i - 1], a[i], b[i], paint)
        m.tri(a[i - 1], b[i], b[i - 1], paint)


def _blocks(m, rows):
    for x, y, z, w, h, d, color in rows:
        m.box((x / 1000, y / 1000, z / 1000), (w / 1000, h / 1000, d / 1000), color)


def cabin(m):
    """Forester's cabin, cf. villages/daten/huette_foerster.json."""
    oak, trim, light, snow = 'af5233', '582f31', 'ffdf84', 'f4fcff'
    _prism(m, [(-166, 22), (166, 22), (166, 239), (0, 372), (-166, 239)],
           -131, 109, oak)
    # Continuous folded fascia and snow mantle with clipped eaves.
    _prism(m, [(0, 369), (216, 196), (222, 218), (0, 397), (-222, 218), (-216, 196)],
           -155, 171, trim)
    _prism(m, [(0, 394), (223, 214), (229, 231), (220, 247),
               (15, 413), (-15, 413), (-220, 247), (-229, 231), (-223, 214)],
           -160, 177, snow)
    _blocks(m, [
        (0, 9, -11, 350, 40, 256, '65545a'),
        (0, 20, 145, 322, 25, 68, '985237'),
        (0, 207, -11, 354, 21, 262, trim),
        (-68, 109, 114, 100, 158, 18, trim),
        (-68, 103, 124, 76, 142, 10, '247577'),
        (-68, 135, 130, 45, 37, 5, light),
        (0, 275, -11, 71, 66, 248, trim),
        (0, 275, -11, 49, 44, 255, light),
        (89, 381, -60, 53, 147, 56, '964031'),
        (89, 452, -60, 70, 21, 72, trim),
        (89, 469, -60, 60, 14, 62, '472f38'),
    ])
    m.ball((-.043, .092, .131), (.009, .009, .009), 'ffc552')
    for s in (-1, 1):
        _blocks(m, [
            (146*s, 119, 152, 21, 180, 22, trim),
            (158*s, 116, -125, 24, 178, 25, trim),
            (167*s, 123, -15, 18, 106, 119, trim),
            (177*s, 123, -15, 8, 83, 96, light),
            (181*s, 123, -15, 7, 86, 10, trim),
        ])
    for x, z, s in [(72, 109, 1), (76, -131, -1), (-76, -131, -1)]:
        _blocks(m, [
            (x, 123, z, 114, 106, 19, trim),
            (x, 123, z+11*s, 92, 83, 8, light),
            (x, 123, z+15*s, 10, 87, 7, trim),
            (x, 70, z+12*s, 125, 13, 23, snow),
        ])


def truck(m):
    """Short wheelbase municipal plough. Twin support arms support the rolled blade."""
    steel, tyre, amber = '354459', '212538', 'ffac24'
    body, glass, ivory = 'dc4824', '398496', 'fff3cc'
    _blocks(m, [
        (-37, 76, 0, 308, 44, 127, steel),
        (-38, 110, 0, 306, 43, 129, body),
        (-149, 142, 0, 85, 32, 148, amber),
        (73, 139, 0, 89, 26, 150, amber),
        (-45, 225, 0, 166, 17, 179, ivory),
        (-48, 239, 0, 65, 12, 49, steel),
        (118, 119, 0, 10, 40, 89, steel),
    ])
    _prism(m, [(-115, 130), (43, 130), (17, 220), (-110, 220)], -76, 76, glass)
    for s in (-1, 1):
        z = s * .077
        m.box((.030, .174, z), (.014, .094, .011), body, rz=.281)
        _blocks(m, [
            (-109, 173, 77*s, 16, 91, 13, body),
            (-43, 174, 77*s, 10, 92, 9, steel),
            (121, 128, 60*s, 13, 25, 31, ivory),
            (145, 68, 43*s, 80, 19, 18, steel),
            (-192, 113, 46*s, 9, 21, 30, 'ff7764'),
        ])
    m.cyl((-.048, .256, 0), .018, .024, amber)
    for x in (-.135, .062):
        m.cyl((x, .058, 0), .017, .19, steel, axis='z')
        for s in (-1, 1):
            m.cyl((x, .058, .092*s), .058, .053, tyre, axis='z')
            m.cyl((x, .058, .118*s), .031, .009, ivory, axis='z')
            m.cyl((x, .058, .122*s), .016, .006, steel, axis='z')
    _prism(m, [(185, 64), (195, 115), (177, 115), (166, 61),
               (196, 16), (216, 22)], -124, 124, amber)
    _prism(m, [(195, 10), (219, 10), (219, 24), (193, 21)], -125, 125, steel)
