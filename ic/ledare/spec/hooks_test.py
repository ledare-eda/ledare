"""The hooks that a spec declares: its block's DC states, `@operating_point`
on the methods that build them, or `no_operating_point="why"` in its class
statement, and the errors of a spec that answers neither way, both, or
with several states and not one typical, or that derives from another
spec, when its class is defined."""

from __future__ import annotations

import unittest

from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Netlist, inout
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import (
    Spec,
    dc_states,
    no_operating_point_reason,
    operating_point,
    typical_state,
)

_PDK = pdk_lib.load("gf180mcuD")


def _bench(name: str) -> Block:
    netlist = Netlist()
    netlist.net("a")
    return netlist.build(name, [inout("a")])


class _Dac(Spec[NoParameters, NoRequirements]):
    """Two states, the typical one first by its decorator, not its name."""

    @operating_point()
    def a_full_scale(self, condition: Condition) -> Block:
        return _bench(f"full_{condition.temperature_c:g}")

    @operating_point(typical=True)
    def midcode(self, condition: Condition) -> Block:
        return _bench(f"mid_{condition.temperature_c:g}")

    def operating_points(self, condition: Condition) -> Block:
        """A misnamed method, which declares nothing."""
        return _bench("misnamed")


class _Clocked(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a clocked comparator: no DC state carries its current",
):
    pass


class DeclaredTest(unittest.TestCase):
    def test_states_are_found_by_their_decorator_whatever_their_names(self) -> None:
        states = dc_states(_Dac)
        self.assertEqual(
            [(state.name, state.typical) for state in states],
            [("a_full_scale", False), ("midcode", True)],
        )
        typical = typical_state(_Dac)
        assert typical is not None
        self.assertEqual(typical.name, "midcode")
        self.assertIsNone(no_operating_point_reason(_Dac))
        instance = _Dac(_bench("dut"), _PDK, NoParameters())
        condition = Condition(_PDK, temperature_c=85)
        self.assertEqual(typical.testbench(instance, condition), _bench("mid_85"))
        self.assertEqual(states[0].testbench(instance, condition), _bench("full_85"))

    def test_a_lone_state_marked_typical_is_the_typical_one(self) -> None:
        class Lone(Spec[NoParameters, NoRequirements]):
            @operating_point(typical=True)
            def fed(self, condition: Condition) -> Block:
                return _bench("fed")

        typical = typical_state(Lone)
        assert typical is not None
        self.assertEqual((typical.name, typical.typical), ("fed", True))

    def test_a_refusal_has_no_states_and_keeps_its_reason(self) -> None:
        self.assertEqual(dc_states(_Clocked), ())
        self.assertIsNone(typical_state(_Clocked))
        self.assertEqual(
            no_operating_point_reason(_Clocked),
            "a clocked comparator: no DC state carries its current",
        )

    def test_the_base_class_answers_for_no_block(self) -> None:
        with self.assertRaisesRegex(TypeError, "Spec answers for no block"):
            dc_states(Spec)


class ErrorTest(unittest.TestCase):
    def test_a_spec_that_answers_neither_way_fails(self) -> None:
        with self.assertRaisesRegex(
            TypeError,
            r"Unanswered doesn't say whether its block has DC states.*"
            r"@operating_point\(\).*@operating_point\(typical=True\).*"
            r'no_operating_point="why it has none", class Unanswered\(Spec\[',
        ):

            class Unanswered(Spec[NoParameters, NoRequirements]):
                # Misnamed, as an override of the method that Spec had.
                def operating_point(self, condition: Condition) -> Block:
                    return _bench("misnamed")

    def test_a_spec_that_declares_and_refuses_fails(self) -> None:
        with self.assertRaisesRegex(
            TypeError,
            r"Both declares DC states \(fed\) and refuses them, "
            r"no_operating_point='none'",
        ):

            class Both(Spec[NoParameters, NoRequirements], no_operating_point="none"):
                @operating_point()
                def fed(self, condition: Condition) -> Block:
                    return _bench("fed")

    def test_several_states_and_none_typical_fail(self) -> None:
        with self.assertRaisesRegex(
            TypeError,
            r"Untypical declares 2 DC states, high, low, and none of them "
            r"typical: .*@operating_point\(typical=True\)",
        ):

            class Untypical(Spec[NoParameters, NoRequirements]):
                @operating_point()
                def low(self, condition: Condition) -> Block:
                    return _bench("low")

                @operating_point()
                def high(self, condition: Condition) -> Block:
                    return _bench("high")

    def test_a_lone_state_not_marked_typical_fails(self) -> None:
        # Nothing but the mark says where the symmetry test takes the drops.
        with self.assertRaisesRegex(
            TypeError,
            r"Unmarked declares 1 DC state, fed, and none of them typical: .*"
            r"@operating_point\(typical=True\), a lone state too",
        ):

            class Unmarked(Spec[NoParameters, NoRequirements]):
                @operating_point()
                def fed(self, condition: Condition) -> Block:
                    return _bench("fed")

    def test_two_typical_states_fail(self) -> None:
        with self.assertRaisesRegex(
            TypeError, r"Typical declares 2 typical DC states, high, low: one is"
        ):

            class Typical(Spec[NoParameters, NoRequirements]):
                @operating_point(typical=True)
                def low(self, condition: Condition) -> Block:
                    return _bench("low")

                @operating_point(typical=True)
                def high(self, condition: Condition) -> Block:
                    return _bench("high")

    def test_a_refusal_needs_a_reason(self) -> None:
        for reason in ("", "  "):
            with self.subTest(reason=reason):
                with self.assertRaisesRegex(
                    ValueError, "Reasonless: no_operating_point needs a reason"
                ):

                    class Reasonless(
                        Spec[NoParameters, NoRequirements], no_operating_point=reason
                    ):
                        pass

    def test_a_misspelt_keyword_fails(self) -> None:
        with self.assertRaisesRegex(
            TypeError, "unexpected keyword argument 'no_operating_pont'"
        ):

            class Misspelt(
                Spec[NoParameters, NoRequirements],
                no_operating_pont="why",  # ty: ignore[unknown-argument]
            ):
                pass


class DirectTest(unittest.TestCase):
    def test_a_spec_derived_from_another_spec_fails(self) -> None:
        """A spec derives from Spec directly, whether the spec that it
        would derive from declares states or refuses them, and whether or
        not it would add any."""
        with self.assertRaisesRegex(
            TypeError,
            r"Derived derives from _Dac, a spec: a spec derives from Spec "
            r"directly, .* state it in the block's requirements .* write a "
            "spec of its own",
        ):

            class Derived(_Dac):
                pass

        with self.assertRaisesRegex(TypeError, "Refusing derives from _Clocked"):

            class Refusing(_Clocked):
                pass

        with self.assertRaisesRegex(TypeError, "Adding derives from _Dac"):

            class Adding(_Dac):
                @operating_point(typical=True)
                def b_other(self, condition: Condition) -> Block:
                    return _bench("other")

    def test_a_state_declared_on_a_base_that_isnt_a_spec_fails(self) -> None:
        """A spec's hooks are its own: a state on a helper base is refused,
        whether the spec refuses, declares a state of its own, or declares
        none, rather than read or dropped."""

        class Shared:
            @operating_point(typical=True)
            def follower(self, condition: Condition) -> Block:
                return _bench("follower")

        expected = (
            r"{}'s base .*Shared declares a DC state, follower, with "
            r"@operating_point: a spec's hooks are its own, so declare the "
            r"state on {}, calling .*Shared.follower from it if needed"
        )
        with self.assertRaisesRegex(TypeError, expected.format("Refuses", "Refuses")):

            class Refuses(
                Shared, Spec[NoParameters, NoRequirements], no_operating_point="why"
            ):
                pass

        with self.assertRaisesRegex(TypeError, expected.format("Declares", "Declares")):

            class Declares(Shared, Spec[NoParameters, NoRequirements]):
                @operating_point(typical=True)
                def other(self, condition: Condition) -> Block:
                    return _bench("other")

        with self.assertRaisesRegex(TypeError, expected.format("Neither", "Neither")):

            class Neither(Shared, Spec[NoParameters, NoRequirements]):
                pass

    def test_a_spec_may_have_a_base_that_isnt_a_spec(self) -> None:
        class Helpers:
            def _named(self) -> str:
                return "helped"

        class Helped(
            Helpers,
            Spec[NoParameters, NoRequirements],
            no_operating_point="a fixture with a helper base",
        ):
            pass

        self.assertEqual(
            no_operating_point_reason(Helped), "a fixture with a helper base"
        )


if __name__ == "__main__":
    unittest.main()
