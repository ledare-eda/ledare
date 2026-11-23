"""A row of cells in a frame beside another, which the rows' placement
places in one frame alone, as it places a diagram's."""

def layout():
    left = frame("left", [cells("comparator", "XC")])
    right = frame("right", [cells("arrays", "XP | XN", mirrored = ["XP"])])
    place_rows([left, right], align = "top")
