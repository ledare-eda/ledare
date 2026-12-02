# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The configuration of the solver target, //ledare/sim/sessions:solve, which
names the pool's round whose sessions it solves (`which`), and the
transitions into it and out of it (ledare/spec/simulation.bzl)."""

load("//ledare:internal.bzl", "INTERNAL")

visibility(INTERNAL)

_WHICH = str(Label("//ledare/sim/sessions:which"))
_NONE = str(Label("//ledare/sim/sessions:none"))

def _reset_impl(_settings, _attr):
    return {_WHICH: _NONE}

# Into the build's configuration, as a target is entered that the solver
# target's configuration would otherwise analyse again in each round's
# configuration: a pool's round, so that it and what it reads, the kernel
# and Ledare's copies of the models among them, are analysed and built
# once, whether the pool's next round or the solver target asks for it;
# and what an aspect that follows every attribute, which reaches the solver
# target in each round's configuration, depends on itself, as
# dependency_test.bzl's inventory of judging libraries.
sessions_reset = transition(implementation = _reset_impl, inputs = [], outputs = [_WHICH])

def _to_round_impl(_settings, attr):
    return {_WHICH: str(attr.round)}

# Into the configuration that names a round, `round`, the solver target's.
to_round = transition(implementation = _to_round_impl, inputs = [], outputs = [_WHICH])
