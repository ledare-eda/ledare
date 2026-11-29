# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the `order(...)` statement constructor's validation (`statements.order`).
The lowering and `finish` checks for held, misspelled, and post-lowering stated
orders live in `//ledare/layout/draw:draw_stated_orders_test`."""

from __future__ import annotations

import unittest

from ledare.layout.errors import LayoutError
from ledare.layout.statements import order


class StatedOrdersTest(unittest.TestCase):
    def test_an_order_that_means_nothing_is_refused(self) -> None:
        for args, message in (
            (("vq", "vp", "beside"), "relate the two by"),
            (("vq", "vq", "below"), "names vq twice"),
            (("", "vp", "below"), "name two objects"),
        ):
            with (
                self.subTest(args=args),
                self.assertRaisesRegex(LayoutError, message),
            ):
                order(*args)


if __name__ == "__main__":
    unittest.main()
