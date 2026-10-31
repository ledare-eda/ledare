"""Tests of what the checks that read the electromigration check's pool
beside it measure from (pool.py's `Given`)."""

from __future__ import annotations

import dataclasses
import unittest

from ic.ledare.layout.signoff.pool import Given


class GivenTest(unittest.TestCase):
    def test_no_field_has_a_default(self) -> None:
        """What makes both that make a `Given`, a check's command line and a
        sweep, give every field: ty refuses a call that leaves out a field
        without a default."""
        for found in dataclasses.fields(Given):
            with self.subTest(field=found.name):
                self.assertIs(found.default, dataclasses.MISSING)
                self.assertIs(found.default_factory, dataclasses.MISSING)


if __name__ == "__main__":
    unittest.main()
