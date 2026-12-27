"""Original field-book drawings. Units are pencil-grid millimetres on a 64-square.
Each record is (solid / ink contour / brush detail, path, palette role).
In the small optical drawing fine strokes and stipple disappear.
"""
from collections import OrderedDict
PAGE = OrderedDict()
def panel(name,title,lines):
    PAGE[name] = (title,[s.strip().split('|',2) for s in lines.strip().splitlines() if s.strip()])
# The four destinations are physical things a member of the expedition would draw.
panel('nav-homebase','Basislager',"""
s|sage|M8 45l3-24 19-9 22 12 3 23-22 8z
s|mint|M8 44l4-21 17-9 18 13-4 22-13 5z
s|apricot|M7 25l19-17q3-2 5 0l17 14 9 2-1 6-12-2-16-13-15 13z
s|blue|M20 49l2-15 10-2 1 19-8 2z
s|glass|M37 32l5-1-1 7-5 1z
s|copper|M40 14l1-8 5 1-1 12z
l|ink|M12 46l7 3m17-2 7-2
f|ivory|M11 23l15-12m8 10 5 3M35 41l6-1
f|umber|M48 34l4 2m-5 2 4 2
""")
panel('nav-map','Faltkarte',"""
s|sage|M6 17l15-6 14 6 18-6q3-1 3 3l1 32-19 7-15-6-15 6z
s|paper|M6 16l15-6 14 6 18-6q2 0 2 3l1 31-19 7-15-6-15 6z
s|mint|M21 11l14 6 2 32-15-5z
l|teal|M10 34l5-7 6 2 6-4m6 11 8 3 9-7
s|apricot|M46 23c0 6-6 13-9 16-3-4-10-10-9-16 0-5 4-9 9-9 6 0 10 4 9 9z
s|paper|M40 23a3.3 3.3 0 1 1-6.6 0 3.3 3.3 0 1 1 6.6 0
f|umber|M10 40l3-1m31-21 4-2m-17 26 3 1
""")
panel('nav-shop','Werkbank',"""
s|copper|M9 33l45-1-1 6-43 3z
s|sage|M13 40l6-1-1 16-6 1zm31-3 6-1 2 16-6 1z
s|gold|M9 28q2-3 8-4l34-1 5 4-2 7-44 4z
s|teal|M18 29l1-7-6-4 1-9 6-3 1 8 5 2 5-6 3 5-3 9-6 3-1 4z
s|apricot|M38 27l-3-8 7-9 10 2 2 5-8 1-4 9z
l|ink|M19 48l25-3
f|ivory|M30 29l8-1m10-2 4 0M16 43l-1 6
""")
panel('nav-statistics','Messprotokoll',"""
s|teal|M13 13l33-5q4 0 5 5l4 38-37 5-4-2z
s|paper|M11 12l34-5q3 0 4 4l4 38-37 5-2-2z
s|gold|M21 9l2-4 12-1 3 3 1 6-17 2z
l|teal|M21 23l2 19 22-3
l|rust|M25 35l5-8 6 4 8-12
f|umber|M20 46l5-1m5-1 11-2
f|white|M25 8l9-1
""")
panel('resource-money','Stationsguthaben',"""
s|copper|M6 38q3-7 13-8 13-1 19 5l-1 12q-3 7-18 7-12-1-13-7z
s|gold|M6 37q2-8 15-9 11 0 17 6 1 7-13 10-15 2-19-7z
s|copper|M27 21q4-9 13-9 11 0 16 11 4 13-4 23-9 8-18 1-12-9-7-26z
s|gold|M23 20q4-10 14-10 12 1 15 13 3 13-5 22-8 6-16 0-12-10-8-25z
s|apricot|M36 17q2 7 6 8 3 1 4 3-5 2-7 9-2-4-3-6l-7-3q5-2 7-11z
f|paper|M28 20q2-4 5-5m13 19-3 6M10 36q3-4 10-4
f|umber|M12 45v3m5-2v3m5-3v3
""")
panel('resource-gas','Gaskartusche',"""
s|teal|M26 14l-2-7 4-3 12 1 1 5-4 4v5l-12 1z
s|sage|M23 17q7-4 17-1 6 2 8 10l2 17q0 11-13 13l-12-1q-10-1-10-12l1-15q0-6 7-11z
s|mint|M17 28q9-5 22-3l1 19q-12-2-24 3z
s|rust|M23 49q11 1 19-2l1 5q-8 4-20 1z
l|teal|M30 32q-7 4-4 8m7-8q-5 4-3 7
f|ivory|M20 24q1-5 7-5m-6 11-1 6
""")
panel('resource-plasma','Plasmazelle',"""
s|copper|M17 15l4-6 20-2 5 5-1 6-25 3z
s|glass|M19 21l25-3 4 24-3 8-19 3-6-7z
s|violet|M24 32q7 2 9-10l4 10 6-4-3 13-10 6 1-9-6 1z
s|sage|M22 46q10 3 25-2l-1 7-20 4z
l|teal|M25 17l14-2
f|white|M23 23l1 6m17-5 1 5
""")
panel('resource-power','Stromspeicher',"""
s|sage|M13 19l10-3-1-5 13-3 3 6 7-1 6 34-32 6z
s|mint|M12 19l28-5 5 34-29 5z
s|gold|M31 19l-12 19 9-1-2 10 14-21-9 2z
f|white|M16 24l1 7m24 10-1-5
l|teal|M24 13l8-2
""")
# Geological samples do not share one hexagon or backdrop.
panel('ice-snow','Schnee',"""
s|glass|M7 41q-2-8 7-12-2-8 8-11 5-12 17-8 9 2 10 11 11 2 9 12 6 7-1 13-5 7-17 5l-18 3Q9 53 7 41z
s|snow|M7 39q0-8 10-9-3-8 6-11 5-11 13-8 10 1 10 12 12 0 11 10 3 3 1 6-6 4-13 1-5 5-15 3-6 4-12 1-6 2-11-5z
l|teal|M21 30q4-6 8-5m11 10q4 2 7-1
f|white|M25 20q4-5 10-4
""")
panel('ice-normal','Normales Eis',"""
s|glass|M9 18l24-10 21 9-1 27-21 13-22-12z
s|mint|M9 18l23 10 22-11-20-10z
s|blue|M32 28l22-11-1 27-21 12z
l|teal|M18 26l5 8-3 4 5 6
f|ivory|M14 18l15 6m10-1 8-4
""")
panel('ice-glacier','Gletschereis',"""
s|blue|M6 43l7-21 14-11 8 2 8-5 12 8 4 31-21 8-26-3z
s|mint|M7 40l8-19 12-9 7 4 8-7 11 7-9 9-10-3-6 10-9 1-6 11z
l|snow|M12 46l13 0 10-9 10-2m-18 17 13-10 12-2
f|ivory|M17 23l10-7m14 7 9-6
""")
panel('ice-blue','Blaueis',"""
s|deep|M7 41l12-24 16-10 19 11 3 27-15 10-24-2z
s|blue|M7 41l12-24 16-10 8 5-12 20-12 11z
s|glass|M35 8l17 10-15 12-5 1 9-18z
l|mint|M20 47q7-11 13-13 9-4 17-14m-21 28q7-8 15-12l9-7
f|white|M14 37l8-15
""")
panel('ice-black','Schwarzeis',"""
s|deep|M5 43l9-18 17 2 7-14 16-5-3 17 7 11-12 11-22 8z
s|teal|M7 42l9-15 12 4 9-16 14-4-10 18-11 9-6 10z
l|glass|M32 29l1 7-7 6 6 2-4 5m15-21 6-7
f|white|M13 36l4-6m25-10 3-3
""")
panel('ice-crystal','Kristalleis',"""
s|violet|M8 42l2-18 9 3 5 11 1-20 8-13 8 9 1 16 8-9 7 3-3 20-14 10-20-1z
s|snow|M25 18l8-13 4 10-5 7z
s|lilac|M32 22l6-8 3 2-1 31-7 7z
s|glass|M9 25l8 3 10 19-8-5z
l|lilac|M43 40l8-11
f|white|M28 24l1 8m18 7 3-5
""")
panel('ice-ancient','Uraltes Eis',"""
s|sage|M7 23l15-14 24 2 10 15-3 23-26 7-20-9z
s|mint|M8 23l15-12 23 1 8 12-18 13-28-3z
s|gold|M31 19q12-3 17 5 3 8-6 14-9 7-18-1-6-8 0-14 5-6 14-3 6 3 3 9-3 6-9 4-5-3-1-7l4-2
l|teal|M13 40l12 5 11-1m-15 8 16-3
f|white|M16 22l8-7
""")
panel('ice-alien','Alien-Eis',"""
s|sage|M9 27l14-17 18-2 13 13 3 18-14 15-25-3-10-11z
s|acid|M16 24q8-11 20-8 11 3 14 14-6 12-18 13-11-3-16-10z
s|deep|M20 29q9-11 19-6 7 3 9 7-6 7-15 8-8-1-13-9z
s|apricot|M31 23l5 1-1 10-4 1z
l|mint|M13 37l9 8 8 1m10-33 7 6
f|white|M23 25l3-2
""")
# Atmospheric phenomena are weather rather than extra resource crystals.
panel('weather-clear','Klar',"""
s|gold|M18 31q0-13 13-15 13 0 16 12 2 12-10 17-14 4-19-10z
l|rust|M30 5l1 6m19 0-5 6m13 11-7 1m0 21-7-6m-11 13-1-7m-20 2 6-8M5 32l7-1m0-16 6 4
f|ivory|M23 30q0-7 7-10
""")
cloud='M9 31q-1-8 8-10 0-12 10-14 11-2 16 8 13-2 14 10 4 7-3 13-6 3-15 1l-20 1Q9 41 9 31z'
panel('weather-blizzard','Schneesturm',f"""
s|glass|{cloud}
l|deep|M9 42h20q6 0 6-4M7 51l20-1m12-5 11-1
l|teal|M44 48l-4 9m-2-6 8 3m5-14 2-4
f|ivory|M16 28q2-4 6-4m4-8 5-2
""")
panel('weather-fog','Nebel',"""
s|sage|M8 32q0-6 7-8 1-8 10-9 5-11 15-6 6 3 6 9 11-1 13 7 1 6-6 8l-29-1z
l|teal|M6 39q9-5 24-2l11-1m6 0 9-2M11 46q8-3 17-1l22-2m-32 10 18-1
f|white|M20 25q3-4 6-3m7-7 5-1
""")
panel('weather-freezing-rain','Eisregen',f"""
s|glass|{cloud}
s|blue|M19 43l-2 8-6 2-2-5z
s|blue|M37 42l-2 12-7 3-3-6z
s|blue|M54 41l-2 8-6 3-1-5z
f|ivory|M17 29l5-3m4-9 4-2
""")
panel('weather-thunderstorm','Gewitter',f"""
s|deep|{cloud}
s|gold|M32 28l11-2-7 11 9-1-19 22 4-15-9 1z
f|glass|M17 27l5-3m4-9 5-2
""")
panel('warning','Warnung',"""
s|rust|M26 9q5-6 10 1l23 37q4 7-3 8L10 56q-7-1-4-8z
s|apricot|M27 9q4-5 8 0l21 35q4 6-3 7l-43 2q-6-1-3-7z
s|ink|M28 20q4-3 7 0l-2 15-4 1z
s|ink|M32 39q4 0 4 4-1 4-5 3-4-1-3-4z
f|ivory|M13 43l6-10m1-3 2-4
""")
