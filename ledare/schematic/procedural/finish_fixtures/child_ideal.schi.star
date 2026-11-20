"""A testbench placed in a module, as no child of the build's is."""

ports([inout("a"), inout("b")])

instance("XB", child("testbench"), a = "a", b = "b")
