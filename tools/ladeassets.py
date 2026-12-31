"""Read the indexed, non-sparse LODs used by the loading miniature."""
from functools import cache
from pathlib import Path
import json
import struct
from ladespieler import player_pose, MOUNT
from ladepose import pose, _local, _point, _compose

ROOT = Path(__file__).resolve().parents[1]
COZY = ROOT / 'art/claude-cozy'


TOOL = ROOT/'assets/models/e226/flammenwerfer_lod2.glb'
HOST = ROOT/'assets/models/player/host_lod2.glb'


def anchors():
    raw = TOOL.read_bytes()
    size, = struct.unpack_from('<I', raw, 12)
    return {n['name']:n['translation'] for n in json.loads(raw[20:20+size])['nodes']
            if n['name'] in ('Grip_R','Grip_L','Nozzle')}


@cache
def parts(path):
    raw = path.read_bytes()
    size, = struct.unpack_from('<I', raw, 12)
    doc = json.loads(raw[20:20+size])
    binary = memoryview(raw)[28+size:]

    @cache
    def read(index):
        a = doc['accessors'][index]
        view = doc['bufferViews'][a['bufferView']]
        assert 'sparse' not in a and not a.get('normalized')
        offset = view.get('byteOffset', 0) + a.get('byteOffset', 0)
        width = dict(SCALAR=1, VEC2=2, VEC3=3, VEC4=4, MAT4=16)[a['type']]
        field = struct.Struct('<' + str(width) + {5121:'B',5123:'H',5125:'I',5126:'f'}[a['componentType']])
        stride = view.get('byteStride', field.size)
        return [field.unpack_from(binary, offset+i*stride) for i in range(a['count'])]

    nodes = doc['nodes']
    parent = {child:i for i,n in enumerate(nodes) for child in n.get('children', [])}
    rig = pose(doc, read) if path.name.startswith('katze_') else None

    if path == HOST:
        rig = player_pose(doc,read,anchors())

    @cache
    def matrix(i):
        assert 'matrix' not in nodes[i]
        m = _local(nodes[i])
        if i in parent:
            return _compose(matrix(parent[i]), m)
        return _compose(MOUNT,m) if path == TOOL else m

    def world(i, point, normal=False):
        m = matrix(i)
        if not normal:
            return _point(m, point)
        # Inverse transpose for orthogonal scaled axes.
        cols = list(zip(*m[:3]))[:3]
        values = [v/sum(x*x for x in col) for v,col in zip(point,cols)]
        return tuple(sum(a*b for a,b in zip(row,values)) for row in m[:3])

    result = []
    for i, node in enumerate(nodes):
        if 'mesh' not in node or node['name'].startswith(('Lid_', 'Kaminfeuer', 'Lampe_innen', 'Rauch_')):
            continue
        for primitive in doc['meshes'][node['mesh']]['primitives']:
            assert primitive.get('mode',4) == 4
            attr = primitive['attributes']
            mat = doc['materials'][primitive['material']]
            pbr = mat['pbrMetallicRoughness']
            tint = mat.get('extras',{}).get('farbe_linear', pbr.get('baseColorFactor',[1]*4))
            colors = read(attr['COLOR_0']) if 'COLOR_0' in attr else None
            points = read(attr['POSITION'])
            positions = [rig(i,attr,j,p) if rig else world(i,p) for j,p in enumerate(points)]
            indices = [v for v, in read(primitive['indices'])]
            normals = None if rig else [world(i,n,True) for n in read(attr['NORMAL'])]
            rgb = [tuple(tint[k]*(colors[j][k] if colors else 1) for k in range(3))
                   for j in range(len(points))]
            result.append((positions,normals,rgb,indices))
    return result
