"""Bake the Homebase cat's open-eyed sitting pose into the fieldbook mesh."""
from functools import cache


def _local(node):
    """glTF translation, quaternion, scale as a row-major affine transform."""
    x, y, z, w = node.get('rotation', (0, 0, 0, 1))
    sx, sy, sz = node.get('scale', (1, 1, 1))
    a, b, c = node.get('translation', (0, 0, 0))
    return (
        ((1-2*(y*y+z*z))*sx, 2*(x*y-z*w)*sy, 2*(x*z+y*w)*sz, a),
        (2*(x*y+z*w)*sx, (1-2*(x*x+z*z))*sy, 2*(y*z-x*w)*sz, b),
        (2*(x*z-y*w)*sx, 2*(y*z+x*w)*sy, (1-2*(x*x+y*y))*sz, c),
        (0, 0, 0, 1),
    )


def _compose(a, b):
    return tuple(tuple(sum(i*j for i, j in zip(row, col)) for col in zip(*b))
                 for row in a)


def _point(matrix, xyz):
    x, y, z = xyz
    return tuple(a*x + b*y + c*z + d for a, b, c, d in matrix[:3])


def pose(doc, read):
    """Use key zero of Sitzen. Both the facial attachments and fur follow the rig."""
    nodes = [dict(n) for n in doc['nodes']]
    clip = next(anim for anim in doc['animations'] if anim['name'] == 'Sitzen')
    for channel in clip['channels']:
        target = channel['target']
        sampler = clip['samplers'][channel['sampler']]
        nodes[target['node']][target['path']] = read(sampler['output'])[0]

    return skinner(nodes,doc,read,{})


def skinner(nodes,doc,read,overrides):
    """Apply each mesh's own joint palette, with optional world-space bone poses."""
    parent = {child: i for i, n in enumerate(nodes) for child in n.get('children', [])}

    @cache
    def world(i):
        if i in overrides:
            return overrides[i]
        local = _local(nodes[i])
        return _compose(world(parent[i]), local) if i in parent else local

    @cache
    def palette(index):
        skin = doc['skins'][index]
        # glTF stores inverse bind matrices by column.
        return [_compose(world(joint), tuple(ibm[i::4] for i in range(4)))
               for joint, ibm in zip(skin['joints'], read(skin['inverseBindMatrices']), strict=True)]
    accessor = cache(read)

    def transform(node_index, attributes, vertex_index, xyz):
        if 'skin' not in nodes[node_index]:
            return _point(world(node_index), xyz)
        joints = accessor(attributes['JOINTS_0'])[vertex_index]
        weights = accessor(attributes['WEIGHTS_0'])[vertex_index]
        position = [0., 0., 0.]
        for joint, weight in zip(joints, weights):
            if weight:
                for axis, coord in enumerate(_point(palette(nodes[node_index]['skin'])[int(joint)], xyz)):
                    position[axis] += weight * coord
        return tuple(position)

    return transform
