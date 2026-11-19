"""A pin of a port that the child lacks."""

ports([inp("a"), out("b"), ground("vss")])
instance("XL", child("left"), a = "a", b = "b", vss = "vss", topp = "a")
