"""The schematic that the specimen's diagram, folded_cascode_cut.stk, draws:
the folded cascode's own generator, unchanged, so that the specimen is drawn
over the block's circuit, its pairs and its matched groups among it, at the
block's parameters (README.md)."""

from blocks.folded_cascode.folded_cascode import folded_cascode

# The block's generator, under the name that the specimen's `generator`
# names.
folded_cascode_cut = folded_cascode
