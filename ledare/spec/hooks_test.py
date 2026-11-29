# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The hooks that a spec declares: its block's DC states, `@operating_point`
on the methods that build them, or `no_operating_point="why"` in its class
statement, and its activities, `@activity`, or `no_activity="why"`, and
which of them hold an input above its mirror image (`steered=`), or why
its use doesn't (`no_steering="why"`); and the errors of a spec that
answers a question neither way or both, or with several states and not
one typical, or that derives from another spec, when its class is
defined."""

from __future__ import annotations

import unittest

from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, inout
from ledare.sim.simulator import Tran
from ledare.spec.conditions import Condition
from ledare.spec.spec import (
    Activity,
    Spec,
    activities,
    activity,
    dc_states,
    no_activity_reason,
    no_operating_point_reason,
    no_steering_reason,
    operating_point,
    typical_state,
)

_PDK = pdk_lib.load("gf180mcuD")


def _bench(name: str) -> Block:
    return Netlist().build(name, [inout("a", no_connect=True)])


# What the fixtures that don't switch say of it.
_STEADY = "a fixture: nothing in it switches"


def _activity(name: str, period_s: float = 1e-9, stop_s: float = 2e-9) -> Activity:
    return Activity(_bench(name), Tran(1e-12, stop_s), period_s)


class _Dac(Spec[NoParameters, NoRequirements], no_activity=_STEADY):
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
    """Two activities, by their decorator, not their names."""

    @activity
    def deciding_high(self, condition: Condition) -> Activity:
        return _activity(f"high_{condition.temperature_c:g}")

    @activity
    def a_deciding_low(self, condition: Condition) -> Activity:
        return _activity(f"low_{condition.temperature_c:g}")

    def activities(self, condition: Condition) -> Activity:
        """A misnamed method, which declares nothing."""
        return _activity("misnamed")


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
        class Lone(Spec[NoParameters, NoRequirements], no_activity=_STEADY):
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

    def test_activities_are_found_by_their_decorator_whatever_their_names(
        self,
    ) -> None:
        found = activities(_Clocked)
        self.assertEqual(
            [declared.name for declared in found], ["a_deciding_low", "deciding_high"]
        )
        self.assertIsNone(no_activity_reason(_Clocked))
        instance = _Clocked(_bench("dut"), _PDK, NoParameters())
        condition = Condition(_PDK, temperature_c=85)
        built = found[1].activity(instance, condition)
        self.assertEqual(built.testbench, _bench("high_85"))
        self.assertEqual((built.period_s, built.start_s), (1e-9, 1e-9))
        self.assertEqual(activities(_Dac), ())
        self.assertEqual(no_activity_reason(_Dac), _STEADY)

    def test_a_block_biased_and_switching_declares_both(self) -> None:
        """A charge pump is biased and switches hard: its spec declares a
        DC state and an activity, and neither refusal."""

        class Pump(Spec[NoParameters, NoRequirements]):
            @operating_point(typical=True)
            def held(self, condition: Condition) -> Block:
                return _bench("held")

            @activity
            def pumping(self, condition: Condition) -> Activity:
                return _activity("pumping")

        self.assertEqual([state.name for state in dc_states(Pump)], ["held"])
        self.assertEqual([found.name for found in activities(Pump)], ["pumping"])
        self.assertIsNone(no_operating_point_reason(Pump))
        self.assertIsNone(no_activity_reason(Pump))

    def test_an_activitys_period_is_its_transients_last(self) -> None:
        self.assertAlmostEqual(_activity("a", 1e-9, 3e-9).start_s, 2e-9)
        for period in (0, -1e-9, 3e-9):
            with self.subTest(period=period):
                with self.assertRaisesRegex(
                    ValueError, "is the last of its transient, which stops at 2e-09 s"
                ):
                    _activity("a", period, 2e-9)

    def test_an_activity_that_builds_something_else_fails(self) -> None:
        class Wrong(Spec[NoParameters, NoRequirements], no_operating_point="a fixture"):
            @activity
            def toggling(self, condition: Condition) -> Activity:
                return _bench("toggling")  # ty: ignore[invalid-return-type]

        (declared,) = activities(Wrong)
        with self.assertRaisesRegex(
            TypeError, r"Wrong.toggling, an @activity, returns a Block, not an Activity"
        ):
            declared.activity(
                Wrong(_bench("dut"), _PDK, NoParameters()), Condition(_PDK)
            )

    def test_the_base_class_answers_for_no_block(self) -> None:
        with self.assertRaisesRegex(TypeError, "Spec answers for no block"):
            dc_states(Spec)
        with self.assertRaisesRegex(TypeError, "Spec answers for no block"):
            activities(Spec)


class ErrorTest(unittest.TestCase):
    def test_a_spec_that_answers_neither_way_fails(self) -> None:
        with self.assertRaisesRegex(
            TypeError,
            r"Unanswered doesn't say whether its block has DC states.*"
            r"@operating_point\(\).*@operating_point\(typical=True\).*"
            r'no_operating_point="why it has none", class Unanswered\(Spec\[',
        ):

            class Unanswered(Spec[NoParameters, NoRequirements], no_activity=_STEADY):
                # Misnamed, as an override of the method that Spec had.
                def operating_point(self, condition: Condition) -> Block:
                    return _bench("misnamed")

    def test_a_spec_that_says_nothing_of_its_activity_fails(self) -> None:
        with self.assertRaisesRegex(
            TypeError,
            r"Unswitched doesn't say whether its block switches, which the "
            r"electromigration test reads: .*\(self, condition: Condition\) -> "
            r'Activity, with @activity .*no_activity="why it has none", class '
            r"Unswitched\(Spec\[",
        ):

            class Unswitched(
                Spec[NoParameters, NoRequirements], no_operating_point="x"
            ):
                pass

    def test_a_spec_that_answers_neither_question_names_both(self) -> None:
        with self.assertRaisesRegex(
            TypeError,
            r"Silent doesn't say whether its block has DC states, .*; .*Silent "
            r"doesn't say whether its block switches, ",
        ):

            class Silent(Spec[NoParameters, NoRequirements]):
                pass

    def test_a_spec_that_declares_and_refuses_fails(self) -> None:
        with self.assertRaisesRegex(
            TypeError,
            r"Both declares DC states \(fed\) and refuses them, "
            r"no_operating_point='none'",
        ):

            class Both(
                Spec[NoParameters, NoRequirements],
                no_operating_point="none",
                no_activity=_STEADY,
            ):
                @operating_point()
                def fed(self, condition: Condition) -> Block:
                    return _bench("fed")

    def test_a_spec_that_declares_and_refuses_activities_fails(self) -> None:
        with self.assertRaisesRegex(
            TypeError,
            r"Switching declares activities \(toggling\) and refuses them, "
            r"no_activity='steady': a block switches or it doesn't",
        ):

            class Switching(
                Spec[NoParameters, NoRequirements],
                no_operating_point="logic",
                no_activity="steady",
            ):
                @activity
                def toggling(self, condition: Condition) -> Activity:
                    return _activity("toggling")

    def test_several_states_and_none_typical_fail(self) -> None:
        with self.assertRaisesRegex(
            TypeError,
            r"Untypical declares 2 DC states, high, low, and none of them "
            r"typical: .*@operating_point\(typical=True\)",
        ):

            class Untypical(Spec[NoParameters, NoRequirements], no_activity=_STEADY):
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

            class Unmarked(Spec[NoParameters, NoRequirements], no_activity=_STEADY):
                @operating_point()
                def fed(self, condition: Condition) -> Block:
                    return _bench("fed")

    def test_two_typical_states_fail(self) -> None:
        with self.assertRaisesRegex(
            TypeError, r"Typical declares 2 typical DC states, high, low: one is"
        ):

            class Typical(Spec[NoParameters, NoRequirements], no_activity=_STEADY):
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
                        Spec[NoParameters, NoRequirements],
                        no_operating_point=reason,
                        no_activity=_STEADY,
                    ):
                        pass

                with self.assertRaisesRegex(
                    ValueError,
                    "Idle: no_activity needs a reason, why the block has no activity",
                ):

                    class Idle(
                        Spec[NoParameters, NoRequirements],
                        no_operating_point="x",
                        no_activity=reason,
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

        with self.assertRaisesRegex(
            TypeError, "unexpected keyword argument 'no_activities'"
        ):

            class Plural(
                Spec[NoParameters, NoRequirements],
                no_operating_point="why",
                no_activities="why",  # ty: ignore[unknown-argument]
            ):
                pass


class SteeredTest(unittest.TestCase):
    """The marks of the hooks that hold an input above its mirror image,
    and the refusal of a spec whose use holds none (the electromigration
    test checks them against the schematic's pairs;
    signoff/electromigration/check_test.py)."""

    def test_steered_hooks_keep_the_inputs_that_they_hold_high(self) -> None:
        class Stage(Spec[NoParameters, NoRequirements]):
            @operating_point(typical=True)
            def idle(self, condition: Condition) -> Block:
                return _bench("idle")

            @operating_point(steered="inp")
            def held_high(self, condition: Condition) -> Block:
                return _bench("held")

            @activity(steered=("inp", "inn"))
            def slewing(self, condition: Condition) -> Activity:
                return _activity("slewing")

            @activity
            def idling(self, condition: Condition) -> Activity:
                return _activity("idling")

        self.assertEqual(
            [(state.name, state.steered) for state in dc_states(Stage)],
            [("held_high", "inp"), ("idle", None)],
        )
        self.assertEqual(
            [(found.name, found.steered) for found in activities(Stage)],
            [("idling", ()), ("slewing", ("inp", "inn"))],
        )
        self.assertIsNone(no_steering_reason(Stage))
        self.assertIsNone(no_steering_reason(_Dac))

    def test_an_activity_marked_with_one_input_holds_it_alone(self) -> None:
        class Run(
            Spec[NoParameters, NoRequirements],
            no_operating_point="a fixture: clocked",
        ):
            @activity(steered="inp")
            def large(self, condition: Condition) -> Activity:
                return _activity("large")

        self.assertEqual([found.steered for found in activities(Run)], [("inp",)])

    def test_a_refusal_keeps_its_reason(self) -> None:
        class Follower(
            Spec[NoParameters, NoRequirements],
            no_activity=_STEADY,
            no_steering="a follower of a DC level: balanced",
        ):
            @operating_point(typical=True)
            def follower(self, condition: Condition) -> Block:
                return _bench("follower")

        self.assertEqual(
            no_steering_reason(Follower), "a follower of a DC level: balanced"
        )

    def test_marking_and_refusing_fails(self) -> None:
        with self.assertRaisesRegex(
            TypeError,
            r"Both marks hooks steered \(held, slewing\) and says that its use "
            r"holds no input apart, no_steering='balanced': its use holds an "
            "input above its mirror image or it doesn't",
        ):

            class Both(Spec[NoParameters, NoRequirements], no_steering="balanced"):
                @operating_point(typical=True)
                def balanced(self, condition: Condition) -> Block:
                    return _bench("balanced")

                @operating_point(steered="inp")
                def held(self, condition: Condition) -> Block:
                    return _bench("held")

                @activity(steered="inn")
                def slewing(self, condition: Condition) -> Activity:
                    return _activity("slewing")

    def test_a_refusal_needs_a_reason(self) -> None:
        with self.assertRaisesRegex(
            ValueError,
            "Blank: no_steering needs a reason, why the block's use holds no "
            "input above its mirror image",
        ):

            class Blank(
                Spec[NoParameters, NoRequirements],
                no_activity=_STEADY,
                no_steering=" ",
            ):
                @operating_point(typical=True)
                def idle(self, condition: Condition) -> Block:
                    return _bench("idle")

    def test_a_mark_names_each_input_once(self) -> None:
        with self.assertRaisesRegex(
            ValueError, "@operating_point\\(steered=...\\) names an input port, not ''"
        ):
            operating_point(steered="")
        with self.assertRaisesRegex(
            ValueError, "@activity\\(steered=\\('inp', 'inp'\\)\\) names an input twice"
        ):
            activity(steered=("inp", "inp"))
        with self.assertRaisesRegex(
            ValueError, "the typical state is where the block typically runs"
        ):
            operating_point(typical=True, steered="inp")
        with self.assertRaisesRegex(
            ValueError, "a DC state holds one input above its mirror image"
        ):
            operating_point(steered=("inp", "inn"))  # ty: ignore[invalid-argument-type]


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
                Shared,
                Spec[NoParameters, NoRequirements],
                no_operating_point="why",
                no_activity=_STEADY,
            ):
                pass

        with self.assertRaisesRegex(TypeError, expected.format("Declares", "Declares")):

            class Declares(
                Shared, Spec[NoParameters, NoRequirements], no_activity=_STEADY
            ):
                @operating_point(typical=True)
                def other(self, condition: Condition) -> Block:
                    return _bench("other")

        with self.assertRaisesRegex(TypeError, expected.format("Neither", "Neither")):

            class Neither(Shared, Spec[NoParameters, NoRequirements]):
                pass

    def test_an_activity_declared_on_a_base_that_isnt_a_spec_fails(self) -> None:
        class Shared:
            @activity
            def toggling(self, condition: Condition) -> Activity:
                return _activity("toggling")

        with self.assertRaisesRegex(
            TypeError,
            r"Inherits's base .*Shared declares an activity, toggling, with "
            r"@activity: a spec's hooks are its own, so declare the activity on "
            r"Inherits",
        ):

            class Inherits(
                Shared, Spec[NoParameters, NoRequirements], no_operating_point="why"
            ):
                pass

    def test_a_spec_may_have_a_base_that_isnt_a_spec(self) -> None:
        class Helpers:
            def _named(self) -> str:
                return "helped"

        class Helped(
            Helpers,
            Spec[NoParameters, NoRequirements],
            no_operating_point="a fixture with a helper base",
            no_activity=_STEADY,
        ):
            pass

        self.assertEqual(
            no_operating_point_reason(Helped), "a fixture with a helper base"
        )


if __name__ == "__main__":
    unittest.main()
