"""Parameter cases for physical coverage, beyond the qualified nominal sizes."""

from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams

# name, total input width in nm, length in nm, fingers, output multiplier.
CASES = (
    ("base", 4000, 1000, 2, 2),
    ("width3p6", 3600, 1000, 2, 2),
    ("width4p4", 4400, 1000, 2, 2),
    ("length0p9", 4000, 900, 2, 2),
    ("length1p1", 4000, 1100, 2, 2),
    ("fingers1", 4000, 1000, 1, 2),
    ("fingers3", 3600, 1000, 3, 2),
    ("fingers4", 4000, 1000, 4, 2),
    ("ratio1", 4000, 1000, 2, 1),
    ("ratio3", 4000, 1000, 2, 3),
    ("ratio4", 4000, 1000, 2, 4),
)


def params(width: int, length: int, fingers: int, ratio: int) -> CurrentMirrorParams:
    p = CurrentMirrorParams(fingers=fingers, ratio=ratio)
    p.w.nm = width
    p.l.nm = length
    return p
