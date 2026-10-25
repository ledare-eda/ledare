"""What a use of the buffer requires of it on each process, the load that
it drives and its delay limit, as values of requirements: the buffer's
own, and its second stage's, `inverter_x3`, which drives the same load.

The buffer's BUILD file puts both into the buffer's `requirements`
(ledare_block) and into `inverter_x3`'s (ledare_variant), so that each
number is written once, and the stage can't keep a load that the buffer
no longer drives; a process that this lacks is a KeyError naming it:

    requirements = {pdk: BUFFER_USE[pdk] for pdk in _PDKS},

The requirement files hold the rest, the energy and the area, with their
reasons. It holds data only, as a .bzl file of blocks' values does: no
sizing logic (decisions/blocks.md, "A .bzl file of blocks' values holds
data and simple composition, never sizing logic").
"""

load("//ic/blocks:users.bzl", "USERS")

# Who may load it: the packages of //ic/blocks:users, which both take from
# users.bzl.
visibility(USERS)

# For each process, in the form of a requirements dict (a Capacitance, a
# Duration), with the fields' names of both the buffer's requirements
# (BufferRequirements) and the inverter's (InverterRequirements):
#
# load: the load of the delay test, 100 fF, larger than the inverter's
# 10 fF, as the buffer is for driving larger loads than an inverter
# (README.md). Its README describes no use, so it is the buffer's own.
#
# max_delay: the longest delay driving the load. The buffer's spec holds
# each of its rising and falling delays to it; inverter_x3's spec holds
# the average of its two edges, from a 20 ps input edge, to it
# (requirements/inverter_x3/). Its origin isn't recorded: it has been this
# since the buffer was added, as a constant of its spec. After layout, at
# the worst corner, the buffer takes 272 ps rising and 233 ps falling on
# sky130A, and 279 and 288 ps on gf180mcuD (README.md).
BUFFER_USE = {
    "gf180mcuD": {
        "load": {"farads": 100e-15},
        "max_delay": {"seconds": 500e-12},
    },
    "sky130A": {
        "load": {"farads": 100e-15},
        "max_delay": {"seconds": 400e-12},
    },
}
