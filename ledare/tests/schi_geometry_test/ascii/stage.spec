spec(
    no_dc_state = "a reference ASCII fixture, which simulates nothing",
    no_activity = "a reference ASCII fixture, which simulates nothing",
    tests = {
        "transistor": test(
            expect = [at_least(schematic().mosfets["M1"].multiplier, 1, label = "multiplier")],
            doc = "The stage's transistor M1 is present in the compiled schematic.",
        ),
    },
)
