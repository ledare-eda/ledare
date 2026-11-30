# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Use an imported protobuf's transitive stub."""

from third_party.python.typecheck_test import envelope_pb2


def envelope() -> envelope_pb2.Envelope:
    result = envelope_pb2.Envelope()

    result.message.text = "typed"
    return result
