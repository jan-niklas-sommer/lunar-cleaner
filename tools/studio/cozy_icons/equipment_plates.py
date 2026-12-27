"""Three bespoke cabinet plates using the common drawing primitives.
Atem is a person, not a fictional weapon. The unbranded expedition wagon
keeps the production game's boxy glazing and spare wheel.
"""
from collections import OrderedDict
HERO=OrderedDict()
def add(id,t,s):
    HERO[id]=(t,[x.strip().split('|',2) for x in s.strip().splitlines() if x.strip()])
add('atem','Warmer Atem',"""
s|sage|M8 36q-5-7-2-17 1-7 8-11 13-7 23 2 6 6 3 17l-5 8-5 5-9 5-11-3z
s|mint|M8 23q-1-12 9-16 11-4 18 2l4 4-2 4-14-2-8 9z
s|deep|M18 18q6-7 16-5 5 1 5 6l-3 9-6 2-11-3q-5-4-1-9z
s|glass|M20 18q6-5 13-3l1 2-9 4-5 4-2-2z
s|sage|M10 28q5-2 7 3 1 6-4 8-6 1-7-5-1-4 4-6z
s|gold|M11 30q4-1 4 3t-3 3q-3-1-2-4z
s|apricot|M9 39q6 5 13 3l9-4 4 4-6 7-5 6-3-5-10-2-3-5z
s|copper|M22 44l7-3 6 11-5-1-3 5z
s|snow|M38 31q2-4 7-3 0-5 6-5 1-5 6-3 5 2 3 6 3 4-1 7-4 3-8 1-4 4-8 0l-4 1z
l|teal|M38 39q6 3 12 0
f|ivory|M10 18q3-6 9-8m3 36-4 1
""")
add('feuerzeug','Taschenfeuerzeug',"""
s|copper|M15 31q-1-4 4-6l17-4 8 3 2 24q0 4-4 6l-16 5-8-4z
s|mint|M15 31l18-6 5 2 2 24-16 5-7-3z
s|teal|M15 28l18-6 10 1 1 6-21 7-8-4z
s|sage|M17 25q-1-4 2-8 4-4 8-1 4 4 1 9l-7 4z
l|ivory|M19 21l3 5m1-8 3 5
s|gold|M29 24l-1-7 8-4 6 3 2 7-5 4-7 1z
s|apricot|M32 17q-7-5-2-10 3-3 5-6 7 7 5 12-1 6-8 4z
s|ivory|M35 14q-1-3 2-5 2 5-2 5z
s|paper|M21 39l10-3 2 8-12 4z
l|teal|M24 42l5-2
f|snow|M17 35l2 13m22-15 1 6
f|umber|M38 18v2m3-2v2
""")
add('g_klasse','Geländewagen',"""
s|deep|M4 28l5-2 4 2v12l-7 1-3-3z
s|sage|M7 25l2-8 24-5 13 4 1 12 7 5 4 1 2 9-5 6-30 4-18-6z
s|mint|M8 23l24-4 6 12 10 1-1 14-21 5-16-5z
s|mint|M9 17l23-6 15 3-11 7-28 5-2-3z
s|teal|M12 25l9-1 1 8-11 1zm12-2 8-1 4 9-11 1z
s|glass|M35 21l8-5 3 11-8 4z
s|glass|M12 26l6-1-7 6zm14-3 6-1-6 6z
s|sage|M37 33l10-6 9 5-9 5z
s|mint|M47 36l10-4 1 9-11 4z
s|ink|M12 42q3-4 7-2 5 2 5 8-1 6-6 7-6 1-8-5-1-4 2-8z
s|sage|M14 44q4-3 6 2 2 5-3 6-5 0-3-8z
s|ink|M37 39q3-4 8-2 4 2 4 8-1 7-7 7-6 0-7-6 0-4 2-7z
s|sage|M39 41q4-3 6 2 1 5-3 6-5-1-3-8z
s|gold|M49 36l4-1 1 4-5 1z
l|teal|M24 34l1 9m2-6 4-1m20 6 5-2
f|ivory|M9 18l21-4m-2 32 7-2m4-22 3-2
""")
