# The spec of the signoff tests' loaded inverter in the format of benches
# and specs, for ledare/spec/data_spec_test.py: its typical DC state,
# `midway`, as LoadedSpec's (ledare/signoff/testing.py), a steered one, and
# an activity, steered too.

spec(
    dc_states = {
        "midway": dc_state("midway", typical = True),
        "high": dc_state(held(level = condition.vdd * 0.75), steered = "a"),
    },
    activities = {
        "rising": activity(
            held(level = condition.vdd),
            stop = q("20 ns"),
            step = q("10 ps"),
            period = q("10 ns"),
            steered = ["a"],
        ),
    },
    tests = {
        "supply": test(
            measures = {"supply": bench.supply},
            expect = [at_most(supply.currents["VDD"], q("1 A"), label = "supply")],
        ),
    },
)
