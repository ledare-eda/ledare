"""Every block's statements go to their messages and back (statements.proto,
ic/ledare/layout/statements_messages.py): each block's and variant's layout
that lowers, on each PDK that it has, stopped where it first asks the
lowering's first request, before any solve (lowering_requests.py): each of
the statements that the request holds goes to its message and back to an
equal statement of its class, and back to the same message.
//ic/ledare/layout:statements_messages_test holds every kind and Ledare's
picture fixtures to it."""

from __future__ import annotations

import unittest

from ic.framework_tests.lowering_requests import LAYOUTS, first_request
from ic.ledare.layout.statements_messages import message_of, statement_of_message


class StatementsMessagesTest(unittest.TestCase):
    def test_every_blocks_statements_go_both_ways(self) -> None:
        layouts = 0
        kinds: set[type] = set()
        for target in LAYOUTS:
            for pdk_name in target.pdks:
                stated = first_request(target, pdk_name).stated
                for statement in stated:
                    with self.subTest(
                        layout=target.parameters, pdk=pdk_name, statement=statement
                    ):
                        message = message_of(statement)
                        back = statement_of_message(message)
                        self.assertEqual(back, statement)
                        self.assertIs(type(back), type(statement))
                        self.assertEqual(message_of(back), message)
                    kinds.add(type(statement))
                layouts += 1
        self.assertEqual(layouts, 51)
        self.assertTrue(kinds)


if __name__ == "__main__":
    unittest.main()
