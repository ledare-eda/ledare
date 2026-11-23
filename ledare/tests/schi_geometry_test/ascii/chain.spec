spec(
    no_dc_state = "a reference ASCII fixture, which simulates nothing",
    no_activity = "a reference ASCII fixture, which simulates nothing",
    tests = {
        "stage_parameters": test(
            expect = [at_least(p().stage.input.multiplier, 1, label = "multiplier")],
            doc = "The chain carries its child stage's input transistor multiplier.",
        ),
    },
)
