spec(
    dc_states = {
        "held": dc_state(
            bench().held,
            typical = True,
            doc = "The resistor held at half the supply, as the tests measure it.",
        ),
    },
    no_activity = "a resistor held at DC",
    tests = {
        "current": test(
            conditions = corners("tt", "ss"),
            measures = {"current": bench().current},
            expect = [at_most(current.currents["VA"], r().max_current, label = "current")],
        ),
        "driven": test(
            conditions = corners("tt", "ss") * sweep("level", q("0.25 1"), q("0.75 1")),
            measures = {"current": bench().driven_current},
            expect = [
                at_least(
                    current.currents["VA"],
                    q("1e-09 A") * condition()["level"],
                    label = "driven",
                ),
            ],
            doc = """
                The current at a quarter and three quarters of the supply, an axis of the block's
                own.
            """,
        ),
        "flowing": test(
            measures = {"current": bench().current},
            expect = [at_least(current.currents["VA"], q("1e-09 A"), label = "flowing")],
        ),
    },
)
