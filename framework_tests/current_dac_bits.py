"""The schematic that the specimen's script, current_dac_bits.stk.star,
draws: the current DAC's own generator, unchanged, at the block's
parameters with `bits` set to five over them (BUILD.bazel), so that the
specimen is drawn over the circuit that the block's schematic makes of
five bits, its sources' precise group among it."""

from blocks.current_dac.current_dac import current_dac

# The block's generator, under the name that the specimen's `generator`
# names.
current_dac_bits = current_dac
