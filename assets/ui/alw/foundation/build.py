"""E345/E351: reproducible, original enamel / frost / warm-paper UI materials.
Authoring source, not a game dependency. Python 3 + Pillow + NumPy only.
The master panel silhouette uses hand-positioned arcs, ink bevel, glaze,
soft pigment, edge frost, warm copper seam and functional non-text glyphs.
72 small 2x PNGs; entire center is a subtle continuous material, not labels.
"""
from pathlib import Path
import math, json, hashlib
import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageFilter
HERE=Path(__file__).resolve().parent
PROJECT=HERE.parents[3]
assert (PROJECT / 'art/branding/a-little-warmer-logo-v1.png').is_file(), PROJECT
PAL={k:v for k,v in [
    ('ink','#18383F'),('surface','#194852'),('card','#285C65'),('edge','#12323B'),
    ('cream','#FFF1D6'),('muted','#BCD9D8'),('ice','#99D5E7'),('warm','#F8B85A'),
    ('copper','#CC6539'),('success','#B5E5B1'),('error','#FFB5A1')]}
STATES=("normal","hover","focus","pressed","selected","disabled","error","success")
FAMILIES={
    'button-primary':((240,128),'warm','honey'),
    'button-secondary':((192,104),'card','enamel'),
    'card':((288,192),'card','enamel'),
    'dialog':((288,192),'cream','paper'),
    'field':((192,104),'surface','enamel'),
    'tab':((192,104),'cream','paper'),
    'track':((192,80),'edge','enamel'),
    'thumb':((96,96),'warm','honey'),
    'checkbox':((96,96),'surface','enamel'),
}
S=2
INSET=24
INSETS={'button-primary':40, 'card':48,'dialog':48}
def rgb(v): return tuple(int(v[i:i+2],16) for i in [1,3,5])
def color(k): return rgb(PAL[k])
def mix(a,b,x): return tuple(int(round(u+(v-u)*x)) for u,v in zip(a,b))
def shade(a,x): return tuple(max(0,min(255,int(round(v+x)))) for v in a)
def rounded(sz, box, radius):
    w,h=sz; m=Image.new("L",(w*S,h*S),0)
    d=ImageDraw.Draw(m); d.rounded_rectangle(tuple(round(i*S) for i in box),radius=round(radius*S),fill=255)
    return m
def paint(im, mask, col):
    layer=Image.new('RGBA',im.size,(*col,255));layer.putalpha(mask); im.alpha_composite(layer)
def field(sz,fill,mode,seed,pressed):
    w,h=sz[0]*S,sz[1]*S
    rng=np.random.default_rng(seed)
    n=Image.fromarray(np.uint8(rng.integers(30,220,(7,11))),'L').resize((w,h),Image.Resampling.BICUBIC)
    coarse=np.asarray(n,dtype=float)/255.-.5
    grain=rng.normal(0.,1.15 if mode=='paper' else .7,(h,w))
    xx,yy=np.meshgrid(np.linspace(0,1,w),np.linspace(0,1,h))
    # Restrained value changes. This glaze is intentionally broad at the
    # centre, so a nine-sliced large surface does not stretch a motif.
    if mode=='honey':
        lo=mix(fill,color('copper'),.26);hi=mix(fill,color('cream'),.39)
    elif mode=='paper':
        lo=mix(fill,color('warm'),.14);hi=mix(fill,(255,255,255),.20)
    else:
        lo=shade(fill,-6);hi=shade(fill,10)
    q=np.clip((1.-yy)*.91+.045,0,1)
    if pressed:q=q*.65+.12
    noise=coarse*4.5+grain+1.6*np.cos(yy*math.pi*5)*np.sin(xx*math.pi*3)
    ar=np.array(lo)[None,None,:]+q[:,:,None]*(np.array(hi)-np.array(lo))[None,None,:]+noise[:,:,None]
    return Image.fromarray(np.uint8(np.clip(ar,0,255)),'RGB')
def line(d,xy,fill,width):
    d.line([(round(x*S),round(y*S)) for x,y in xy],fill=(*fill,255),width=max(1,round(width*S)),joint="curve")
def polygon(d,xy,fill): d.polygon([(round(x*S),round(y*S)) for x,y in xy],fill=(*fill,255))
def ellipse(d,box,fill,outline=None,width=1):
    d.ellipse(tuple(round(x*S) for x in box),fill=(*fill,255),outline=(*outline,255) if outline else None,width=max(1,round(width*S)))
def rr(d,box,r,fill):
    d.rounded_rectangle(tuple(round(x*S)for x in box),radius=round(r*S),fill=(*fill,255))
def arc(d,box,start,end,fill,width=1):
    d.arc(tuple(round(x*S) for x in box),start,end,fill=(*fill,255),width=max(1,round(width*S)))
def flake_mark(d,cx,cy,r,ink):
    # Same six-pronged family mark as art/handkit.py, reduced for small size.
    for i in range(6):
        a=math.pi/6+i*math.pi/3; x,y=math.cos(a),math.sin(a)
        line(d,[(cx,cy),(cx+x*r,cy+y*r)],ink, max(1.0,r*.19))
        for sign in (-1,1):
            t=a+sign*math.pi/4
            line(d,[(cx+x*r*.56,cy+y*r*.56),(cx+x*r*.56+math.cos(t)*r*.35,cy+y*r*.56+math.sin(t)*r*.35)],ink,max(.8,r*.13))
def sculpted(sz,box,r,variant=0):
    # Hand-authored asymmetric corner curves. All deviations from the
    # straight stretchable edges lie inside the respective source patch.
    w,h=sz; x,y,X,Y=box
    r=min(r,(X-x)*.47,(Y-y)*.47)
    pts=[(x+r,y)]
    def L(p):pts.append(p)
    def Q(control,p):
        a=pts[-1]
        for j in range(1,13):
            t=j/12; u=1-t; pts.append((u*u*a[0]+2*u*t*control[0]+t*t*p[0],u*u*a[1]+2*u*t*control[1]+t*t*p[1]))
    L((X-r*.87,y));Q((X-r*.35,y-1),(X-r*.15,y+r*.25))
    Q((X+1,y+r*.53),(X,y+r*.95)); L((X,Y-r))
    Q((X+1,Y-r*.48),(X-r*.22,Y-r*.20))
    Q((X-r*.4,Y+1),(X-r*.92,Y));L((x+r*1.03,Y))
    Q((x+r*.48,Y+1),(x+r*.19,Y-r*.20))
    Q((x-1,Y-r*.43),(x,Y-r*.97)); L((x,y+r*.95))
    Q((x-1,y+r*.43),(x+r*.18,y+r*.22));Q((x+r*.53,y+1),(x+r,y))
    m=Image.new('L',(w*S,h*S)); ImageDraw.Draw(m).polygon([(round(a*S),round(b*S))for a,b in pts],fill=255)
    return m
def mask_glaze(im,mask,lo,hi,seed,wood=False):
    w,h=im.size
    rng=np.random.default_rng(seed)
    xx,yy=np.meshgrid(np.linspace(0,1,w),np.linspace(0,1,h))
    # Broad hand-painted value flow and quiet fine pigment. Wood grain is
    # confined to the rim; long stretches reproduce a continuous rail.
    n=Image.fromarray(np.uint8(rng.integers(30,225,(11,16))),'L').resize((w,h),Image.Resampling.BICUBIC)
    coarse=np.asarray(n,dtype=float)/255-.5
    t=np.clip(.92-yy*.82+.10*np.sin(xx*2*math.pi)+coarse*.06,0,1)
    if wood:
        brush=4*np.sin(yy*math.pi*19+1.3*np.sin(xx*math.pi*3))+1.8*np.sin(yy*math.pi*39+xx*3.1)
    else:brush=1.1*np.sin(yy*math.pi*7)*np.sin(xx*math.pi*4)
    q=np.array(lo)[None,None,:]+t[:,:,None]*(np.array(hi)-np.array(lo))[None,None,:]
    q+=(coarse*7+brush+rng.normal(0.,.85,(h,w)))[:,:,None]
    lay=Image.fromarray(np.uint8(np.clip(q,0,255)),'RGB').convert('RGBA');lay.putalpha(mask);im.alpha_composite(lay)
def frost_corner(d,x,y,scale=1.):
    def P(points):return [(x+a*scale,y+b*scale) for a,b in points]
    def poly(pts,c):polygon(d,P(pts),c)
    # Snow rounding the carved upper-left rim, hand-designed silhouette,
    # shaded ice core with small facets, cream snow bridge and curved drip.
    poly([(0,23),(2,13),(9,6),(19,1),(29,0),(39,4),(43,7),(39,11),(31,12),(30,17),(25,16),(21,21),(19,29),(15,28),(14,20),(9,21),(5,30),(1,29)],(53,114,135))
    poly([(1,23),(4,12),(11,6),(20,2),(31,1),(39,4),(42,7),(39,9),(31,11),(28,15),(24,15),(20,20),(16,28),(14,22),(11,19),(8,21),(5,28),(2,28)],color('ice'))
    poly([(2,19),(6,11),(13,6),(22,3),(30,2),(38,5),(40,7),(32,8),(26,10),(21,12),(15,11),(11,15),(8,20),(5,20)],color('cream'))
    poly([(6,23),(12,17),(15,19),(13,24),(9,25)],(121,188,207))
    poly([(17,20),(23,15),(22,21),(19,25)],(219,242,242))
    line(d,P([(5,13),(11,8),(17,5),(25,4)]), (255,250,231),1.8*scale)
    line(d,P([(6,26),(8,22),(12,20)]), (219,242,242),1.2*scale)
def amber_corner(d,x,y,scale=1.):
    def P(points):return [(x+a*scale,y+b*scale) for a,b in points]
    def poly(points,c):polygon(d,P(points),c)
    # A glint of warm copper and tiny melt droplet nested into the trim,
    # explicitly drawn rather than a gradient stamped in the corner.
    poly([(0,27),(11,30),(23,26),(31,20),(34,11),(35,3),(31,1),(28,8),(24,13),(18,15),(14,20),(8,21)],(138,64,33))
    poly([(1,25),(11,28),(22,24),(29,18),(33,10),(34,3),(31,2),(28,9),(23,14),(18,17),(14,21),(7,22)],(232,137,57))
    poly([(9,25),(18,23),(27,17),(30,10),(31,5),(30,9),(24,13),(19,18)],color('warm'))
    line(d,P([(12,26),(21,23),(28,17),(31,10)]),color('cream'),1.4*scale)
    # Single sculpted melt bead below the inner rim, not a notification.
    poly([(20,12),(23,7),(24,3),(28,9),(29,15),(27,19),(23,20),(20,18)],(155,209,221))
    poly([(22,12),(24,7),(26,11),(27,16),(25,18),(23,17)],(243,249,228))
def hero(family,state,seed):
    size,base,mode=FAMILIES[family];w,h=size;im=Image.new('RGBA',(w*S,h*S))
    disabled=state=='disabled';pressed=state=='pressed';lift=5 if pressed else 0
    is_light=family in ('button-primary','dialog')
    radius=31 if family=='button-primary' else 39
    # The frame is physically layered like warm painted tooling in our
    # vehicles, corner carved; each layer has a distinct continuous rail.
    paint(im,sculpted(size,(4,15,w-5,h-2),radius),mix(color('edge'),(83,40,26),.65))
    paint(im,sculpted(size,(2,2+lift,w-3,h-10+lift),radius),color('edge'))
    if disabled:
        lo=(28,55,62);hi=(62,90,93)
    elif family=='button-primary':
        lo=(128,54,30);hi=(245,149,58)
    else:
        lo=(94,48,30);hi=(196,117,64)
    rim=sculpted(size,(7,7+lift,w-8,h-13+lift),radius-5)
    mask_glaze(im,rim,lo,hi,seed,wood=family!='button-primary')
    # A second thin cream/ice inlay defines depth and imparts the cool/warm
    # colour cue; state receives an iconic shape and thicker border below.
    inlay= (47,83,86) if disabled else (122,184,192) if family=='card' else (255,211,130) if family=='button-primary' else (244,208,156)
    if state=='focus':inlay=color('cream') if family=='card' else color('ink')
    if state=='selected':inlay=color('ice')
    if state=='error':inlay=color('error')
    if state=='success':inlay=color('success')
    paint(im,sculpted(size,(15,14+lift,w-16,h-19+lift),radius-12),mix(inlay,color('ink'),.36))
    paint(im,sculpted(size,(17,16+lift,w-18,h-21+lift),radius-14),inlay)
    inner=sculpted(size,(21,19+lift,w-22,h-25+lift),radius-18)
    fill=color(base)
    if disabled:lo,hi=color('edge'),shade(color('edge'),7)
    elif family=='button-primary':lo=(227,154,62);hi=(255,214,129)
    elif family=='dialog':lo=(244,215,166);hi=(255,245,219)
    else:lo=(28,72,80);hi=(49,96,103)
    if state=='hover' and not disabled:lo=mix(lo,color('cream'),.035);hi=mix(hi,color('cream'),.04)
    if pressed:lo=shade(lo,-13);hi=shade(hi,-13)
    mask_glaze(im,inner,lo,hi,seed+7)
    d=ImageDraw.Draw(im)
    rib= mix(hi,color('cream'),.38) if is_light else mix(hi,color('ice'),.38)
    rim_line=mix(inlay,color('cream'),.44)
    line(d,[(radius+3,17+lift),(w-radius-5,17+lift)],rim_line,2.1)
    line(d,[(radius+4,h-23+lift),(w-radius-5,h-23+lift)],mix(inlay,color('ink'),.38),2.2)
    line(d,[(radius+3,20+lift),(w-radius-6,20+lift)],rib,1.8)
    line(d,[(radius+1,h-7),(w-radius-5,h-7)],mix((106,51,33),color('copper'),.45),2.3)
    if not disabled:
        frost_corner(d,3,3+lift,0.82 if family=='button-primary' else 1.)
        amber_corner(d,w-37 if family=='button-primary' else w-47,h-41+lift if family=='button-primary' else h-47+lift,.79 if family=='button-primary' else 1.)
        # Tiny carved marking on the left rail and brass rivet at the
        # lower corner. Safe inside 24/20 logical px caps.
        if family in ('card','dialog'):
            ellipse(d,(8,h-29+lift,21,h-16+lift),color('edge'))
            ellipse(d,(10,h-28+lift,20,h-18+lift),(203,142,67),(255,220,136),.9)
            line(d,[(12,h-23+lift),(17,h-23+lift)],(89,52,36),1.6)
            # Pale brush edge in the top-right and shallow wood groove.
            line(d,[(w-36,10+lift),(w-26,12+lift),(w-20,16+lift),(w-17,21+lift)],mix(inlay,color('cream'),.35),1.5)
            line(d,[(w-8,h-51+lift),(w-8,h-33+lift),(w-13,h-23+lift)],(92,54,40),1.3)
    if state in ('selected','error','success'):
        x=w-19;y=16+lift;r=12
        ellipse(d,(x-r-2,y-r-2,x+r+2,y+r+2),color('edge'))
        ellipse(d,(x-r,y-r,x+r,y+r),color('ice' if state=='selected' else state))
        if state=='error':
            line(d,[(x,y-6),(x,y+1)],color('ink'),3)
            ellipse(d,(x-1.6,y+4,x+1.6,y+7),color('ink'))
        else:line(d,[(x-7,y),(x-2,y+5),(x+8,y-7)],color('ink'),3)
    if disabled:
        for i in range(3): line(d,[(w-32+i*5,10),(w-26+i*5,16)],color('muted'),1.5)
    return im.resize(size,Image.Resampling.LANCZOS)
def render(family,state,seed):
    if family in INSETS:return hero(family,state,seed)
    size,base,mode=FAMILIES[family];w,h=size
    im=Image.new('RGBA',(w*S,h*S))
    disabled=state=='disabled'; pressed=state=='pressed'; is_light=mode!='enamel'; dy=2 if pressed else 0
    # Fixed corner geometry, preserving 24source px slice. No sticker art
    # intrudes into the middle (text/content is supplied by the actual game).
    silhouette=(2,2+dy,w-3,h-10+dy)
    shadow=rounded(size,(2,11,w-3,h-2),22)
    shadow_col=mix(color('edge'),color('copper'),.45) if is_light and not disabled else shade(color('edge'),-6)
    paint(im,shadow,shadow_col)
    outer=rounded(size,silhouette,22)
    paint(im,outer,color('edge'))
    if disabled:bevel=shade(color('card'),-10)
    elif is_light:bevel=color('copper') if mode=='honey' else mix(color('warm'),color('copper'),.45)
    else:bevel=mix(color('ice'),color('card'),.45)
    # Pressed/disabled surfaces keep their material family and contour.
    if state=='error':bevel=color('error')
    if state=='success':bevel=color('success')
    if state=='selected':bevel=color('ice')
    if state=='focus':bevel=color('cream') if not is_light else color('ink')
    paint(im,rounded(size,(6,6+dy,w-7,h-13+dy),18),bevel)
    paint(im,rounded(size,(8,8+dy,w-9,h-16+dy),16),mix(bevel,color('cream'),.35 if not disabled else .1))
    lip=rounded(size,(12,11+dy,w-13,h-19+dy),13)
    if disabled:fill=color('edge');mode='enamel'
    elif state=='hover':fill=mix(color(base),color('cream') if is_light else color('ice'),.10)
    elif pressed:fill=shade(color(base),-14 if is_light else -19)
    else:fill=color(base)
    layer=field(size,fill,mode,seed,pressed).convert('RGBA');layer.putalpha(lip);im.alpha_composite(layer)
    d=ImageDraw.Draw(im)
    # Hand-shaped bevel highlight + short glaze stroke. Long sides remain
    # homogeneous and are safe to stretch. Seams are deliberate, not noise.
    hi=mix(fill,color('cream'),.45 if is_light else .31)
    low=mix(fill,color('ink'),.37 if is_light else .24)
    if disabled:hi=mix(fill,color('muted'),.24);low=shade(fill,-5)
    line(d,[(23,12+dy),(w-24,12+dy)],hi,2.1)
    line(d,[(23,h-19+dy),(w-24,h-19+dy)],low,1.7)
    line(d,[(23,h-5),(w-24,h-5)],mix(shadow_col,color('copper'),.25),1.6)
    arc(d,(12,11+dy,37,36+dy),185,270,hi,2.1)
    arc(d,(w-38,h-44+dy,w-13,h-19+dy),0,90,low,1.8)
    if not disabled:
        line(d,[(12,21+dy),(16,16+dy),(20,13+dy),(23,13+dy)],hi,1.8)
        # Sculpted frost replacing a bland corner outline, paired with a
        # warm enamel seam. All details remain in their corner patch.
        if family in ('button-secondary','card','field','checkbox','button-primary'):
            ice_shadow=mix(color('ice'),color('card'),.43)
            polygon(d,[(4,19+dy),(7,10+dy),(13,6+dy),(21,4+dy),(23,6+dy),(22,12+dy),(17,12+dy),(15,17+dy),(10,17+dy),(8,21+dy)],ice_shadow)
            polygon(d,[(5,17+dy),(8,9+dy),(14,5+dy),(21,4+dy),(23,6+dy),(22,9+dy),(16,9+dy),(14,13+dy),(9,14+dy),(8,18+dy)],color('ice'))
            line(d,[(7,13+dy),(11,8+dy),(16,6+dy),(21,6+dy)],color('cream'),1.8)
            # Faceted lower ice edge; no random illustration pasted over text.
            polygon(d,[(10,15+dy),(15,10+dy),(14,16+dy)],mix(color('ice'),color('cream'),.45))
            if family in ('card','field'):
                ellipse(d,(w-22,h-23+dy,w-13,h-14+dy),color('edge'))
                ellipse(d,(w-21,h-22+dy,w-14,h-15+dy),mix(color('warm'),color('copper'),.35),color('cream'),1.0)
                line(d,[(w-19,h-19+dy),(w-16,h-19+dy)],color('ink'),1.0)
        elif family in ('dialog','tab','thumb'):
            ellipse(d,(w-22,h-24+dy,w-14,h-16+dy),color('copper'))
            ellipse(d,(w-21,h-24+dy,w-15,h-18+dy),mix(color('warm'),color('cream'),.52),color('copper'),.85)
            line(d,[(w-20,h-23+dy),(w-17,h-23+dy)],color('cream'),1.1)
    # Function has a unique contour / glyph even for monochrome. Focus is
    # additionally a separate always-present ring when actual focus demands.
    if state=='focus':
        ring=(color('cream') if not is_light else color('ink'))
        for x in (11,w-11):
            a=1 if x<22 else -1
            line(d,[(x,7),(x+a*8,7),(x+a*12,11)],ring,1.8)
            line(d,[(x,h-12),(x+a*8,h-12),(x+a*12,h-16)],ring,1.8)
    elif state=='selected':
        ellipse(d,(w-23,4,w-2,25),color('edge'))
        ellipse(d,(w-21,6,w-4,23),color('ice'))
        line(d,[(w-18,13),(w-14,18),(w-7,9)],color('ink'),2.6)
    elif state=='error':
        ellipse(d,(w-23,4,w-2,25),color('edge'))
        ellipse(d,(w-21,6,w-4,23),color('error'))
        line(d,[(w-13,9),(w-13,15)],color('ink'),2.5)
        ellipse(d,(w-14.5,17,w-11.5,20),color('ink'))
    elif state=='success':
        ellipse(d,(w-23,4,w-2,25),color('edge'))
        ellipse(d,(w-21,6,w-4,23),color('success'))
        line(d,[(w-18,13),(w-14,18),(w-7,9)],color('ink'),2.6)
    elif disabled:
        # Distinct blind-tactile hatch across the outer corner only. Runtime
        # still displays the real unavailable reason/lock label.
        for off in (0,4,8):
            line(d,[(w-22+off,8),(w-19+off,11)],color('muted'),1)
    if family=='checkbox' and state in ('selected','success'):
        # The checkbox has a real, high-contrast check. No hollow unmarked
        # "green dot" state, and the control remains a square target.
        line(d,[(w*.28,h*.48),(w*.43,h*.64),(w*.72,h*.33)],color('cream'),6)
    if family=='thumb':
        # Grip ribs indicate the component by form, not a new icon/symbol.
        for x in (w*.39,w*.50,w*.61):
            line(d,[(x-1,h*.35),(x-1,h*.58)],mix(fill,color('ink'),.42),2.1)
            line(d,[(x+1,h*.35),(x+1,h*.58)],hi,1)
    return im.resize(size,Image.Resampling.LANCZOS)
def brand_seal():
    size=(144,144);w,h=size;im=Image.new('RGBA',(w*S,h*S));d=ImageDraw.Draw(im)
    ellipse(d,(8,13,136,140),color('edge'))
    ellipse(d,(5,3,139,137),(75,43,29),color('edge'),3.0)
    ellipse(d,(10,8,134,132),(204,128,63),color('cream'),1.8)
    ellipse(d,(17,15,127,125),color('edge'))
    mask=Image.new('L',im.size);ImageDraw.Draw(mask).ellipse((22*S,20*S,122*S,120*S),fill=255)
    mask_glaze(im,mask,(223,198,150),(255,246,218),882)
    d=ImageDraw.Draw(im)
    # Exact reference silhouette projection from art/handkit.py::flake:
    # arm length .115, width .024; branch origin .068, length .045,
    # width .018, outward 45-degree fork. Tiny extrusion is visual only.
    def mark(cx,cy,c):
        fac=360
        for i in range(6):
            t=math.pi/6+i*math.pi/3
            def bar(ox,oy,a,length,half):
                D=(math.cos(a),math.sin(a)); T=(-D[1],D[0])
                polygon(d,[(cx+fac*(ox+D[0]*h+T[0]*v),cy+fac*(oy+D[1]*h+T[1]*v)) for h,v in ((0,-half),(length,-half),(length,half),(0,half))],c)
            bar(0,0,t,.115,.012)
            for e in(-1,1):bar(.068*math.cos(t),.068*math.sin(t),t+e*math.pi/4,.045,.009)
    mark(73,73,(113,52,36));mark(72,70,(200,85,58))
    arc(d,(11,8,134,132),200,290,(255,239,191),2.3)
    frost_corner(d,8,5,.65)
    amber_corner(d,108,102,.64)
    return im.resize(size,Image.Resampling.LANCZOS)
def focus_ring():
    size=(192,104);w,h=size;im=Image.new('RGBA',(w*S,h*S));d=ImageDraw.Draw(im)
    for box,rad,col,width in [((1,1,w-2,h-2),19,color('edge'),3.0),((4,4,w-5,h-5),16,color('cream'),2.0)]:
        d.rounded_rectangle(tuple(round(x*S)for x in box),radius=round(rad*S),outline=(*col,255),width=round(width*S))
    return im.resize(size,Image.Resampling.LANCZOS)
def save(im,path):
    im.save(path,optimize=False,compress_level=7)
def nine(im,target,inset=INSET,out_inset=12):
    if min(target)<=2*out_inset:
        return im.resize(target,Image.Resampling.LANCZOS)
    w,h=im.size;x,y=target
    result=Image.new('RGBA',target)
    xs=[0,inset,w-inset,w];ys=[0,inset,h-inset,h];tx=[0,out_inset,x-out_inset,x];ty=[0,out_inset,y-out_inset,y]
    for j in range(3):
        for i in range(3):
            piece=im.crop((xs[i],ys[j],xs[i+1],ys[j+1]))
            piece=piece.resize((tx[i+1]-tx[i],ty[j+1]-ty[j]),Image.Resampling.LANCZOS)
            result.paste(piece,(tx[i],ty[j]))
    return result
def font(name,size):return ImageFont.truetype(str(PROJECT/'assets/fonts'/f'FiraSans-{name}.ttf'),size)
def text_fit(d,xy,text,maxw,size,fill,bold=False):
    while size>9:
        face=font('Bold' if bold else 'Regular',size)
        if d.textlength(text,font=face)<=maxw:break
        size-=1
    d.text(xy,text,font=face,fill=fill)
def component(canvas,name,state,box,old_asset=None,old=False):
    x,y,w,h=box
    if old and old_asset:
        im=Image.open(PROJECT/'assets/studio/cozy/menus'/old_asset).convert('RGBA')
        if min(im.size)>48:im=nine(im,(w,h),inset=min(20,min(im.size)//3),out_inset=10)
        else:im=im.resize((w,h),Image.Resampling.LANCZOS)
    else:
        inset=INSETS.get(name,24)
        im=nine(Image.open(HERE/f'{name}-{state}.png').convert('RGBA'),(w,h),inset=inset,out_inset=min(inset//2,(min(w,h)-2)//2))
    canvas.alpha_composite(im,(x,y))
def draw_proofs():
    # State contact sheet at useful UI scale. Genuine 1x raster source
    # preview; not a native Bevy/Lunex screenshot.
    atlas=Image.new('RGBA',(1640,900),color('edge'));d=ImageDraw.Draw(atlas)
    d.text((24,16),'A LITTLE WARMER / SHARED MATERIALS',font=font('Bold',26),fill=PAL['cream'])
    d.text((24,50),'Authoring preview · 1x layout · material-specific 24 / 40 / 48px nine-slice · no gameplay data',font=font('Regular',16),fill=PAL['muted'])
    for j,s in enumerate(STATES):
        d.text((206+j*176,86),s.upper(),font=font('Bold',16),fill=PAL['muted'])
    for i,k in enumerate(FAMILIES):
        y=114+i*84
        text_fit(d,(22,y+21),k,178,17,PAL['cream'],True)
        for j,s in enumerate(STATES):
            x=200+j*176;w=154;h=62
            if k in ('thumb','checkbox'):x+=44;w=62
            elif k=='track':h=38;ypos=y+12
            else:ypos=y
            if k!='track':ypos=y
            component(atlas,k,s,(x,ypos,w,h))
            if k in ('button-primary','button-secondary','field','tab','card','dialog'):
                ink=PAL['muted'] if s=='disabled' else (PAL['ink'] if k in ('button-primary','dialog','tab') else PAL['cream'])
                d.text((x+18,ypos+19),'Warm up',font=font('Bold' if 'button' in k else 'Regular',16),fill=ink)
    atlas.convert('RGB').save(HERE/'proof-states.jpg',quality=92,subsampling=0)
    # Use original existing authoring assets in the 'before' column and
    # identical content in both columns: no output is claimed native.
    sheet=Image.new('RGBA',(1300,1408),color('edge'));d=ImageDraw.Draw(sheet)
    logo=Image.open(HERE/'logo.png').convert('RGBA');logo.thumbnail((560,170),Image.Resampling.LANCZOS);sheet.alpha_composite(logo,(20,8))
    d.text((650,26),'COMMON COMPONENTS / E345',font=font('Bold',27),fill=PAL['cream'])
    d.text((650,64),'Static reconstruction with actual legacy art',font=font('Regular',19),fill=PAL['muted'])
    d.text((650,91),'Same sample labels and content on both sides',font=font('Regular',17),fill=PAL['muted'])
    d.text((30,174),'BEFORE · existing art',font=font('Bold',22),fill=PAL['cream'])
    d.text((670,174),'AFTER · A Little Warmer',font=font('Bold',22),fill=PAL['cream'])
    examples=[('01 / Menu','Resume expedition','dialog','fieldbook.png'),
        ('02 / HUD','Thawed area  18.4 m²','card','fieldbook.png'),('03 / Shop','Lighter • €125','card','fieldbook.png'),
        ('04 / Dialog','Return to the cabin?','dialog','fieldbook.png'),
        ('05 / Icon','Heat · selected','button-secondary','button-rest.png')]
    for i,(tag,label,family,old_art) in enumerate(examples):
        y=215+i*225
        for x,old in [(24,True),(665,False)]:
            panel=(x,y,605,196)
            component(sheet,family,'normal',panel,old_art,old)
            dark=old or family in ('button-primary','dialog')
            ink=PAL['ink'] if dark else PAL['cream']
            xp= x+22 if old else x+35
            d.text((xp,y+24),tag,font=font('Bold',16),fill=ink)
            d.text((xp,y+52),label,font=font('Bold',24),fill=ink)
            if i==0:
                if not old:
                    seal=Image.open(HERE/'brand-seal.png').convert('RGBA');seal.thumbnail((72,72),Image.Resampling.LANCZOS);sheet.alpha_composite(seal,(x+502,y+19))
                for offset,btn_label,kind,old_path in [(0,'Continue','button-primary','button-primary.png'),(260,'Settings','button-secondary','button-rest.png')]:
                    component(sheet,kind,'normal',(x+18+offset,y+99,246,61),old_path,old)
                    btn_ink=PAL['ink'] if old or kind=='button-primary' else PAL['cream']
                    d.text((x+34+offset,y+118),btn_label,font=font('Bold',17),fill=btn_ink)
            elif i==1:
                component(sheet,'track','normal',(x+24,y+105,548,31),'button-rest.png',old)
                component(sheet,'button-primary','normal',(x+24,y+105,240,31),'button-primary.png',old)
                d.text((x+26,y+143),'Next equipment in reach',font=font('Regular',17),fill=ink)
            elif i==2:
                p=PROJECT/'assets/ui/catalog/feuerzeug.png'
                if p.is_file():
                    ico=Image.open(p).convert('RGBA');ico.thumbnail((94,94),Image.Resampling.LANCZOS);sheet.alpha_composite(ico,(x+494,y+12))
                component(sheet,'button-primary','normal',(x+24,y+103,265,54),'button-primary.png',old)
                d.text((x+43,y+120),'Buy',font=font('Bold',17),fill=PAL['ink'])
            elif i==3:
                component(sheet,'button-secondary','normal',(x+24,y+101,250,57),'button-rest.png',old)
                component(sheet,'button-primary','normal',(x+283,y+101,250,57),'button-primary.png',old)
                d.text((x+46,y+119),'Stay',font=font('Bold',18),fill=PAL['ink'] if old else PAL['cream'])
                d.text((x+306,y+119),'Return',font=font('Bold',18),fill=PAL['ink'])
            else:
                p=PROJECT/'assets/studio/cozy/icons/status/raster/ice-crystal-96.png'
                for j,state in enumerate(('normal','selected','disabled')):
                    component(sheet,'checkbox',state,(x+22+j*90,y+99,68,68),'button-rest.png',old)
                    if p.is_file() and j==0:
                        ico=Image.open(p).convert('RGBA');ico.thumbnail((42,42),Image.Resampling.LANCZOS);sheet.alpha_composite(ico,(x+35,y+112))
                d.text((x+325,y+117),'On / locked',font=font('Regular',17),fill=ink)
    sheet.convert('RGB').save(HERE/'proof-comparison.jpg',quality=92,subsampling=0)
    # A tiny-use review: actual 120/180px logo and compact controls at
    # their minimum readable authored dimensions, no downscaled text baked.
    small=Image.new('RGBA',(620,220),color('edge'));ds=ImageDraw.Draw(small)
    ds.text((15,10),'SMALL SIZE / native logical pixels',font=font('Bold',18),fill=PAL['cream'])
    for xx,width in ((16,120),(160,180)):
        l=Image.open(HERE/'logo.png').convert('RGBA');l.thumbnail((width,100),Image.Resampling.LANCZOS);small.alpha_composite(l,(xx,35))
    for j,k in enumerate(('button-primary','button-secondary')):
        xx=15+j*175;component(small,k,'normal',(xx,142,163,48))
        ds.text((xx+18,158),'Continue',font=font('Bold',16),fill=PAL['ink'] if j==0 else PAL['cream'])
    component(small,'checkbox','selected',(393,142,48,48));component(small,'checkbox','disabled',(456,142,48,48))
    component(small,'thumb','focus',(527,142,48,48))
    small.convert('RGB').save(HERE/'proof-small.jpg',quality=93,subsampling=0)
def main():
    assets=[]
    for i,k in enumerate(FAMILIES):
        for j,s in enumerate(STATES):
            p=HERE/f'{k}-{s}.png';save(render(k,s,1838+i*31+j),p)
            with Image.open(p)as im:
                assert im.mode=='RGBA' and im.getpixel((0,0))[3]==0
                assets.append({'file':p.name,'size':im.size,'insets':[INSETS.get(k,24)]*4,'scale':0.5,'sha256':hashlib.sha256(p.read_bytes()).hexdigest()})
    save(focus_ring(),HERE/'focus-ring.png');save(brand_seal(),HERE/'brand-seal.png')
    draw_proofs()
    extras=[]
    for name in ('focus-ring.png','brand-seal.png','logo.png'):
        p=HERE/name
        with Image.open(p)as im:extras.append({'file':name,'size':im.size,'sha256':hashlib.sha256(p.read_bytes()).hexdigest()})
    (HERE/'manifest.json').write_text(json.dumps({'palette':PAL,'assets':assets,'runtime_extra':extras,'source':'build.py','licenses':'LICENSE.md'},indent=2)+'\n',encoding='utf-8')
    print(f'{len(assets)} materials + focus ring, runtime bytes:',sum(p.stat().st_size for p in HERE.glob('*.png')))
if __name__=='__main__':main()
