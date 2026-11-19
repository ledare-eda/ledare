"""A child's port left out of its instance."""

ports([inp("a"), out("b"), ground("vss")])
instance("XL", child("left"), a = "a", b = "b")
