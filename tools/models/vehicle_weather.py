"""E154: authored exterior-only snow eligibility, no runtime logic.
The suffix retains the E152 base paint-selection API. Resolve only on
triangles emitted by explicitly opted-in external construction calls.
Never pass legacy colors, glazing, interior or arbitrary trim to this helper.
"""
from dataclasses import dataclass
PAINT_PREFIX="Vehicle Exterior Paint "
FROST_SUFFIX=" / FrostTop"
FROST_MIN_NY=.25
def frost_material(base):
    assert isinstance(base,str) and base.startswith(PAINT_PREFIX) and not base.endswith(FROST_SUFFIX),base
    return base+FROST_SUFFIX
@dataclass(frozen=True)
class FrostCoat:
    base:str
    def __post_init__(self):
        frost_material(self.base)
    def resolve(self,normal):
        return frost_material(self.base) if normal[1]>FROST_MIN_NY else self.base
def frost_coat(base):
    return FrostCoat(base)
