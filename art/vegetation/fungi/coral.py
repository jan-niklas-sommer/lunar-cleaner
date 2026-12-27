"""One smooth, watertight coral fungus from a union of tapered branch fields."""
import math

# Connected central root, four rising stems and offset forks.  Endpoints include
# a thickened terminal bud; each fork shares a parent center, not a floating cap.
PATHS=[
 ((-.015,.035,0,.115),(-.035,.16,.01,.095),(-.075,.31,.015,.065),(-.10,.47,.03,.044),(-.105,.535,.035,.057)),
 ((-.075,.31,.015,.065),(-.18,.365,.035,.047),(-.205,.43,.045,.055)),
 ((-.035,.16,.01,.095),(.11,.245,-.02,.067),(.16,.405,-.04,.045),(.15,.465,-.045,.056)),
 ((.11,.245,-.02,.067),(.24,.305,-.04,.042),(.285,.36,-.045,.052)),
 ((-.015,.035,0,.115),(-.035,.135,-.11,.076),(-.06,.22,-.18,.05),(-.065,.285,-.19,.06)),
 ((-.035,.135,-.11,.076),(.05,.20,-.26,.043),(.085,.26,-.285,.053)),
 ((-.035,.16,.01,.095),(.03,.16,.15,.057),(.05,.23,.22,.043),(.055,.285,.23,.054)),
 ((.03,.16,.15,.057),(-.095,.19,.23,.043),(-.125,.235,.25,.053)),
]
# Marching tetrahedra on a conforming six-tet subdivision of each cube.
CORNERS=((0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1))
TETS=((0,5,1,6),(0,1,2,6),(0,2,3,6),(0,3,7,6),(0,7,4,6),(0,4,5,6))


def coral_body(lod, Body, linear, dot, sub, cross):
    body=Body('coral_connected_colony')
    # Coarsening retains branch graph and bulb thickness, only sampling changes.
    step=[.040,.054,.062][lod]
    lo=(-.36,-.065,-.39);hi=(.40,.64,.36)
    dims=tuple(math.ceil((b-a)/step)+1 for a,b in zip(lo,hi));nx,ny,nz=dims
    segments=[]
    for path in PATHS:
        for a,b in zip(path,path[1:]):
            v=tuple(b[i]-a[i] for i in range(3));segments.append((a,v,1/dot(v,v),b[3]-a[3]))
    def field(p):
        d=1e6
        for a,v,inv,dr in segments:
            dx=p[0]-a[0];dy=p[1]-a[1];dz=p[2]-a[2]
            t=max(0.,min(1.,(dx*v[0]+dy*v[1]+dz*v[2])*inv));q=math.sqrt((dx-t*v[0])**2+(dy-t*v[1])**2+(dz-t*v[2])**2)-a[3]-t*dr
            # Compact polynomial smooth union; wider root junctions appear grown,
            # not intersecting cylinders. Every field value describes one solid.
            k=.026;h=max(k-abs(d-q),0.)/k;d=min(d,q)-h*h*k*.25
        return max(d,-p[1]-.017)
    points=[];vals=[]
    for z in range(nz):
        for y in range(ny):
            for x in range(nx):
                p=tuple(lo[i]+step*q for i,q in enumerate((x,y,z)));points.append(p);vals.append(field(p))
    def index(x,y,z):return (z*ny+y)*nx+x
    assert all(vals[index(x,y,z)]>0 for z in range(nz) for y in range(ny) for x in range(nx) if x in (0,nx-1) or y in (0,ny-1) or z in (0,nz-1)), 'implicit surface intersects volume boundary'
    edge_vertices={};body.smooth_normals=[]
    def vertex(i,j):
        key=tuple(sorted((i,j)))
        if key in edge_vertices:return edge_vertices[key]
        a,b=points[i],points[j];t=max(.025,min(.975,vals[i]/(vals[i]-vals[j])));p=tuple(x+t*(y-x) for x,y in zip(a,b));x,y,z=p
        # Palette transitions along organically variable growth tips, not extra shells.
        t=max(0,min(1,(y-.065)/.39));u=.5+.5*math.sin(5.2*x-5.7*z+.7)
        base=(151,137,111);ochre=(221,180,119);plum=(187,157,191);teal=(145,187,172)
        mix=max(0,min(1,(z+.17)/.23));cool=tuple((1-mix)*a+mix*b for a,b in zip(teal,plum));tip=tuple((1-u)*a+u*b for a,b in zip(cool,ochre))
        tone=.96+.035*math.sin(43*x+17*z+9*y)+.018*math.cos(25*z-13*y)
        c=linear(tuple(max(0,min(255,((1-t)*a+t*b)*tone)) for a,b in zip(base,tip)))
        idx=body.add_ring([p],[tuple(c)+(1.,)])[0]
        eps=.002;g=tuple(field(tuple(v+(eps if n==axis else 0) for n,v in enumerate(p)))-field(tuple(v-(eps if n==axis else 0) for n,v in enumerate(p))) for axis in range(3));body.smooth_normals.append(g)
        edge_vertices[key]=idx;return idx
    def tri(a,b,c,orient):
        p,q,r=(body.v[i] for i in (a,b,c))
        if dot(cross(sub(q,p),sub(r,p)),orient)<0:b,c=c,b
        body.tri(a,b,c,'coral_vertex_color')
    for z in range(nz-1):
        for y in range(ny-1):
            for x in range(nx-1):
                ids=[index(x+dx,y+dy,z+dz) for dx,dy,dz in CORNERS]
                if all(vals[i]>0 for i in ids) or all(vals[i]<0 for i in ids):continue
                for tet in TETS:
                    ins=[ids[k] for k in tet if vals[ids[k]]<0];out=[ids[k] for k in tet if vals[ids[k]]>=0]
                    if not ins or not out:continue
                    orient=sub(points[out[0]],points[ins[0]])
                    if len(ins)==1:tri(*(vertex(ins[0],j) for j in out),orient)
                    elif len(out)==1:tri(*(vertex(i,out[0]) for i in ins),orient)
                    else:
                        a,b=ins;c,d=out;p,q,r,s=vertex(a,c),vertex(a,d),vertex(b,d),vertex(b,c)
                        tri(p,q,r,orient);tri(p,r,s,orient)
    return body
