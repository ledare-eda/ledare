"""Every block's routing graph goes to its message and back (graph.proto,
ic/ledare/layout/routing/graph_messages.py): each block's and variant's
layout that lowers, on each PDK that it has, stopped where it first asks
the lowering's first request, before any solve (lowering_requests.py): its
graph, as the request holds it, goes to its message and back to an equal
graph, its labels too, and back to the same message.
//ic/ledare/layout/routing:graph_messages_test holds Ledare's own graphs and
picture fixtures to it."""

from __future__ import annotations

import unittest

from ic.framework_tests.lowering_requests import LAYOUTS, first_request
from ic.ledare.layout.routing.graph_messages import graph_of_message, message_of


class GraphMessagesTest(unittest.TestCase):
    def test_every_blocks_graph_goes_both_ways(self) -> None:
        count = 0
        for target in LAYOUTS:
            for pdk_name in target.pdks:
                with self.subTest(layout=target.parameters, pdk=pdk_name):
                    graph = first_request(target, pdk_name).graph
                    message = message_of(graph)
                    back = graph_of_message(message)
                    self.assertEqual(back, graph)
                    self.assertEqual(repr(back), repr(graph))
                    self.assertEqual(message_of(back), message)
                    count += 1
        self.assertEqual(count, 51)


if __name__ == "__main__":
    unittest.main()
