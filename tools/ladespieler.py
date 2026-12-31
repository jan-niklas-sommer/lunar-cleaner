"""Standing Host with both gloves attached to the original flame thrower."""
from math import cos, sin, sqrt, hypot
from ladepose import _local, _point, skinner

PITCH = -.96
MOUNT = _local(dict(translation=(.075, 1.315, -.309),
                    rotation=(sin(PITCH/2), 0, 0, cos(PITCH/2))))


def plus(a,b):
    return tuple(x+y for x,y in zip(a,b))


def times(a,k):
    return tuple(x*k for x in a)


def delta(a,b):
    return plus(a,times(b,-1))


def unit(v):
    return times(v,1/hypot(*v))


def point_bone(rest, target, origin):
    """Shortest rotation between the two bone directions."""
    a,b,c = unit(rest)
    x,y,z = unit(target)
    q = unit((b*z-c*y, c*x-a*z, a*y-b*x, 1+a*x+b*y+c*z))
    return _local(dict(translation=origin,rotation=q))


def player_pose(doc,read,anchors):
    # Wrist offsets, bind lengths and finger curl from figur/posen.py and models/grip.rs.
    nodes = doc['nodes']
    by_name = {n['name']:i for i,n in enumerate(nodes)}
    overrides = {by_name['Joint_Head']:_local(dict(translation=(0,1.47,0),
                     rotation=(sin(-.29),0,0,cos(-.29))))}
    for side,s,pad in [('R',1,(.039,-.062,.010)), ('L',-1,(-.039,-.056,-.008))]:
        shoulder = (s*.28,1.37,0)
        wrist_offset = (s*.070,-.047,.105)
        hand = plus(anchors['Grip_'+side],pad)
        wrist = _point(MOUNT,plus(hand,wrist_offset))
        lower = (s*.070,-.165,.032)
        upper_len = .31
        direction = delta(wrist,shoulder)
        distance = hypot(*direction)
        assert abs(upper_len-hypot(*lower)) < distance < upper_len+hypot(*lower), side
        n = unit(direction)
        pole = (s*1.6,.3,.2) if distance < .36 else (s,1.05,1.5)
        outward = unit(delta(pole,times(n,sum(x*y for x,y in zip(pole,n)))))
        along = (upper_len**2-hypot(*lower)**2+distance**2)/(2*distance)
        elbow = plus(plus(shoulder,times(n,along)),times(outward,sqrt(upper_len**2-along**2)))
        overrides[by_name['Joint_Shoulder_'+side]] = point_bone((0,-1,0),delta(elbow,shoulder),shoulder)
        forearm = point_bone(lower,delta(wrist,elbow),elbow)
        overrides[by_name['Joint_Elbow_'+side]] = forearm
        assert hypot(*delta(_point(forearm,lower),wrist)) < 1e-6
        h = by_name['Joint_Hand_'+side]
        overrides[h] = _local(dict(translation=_point(MOUNT,hand),
                                    rotation=(sin(PITCH/2),0,0,cos(PITCH/2))))
        stack = list(nodes[h]['children'])
        while stack:
            node = nodes[stack.pop()]
            stack.extend(node.get('children',[]))
            name = node['name']
            if name.startswith('Joint_Finger_') or name == 'Joint_Thumb':
                angle = 0 if name == 'Joint_Thumb' else s*.62*(.76 if name.endswith('_Tip') else 1)
                node['rotation'] = (0,sin(angle/2),0,cos(angle/2))
    return skinner(nodes,doc,read,overrides)
