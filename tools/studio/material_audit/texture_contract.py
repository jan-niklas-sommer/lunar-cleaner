"""Cozy texture contract shared by the local and spherical preview audits."""
from functools import lru_cache
from pathlib import Path, PurePosixPath
import posixpath
import re
import struct
import sys
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parents[3]
# Some Windows checkouts already use most of MAX_PATH before the deeply
# nested LOD filename. Keep the extended prefix on disk paths only, never on
# the portable runtime names or the GLB source names written into the audit.
if sys.platform == "win32" and not str(ROOT).startswith("\\\\?\\"):
    path = str(ROOT)
    ROOT = Path("\\\\?\\UNC\\" + path[2:] if path.startswith("\\\\") else "\\\\?\\" + path)
sys.path.insert(0, str(ROOT / 'tools'))
import forest_preview_assets as stage

TEXTURES = 'forest/claude/texturen/'
STONE = ('stein_basecolor.png', 'stein_normal.png', 'stein_orm.png')
USAGES = {'basecolor': 'Color', 'emissive': 'Color', 'normal': 'Normal', 'orm': 'Orm'}
ROLES = (
    ('C', 'baseColorTexture', ('basecolor',)),
    ('N', 'normalTexture', ('normal',)),
    ('AO', 'occlusionTexture', ('orm',)),
    ('MR', 'metallicRoughnessTexture', ('orm',)),
    ('E', 'emissiveTexture', ('emissive', 'basecolor')),
)


@lru_cache(maxsize=None)
def png_size(source):
    with (ROOT / source).open('rb') as f:
        header = f.read(24)
    if len(header) != 24 or not header.startswith(b'\x89PNG\r\n\x1a\n\0\0\0\rIHDR'):
        raise ValueError(f'Bad PNG header: {source}')
    w, h = struct.unpack_from('>II', header, 16)
    if w != h or w not in (512, 1024):
        raise ValueError(f'No mip preparation: {source} {w}x{h}')
    return w


def bindings(doc, material, source, files):
    """Resolve the actual GLB slots, not the filename recorded in an old TSV."""
    pbr = material.get('pbrMetallicRoughness', {})
    for role, key, accepted in ROLES:
        info = (pbr if role in ('C', 'MR') else material).get(key)
        if info is None:
            continue
        if info.get('texCoord', 0) != 0:
            raise ValueError(f'Additional UV channel: {source}')
        index = info['index']
        if not 0 <= index < len(doc['textures']):
            raise ValueError(f'Bad texture index: {source}')
        image = doc['textures'][index]['source']
        if not 0 <= image < len(doc['images']):
            raise ValueError(f'Bad image index: {source}')
        uri = unquote(doc['images'][image]['uri'])
        target = posixpath.normpath(posixpath.join(posixpath.dirname(source), uri))
        if target not in files:
            raise ValueError(f'Missing dependency: {source} {target}')
        path = stage.runtime_path(target)
        suffix = PurePosixPath(path).stem.rsplit('_', 1)[-1]
        if (posixpath.dirname(path) + '/' != TEXTURES or not path.endswith('.png')
                or suffix not in accepted):
            raise ValueError(f'Wrong {role} map: {source} {target}')
        yield role, path, png_size(target), USAGES[suffix]


def stone_maps():
    """Both previews request stone even on a route with no visible stair."""
    return {TEXTURES + name: (png_size('art/claude-cozy/texturen/' + name),
                              USAGES[Path(name).stem.rsplit('_', 1)[1]])
            for name in STONE}


def records(log, tag, pattern):
    """Reject malformed records including split lines instead of silently skipping them."""
    for line in log.splitlines():
        if line.startswith(tag):
            match = re.fullmatch(pattern, line.strip())
            if not match:
                raise ValueError(f'Malformed {tag} record: {line[:160]}')
            yield match.groups()


def check_errors(log):
    if re.search(r'(?im)\b(?:ERROR|FATAL|panicked at|failed to load)\b', log):
        raise ValueError('Native run reports an error')
    if not log.endswith('\n'):
        raise ValueError('Unterminated native log')


def check_maps(log, expected):
    """PREPARED follows the renderer's eligibility check including the exact GPU format."""
    prepared = set()
    for path, levels, width, usage in records(
            log, 'PREPARED', r'PREPARED (\S+) (\d+) (\d+) (Color|Normal|Orm)'):
        path = path.replace('\\', '/')
        if path not in expected:
            raise ValueError(f'Unrequested preparation: {path}')
        side, kind = expected[path]
        if (int(width), int(levels), usage) != (side, side.bit_length(), kind):
            raise ValueError(f'Wrong mip chain or colorspace: {path}')
        prepared.add(path)  # Identical uploads may recur after a stream reload.
    if expected.keys() - prepared:
        raise ValueError(f'Missing prepared maps: {sorted(expected.keys() - prepared)}')
    for path, fmt, width, levels in records(log, 'MAP ', r'MAP (\S+) (\S+) (\d+) (\d+)'):
        path = path.replace('\\', '/')
        if not path.startswith(TEXTURES):
            continue  # Sprite sheets are not Cozy PBR assets.
        if path not in expected:
            raise ValueError(f'Unknown resident map: {path}')
        side, kind = expected[path]
        texture_format = 'Rgba8UnormSrgb' if kind == 'Color' else 'Rgba8Unorm'
        if (fmt, int(width), int(levels)) != (texture_format, side, side.bit_length()):
            raise ValueError(f'Wrong resident descriptor: {path}')
    return len(prepared)
