#!/usr/bin/env python3
"""Lunex original fictional decorative pack. Visual coordinates only.
Reference: game's insulated player suit and winter touring backpacks:
upright load close to back, broad padding, abstract light pods.
No functional propulsion mechanism or technical specifications.
"""
from model_art import Model, ROOT, quat
m = Model("Jetpack")
m.node("Back_Mount")
m.box("Padded back cradle", (0,0,.035), (.34,.46,.085), "rubber", b=.033)
m.box("Surrounding carrier", (0,0,.086), (.42,.49,.13), "slate", b=.045)
m.box("Insulated expedition cover", (0,.025,.165), (.34,.43,.12), "ivory", b=.038)
m.box("Teal equipment badge", (0,.135,.228), (.23,.085,.025), "teal", b=.012)
m.box("Recessed status window", (0,-.045,.225), (.17,.10,.018), "visor", b=.014)
for i in [-1,0,1]:
    m.box("Frost status insert", (i*.048,-.045,.235), (.036,.045,.009), "cyan", b=.004)
m.box("Lower impact pad", (0,-.20,.12), (.36,.084,.17), "rubber", b=.025)
m.box("Upper padded handle", (0,.265,.12), (.23,.07,.095), "slate", b=.025)
for side,tag in [(1,"R"),(-1,"L")]:
    x=side*.16
    m.box("Shoulder webbing upper "+tag, (x,.21,-.019), (.067,.12,.136), "rubber", b=.02, rot=quat((1,0,0),-.20))
    m.box("Lower webbing "+tag, (x,-.185,-.018), (.066,.119,.13), "rubber", b=.019)
    m.box("Webbing clasp "+tag, (x,.193,.054), (.081,.059,.030), "steel", b=.010)
    m.box("Side cushioning "+tag, (side*.226,.016,.105), (.10,.30,.15), "rubber", b=.030)
    m.box("Decorative side shoulder "+tag, (side*.265,.024,.153), (.13,.145,.12), "slate", b=.033)
    # This pivot is for the game's colored decorative light pod only.
    pivot=m.node("Joint_Nozzle_"+tag,(side*.29,-.06,.20))
    m.ell("Art pod "+tag,(0,-.019,0),(.096,.132,.095),"teal",pivot,n=18,m=9)
    m.box("Protective face "+tag,(0,-.03,.076),(.133,.157,.052),"ivory",pivot,b=.025)
    m.box("Safety accent "+tag,(0,.034,.105),(.081,.036,.014),"amber",pivot,b=.009)
    m.tube("Solid luminous end cap "+tag,(0,-.119,0),(0,-.152,0),.075,"slate",pivot,segments=20)
    m.tube("Decorative light lens "+tag,(0,-.153,0),(0,-.167,0),.062,"cyan",pivot,segments=20)
    m.node("Nozzle_"+tag,(0,-.171,0),pivot)
    m.node("Effect_"+tag,(0,-.171,0),pivot)
m.export("jetpack","jetpack")

# CPU inspection (not a Bevy or gameplay acceptance capture).
m.preview(ROOT/'jetpack'/'jetpack_overview.png',(1.7,1.1,2.4))
m.preview(ROOT/'jetpack'/'jetpack_detail.png',(-1.6,.68,2.5),zoom=1.10)
