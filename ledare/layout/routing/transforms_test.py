"""The sides that a reflection or a turn takes a side to (transforms.py's
`transformed_side`), as the boundaries' counterparts read them."""

import unittest

from ledare.layout.routing.transforms import transformed_side


class TransformsTest(unittest.TestCase):
    def test_a_reflection_turns_the_sides_that_it_reflects(self) -> None:
        self.assertEqual(transformed_side("left", "mirror_x"), "right")
        self.assertEqual(transformed_side("left", "mirror_y"), "left")
        self.assertEqual(transformed_side("top", "mirror_y"), "bottom")
        self.assertEqual(transformed_side("top", "half_turn"), "bottom")


if __name__ == "__main__":
    unittest.main()
