"""Every block's first request goes to its message and back (lowering.proto,
ic/ledare/layout/routing/lowering/messages.py): each block's and variant's
layout that lowers, on each PDK that it has, stopped where it first asks
the lowering's first request, before any solve (lowering_requests.py): the
request goes to its message and back to an equal request, and back to the
same message, which holds each shape's source.
//ic/ledare/layout/routing/lowering:messages_test holds a request written by
hand and Ledare's picture fixtures to it, and its requests_test the
decisions and drawing requests that its solves give."""

from __future__ import annotations

import unittest

from ic.framework_tests.lowering_requests import LAYOUTS, first_request
from ic.ledare.layout.routing.lowering.messages import message_of, request_of_message


class LoweringMessagesTest(unittest.TestCase):
    def test_every_blocks_first_request_goes_both_ways(self) -> None:
        layouts = 0
        rows = 0
        for target in LAYOUTS:
            for pdk_name in target.pdks:
                request = first_request(target, pdk_name)
                with self.subTest(layout=target.parameters, pdk=pdk_name):
                    message = message_of(request)
                    back = request_of_message(message)
                    self.assertEqual(back, request)
                    self.assertEqual(message_of(back), message)
                layouts += 1
                rows += request.placed.native_rows is not None
        self.assertEqual(layouts, 51)
        self.assertGreater(rows, 0)


if __name__ == "__main__":
    unittest.main()
