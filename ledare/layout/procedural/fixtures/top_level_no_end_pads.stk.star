"""`no_end_pads` at the top level, which runs in `layout()`."""

no_end_pads(at = None, why = "none")

def layout():
    place_rows([rail("ground", "vss")])
