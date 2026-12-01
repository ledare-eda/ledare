# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The hooks that a block's spec declares, which the checks of its layout
read, and the statistics of Monte Carlo samples that those checks compute.

A block's bench and spec are data, of which data_spec.py makes a class that
derives from `Spec` (decisions/specs.md, "A block's bench and spec are data,
..."). The class says whether its block has DC states, `@operating_point()`
on each method that builds a testbench of the block at a DC state, one of
them `@operating_point(typical=True)`, or `no_operating_point="why"` in its
class statement, as the inverter, CMOS logic, has none; and whether it
switches, `@activity` on each method that builds a period of its activity,
as the inverter's input cycling at its use's rate, or `no_activity="why"`,
as a current mirror, biased at DC, has none. The checks of its layout read
them (the symmetry check's drops, the electromigration check's currents),
and so do those checks' own tests, whose fixtures declare them in Python:

    class MySpec(
        Spec[MyParameters, MyRequirements],
        no_operating_point="CMOS logic: no current at rest but leakage",
    ):
        @activity
        def cycling(self, condition: Condition) -> Activity: ...

A class that answers either question neither way fails when it is defined
(decisions/specs.md, "The hooks that a check reads are declared, ..."). A
block whose schematic has a differential pair at its inputs also says which
of its states and activities hold an input above its mirror image
(`steered="inp"`), or why its use doesn't (`no_steering="why"`), which the
electromigration check checks (decisions/specs.md, "A block with a
differential pair at its inputs declares its steered states, ...").

The statistics, `sigma` and `mean` of quantities, each an `Estimate` with
its bounds at `CONFIDENCE`, are the expectation core's (ledare/spec/
statistics.rs), which the runner computes a spec's with; the symmetry check
calibrates its limits with them. `THRESHOLD_GRADIENT` and
`CURRENT_FACTOR_GRADIENT` are the gradients at which a spec's
`gradients(...)` population measures.
"""

from __future__ import annotations

import struct
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass, fields
from typing import (
    Any,
    Generic,
    TypeVar,
    cast,
    get_args,
    get_origin,
    overload,
)

import numpy as np
from google.protobuf.message import Message

from ledare import parameters as parameters_lib
from ledare.parameters_pb2 import NoRequirements
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity, QuantityError
from ledare.schematic.schematic import Block
from ledare.spec import _expectations
from ledare.spec.conditions import Condition

P = TypeVar("P", bound=Message)
R = TypeVar("R", bound=Message)


class Spec(Generic[P, R]):
    """Base class of block specifications, generic in the types of the
    block's parameters and of what a use requires of it:

        class MySpec(
            Spec[MyParameters, MyRequirements],
            no_operating_point="CMOS logic: no current at rest but leakage",
        ): ...

    A spec derives from `Spec` directly, never from another spec, so that
    it states every hook that it declares, and says whether its block has DC
    states, with `@operating_point` on the methods that build them, one of
    them `typical=True`, or `no_operating_point="why"` in its class
    statement, and whether it switches, with `@activity` on the methods
    that build its periods of activity, or `no_activity="why"`;
    `__init_subclass__` raises for one derived from another spec, for a
    hook declared on a base, and for one that answers a question neither
    way or both, or doesn't mark exactly one state typical.

    `dut` is the block under test, built from `parameters` for `pdk`.
    `requirements` are what its use requires on `pdk`: the conditions under
    which the tests measure (a load) and the limits that they hold the
    measurements to (a delay, an energy factor, an area), which the block's
    requirement file gives. Every block with a spec declares a message of
    its own, and a spec that requires nothing, as Ledare's fixtures' do,
    declares `NoRequirements`, `Spec[NoParameters, NoRequirements]`.
    Without `requirements`, a spec gets its message with nothing set, which
    fails if the message has required fields.
    """

    def __init_subclass__(
        cls,
        *,
        no_operating_point: str | None = None,
        no_activity: str | None = None,
        no_steering: str | None = None,
    ) -> None:
        """Checks that the class derives from Spec directly and says
        whether its block has DC states, `@operating_point` on the methods
        that build them, or `no_operating_point`, why it has none, and
        whether it switches, `@activity` on the methods that build its
        periods of activity, or `no_activity`, why it has none, each a
        keyword of its class statement (see `operating_point` and
        `activity`); and that it doesn't both mark hooks `steered` and say
        why its use holds no input above its mirror image, `no_steering`,
        which the electromigration test asks of a block with a differential
        pair at its inputs (see `operating_point`)."""
        super().__init_subclass__()
        _check_direct(cls)
        _answer(cls, no_operating_point, no_activity, no_steering)

    def __init__(
        self,
        dut: Block,
        pdk: Pdk,
        parameters: P,
        *,
        requirements: R | None = None,
    ) -> None:
        self.dut = dut
        self.pdk = pdk
        self.parameters = parameters
        self.requirements: R = (
            requirements
            if requirements is not None
            else cast(R, unset_requirements(type(self)))
        )


def _declared(spec_class: type, index: int) -> type[Message] | None:
    """The type argument at `index` of the `Spec[...]` that `spec_class`
    derives from, or None if it declares none."""
    for klass in spec_class.__mro__:
        for base in getattr(klass, "__orig_bases__", ()):
            if get_origin(base) is Spec:
                argument = get_args(base)[index]
                return argument if isinstance(argument, type) else None
    return None


def parameters_type(spec_class: type) -> type[Message] | None:
    """The parameter type a Spec subclass declares, e.g. MyParameters for
    `class MySpec(Spec[MyParameters, MyRequirements])`; None if it declares
    none."""
    return _declared(spec_class, 0)


def requirements_type(spec_class: type) -> type[Message]:
    """The requirements type a Spec subclass declares, e.g. MyRequirements
    for `class MySpec(Spec[MyParameters, MyRequirements])`; NoRequirements
    for `Spec` itself, which declares none."""
    return _declared(spec_class, 1) or NoRequirements


def unset_requirements(spec_class: type) -> Message:
    """The requirements of a spec that is given none: its requirements
    message with nothing set. Raises ValueError (a ParameterError), naming
    them, if the message has required fields, as a requirement file
    without them does."""
    return parameters_lib.parse(
        "",
        requirements_type(spec_class),
        f"{spec_class.__name__}, given no requirements",
    )


# The hooks that checks read are declared, a method by a decorator and a
# refusal by a keyword of the class statement, and found so, never by a
# method's name (decisions/specs.md, "The hooks that a check reads are
# declared, ...").
_RULE = 'decisions/specs.md, "The hooks that a check reads are declared, ..."'
_OPERATING_POINT_ATTRIBUTE = "_ledare_operating_point"
_ACTIVITY_ATTRIBUTE = "_ledare_activity"
_REFUSAL_ATTRIBUTE = "_ledare_no_operating_point"
_NO_ACTIVITY_ATTRIBUTE = "_ledare_no_activity"
_NO_STEERING_ATTRIBUTE = "_ledare_no_steering"
_STATES_ATTRIBUTE = "_ledare_dc_states"
_ACTIVITIES_ATTRIBUTE = "_ledare_activities"

S = TypeVar("S", bound="Spec[Any, Any]")


def _inputs(steered: str | Sequence[str], hook: str) -> tuple[str, ...]:
    """The inputs that a hook's `steered` names, each once; raises
    ValueError for a blank one or one named twice."""
    names = (steered,) if isinstance(steered, str) else tuple(steered)
    for input_name in names:
        if not isinstance(input_name, str) or not input_name.strip():
            raise ValueError(
                f"{hook}(steered=...) names an input port, not {input_name!r}"
            )
    if len(set(names)) < len(names):
        raise ValueError(f"{hook}(steered={steered!r}) names an input twice")
    return names


class _Declaration:
    """What `operating_point` marks a method with: whether it builds the
    typical state, and the input that it holds above its mirror image, if
    any."""

    def __init__(self, typical: bool, steered: str | None) -> None:
        if typical and steered is not None:
            raise ValueError(
                f"@operating_point(typical=True, steered={steered!r}): the "
                "typical state is where the block typically runs, where the "
                "symmetry test takes the drops, and steered, its pair's tail runs "
                "through one side; declare the steered state beside it"
            )
        if steered is not None and not isinstance(steered, str):
            raise ValueError(
                f"@operating_point(steered={steered!r}): a DC state holds one "
                "input above its mirror image; an activity may hold each in "
                "turn, @activity(steered=(...))"
            )
        self.typical = typical
        self.steered = (
            None if steered is None else _inputs(steered, "@operating_point")[0]
        )

    def __call__(
        self, method: Callable[[S, Condition], Block]
    ) -> Callable[[S, Condition], Block]:
        setattr(method, _OPERATING_POINT_ATTRIBUTE, self)
        return method


def operating_point(
    *, typical: bool = False, steered: str | None = None
) -> _Declaration:
    """Declares a method of a Spec that builds its block at a DC state: a
    testbench that places `dut` once, with what holds it there, as a bench
    of the spec's tests does at the inputs that they use, at `condition`:

        @operating_point(typical=True)
        def midcode(self, condition: Condition) -> Block:
            # Code 4, both outputs at the middle of the receiver's range.
            return self._bench(condition).testbench(4, self._middle(condition))

    A method of any name, of the spec's own class; ty checks its signature
    through this decorator's type. Exactly one state of a spec is marked
    `typical=True`, the one at which its block typically runs, a lone state
    too, as nothing else says where the symmetry test takes the drops. The
    symmetry test simulates the typical state at the nominal condition,
    with the block's schematic as `dut`, for each device's current, at
    which it compares the drops in the wiring of the block's matched groups
    (see ledare/signoff/symmetry/mirror.py); the electromigration test simulates
    every state at its use's conditions, and the voltage test reads each
    device's terminals' voltages from the same simulations; the children
    test checks the blocks that every state's testbench places. A spec
    whose block has no DC state says so in its class statement instead,
    `no_operating_point="why"`:

        class MySpec(
            Spec[MyParameters, MyRequirements],
            no_operating_point=(
                "a clocked comparator: no DC state carries its current, "
                "which comes from its activity"
            ),
        ):

    A refusal is a fact of the circuit, not an excusal: the symmetry test
    then has no currents for the drops of the block's matched groups, and
    fails where a group asks for them unless the block's exceptions file
    says so, `unchecked { check: "drops" why: "..." }`.

    `steered` names the input port that the state holds above its mirror
    image, by an input that steers the pair's whole tail through one side,
    as a comparator's preamplifier is held while a SAR's residue is large:

        @operating_point(steered="inp")
        def steered_outn(self, condition: Condition) -> Block:
            # inp half the supply above inn: the whole tail through outn's load.
            large = self.requirements.large_input_per_supply * condition.vdd
            return self._bench(condition).testbench(held=large)

    A block whose schematic has a differential pair at its inputs, two
    input ports that its symmetric or mirrored pairs map to each other, on
    the gates of a source-coupled pair, holds each of them above the other
    in a state or an activity that its spec marks so, or its spec says why
    its use holds neither, in its class statement, `no_steering="why"`, as
    a follower of a DC level's does; the electromigration test checks it,
    and fails otherwise (decisions/specs.md, "A block with a differential
    pair at its inputs declares its steered states, ..."). A spec can't
    both mark a hook steered and refuse, and its typical state isn't
    steered, as the symmetry test takes the drops at it."""
    return _Declaration(typical, steered)


@dataclass(frozen=True)
class DcState:
    """A DC state of a block, which its spec declares (`operating_point`):
    the name of the method that builds its testbench, whether it is the
    typical state, the method, and the input that it holds above its
    mirror image, if it is steered."""

    name: str
    typical: bool
    method: Callable[[Any, Condition], Block]
    # The input port that it holds above its mirror image, or None.
    steered: str | None = None

    def testbench(self, instance: Spec[Any, Any], condition: Condition) -> Block:
        """The testbench of `instance`'s block at this state, at
        `condition`."""
        return self.method(instance, condition)


@dataclass(frozen=True)
class Activity:
    """A period of a block's activity, which a method of its spec builds
    (`activity`): `testbench`, which places the block once, driven as its
    use drives it without pause; the transient that simulates it, as a
    bench of the spec's tests simulates the same testbench, of steps of
    `step_s`, stopping at `stop_s`, and of steps of at most `max_step_s`
    where it states one, each in seconds; and `period_s`, the period, in
    seconds, which is the transient's last: the transient runs as many
    periods before it as the block needs to reach its periodic state from
    the initial operating point, which the method states by the transient's
    stop time. The electromigration test takes each wire's averages over
    that period."""

    testbench: Block
    step_s: float
    stop_s: float
    period_s: float
    max_step_s: float | None = None

    def __post_init__(self) -> None:
        if not (0 < self.period_s <= self.stop_s):
            raise ValueError(
                f"an activity's period, {self.period_s:g} s, is the last of its "
                f"transient, which stops at {self.stop_s:g} s: a period "
                "above 0, no longer than the transient"
            )

    @property
    def start_s(self) -> float:
        """When the period that the test measures starts, in seconds."""
        return self.stop_s - self.period_s


class _Switching:
    """What `activity` marks a method with: the inputs that its period
    holds above their mirror images, in turn, if any."""

    def __init__(self, steered: tuple[str, ...]) -> None:
        self.steered = steered


_ActivityMethod = Callable[[S, Condition], Activity]


@overload
def activity(method: _ActivityMethod[S], /) -> _ActivityMethod[S]: ...


@overload
def activity(
    *, steered: str | Sequence[str]
) -> Callable[[_ActivityMethod[S]], _ActivityMethod[S]]: ...


def activity(
    method: _ActivityMethod[S] | None = None,
    /,
    *,
    steered: str | Sequence[str] = (),
) -> _ActivityMethod[S] | Callable[[_ActivityMethod[S]], _ActivityMethod[S]]:
    """Declares a method of a Spec that builds a period of its block's
    activity (`Activity`) at `condition`: a testbench that places `dut`
    once, driven as its use drives it without pause, as a bench of the
    spec's tests drives it, the transient that simulates it and the
    period that the transient ends with:

        @activity
        def high_at_half_supply(self, condition: Condition) -> Activity:
            # Clocked without pause at its use's clock, deciding the
            # smallest input, positive, at half the supply.
            return self._bench(condition).activity(...)

    A method of any name, of the spec's own class; ty checks its signature
    through this decorator's type. Declare the activities that carry the
    most current that the block's use sustains, each wire's (a comparator
    deciding either way, as each decision discharges one side). The
    electromigration test simulates each at its use's conditions, with the
    block's schematic as `dut` and its devices placed in the testbench
    itself, each terminal through a 0 V source, as ngspice reports
    currents only of sources, and holds each wire's averages over the
    period, in each direction, and its RMS, to the PDK's limits; the
    children test checks the blocks that every activity's testbench
    places. A spec whose block doesn't switch says so in its class
    statement instead, `no_activity="why"`:

        class MySpec(
            Spec[MyParameters, MyRequirements],
            no_activity="biased at DC: nothing in it switches",
        ):

    A refusal is a fact of the circuit, not an excusal: a block whose spec
    refuses DC states and activities has nothing for the electromigration
    check's pool to simulate, nor for the checks that read it. Its
    exceptions file says so in the electromigration check's entry alone,
    `unchecked { check: "electromigration" why: "..." }`, whose opt-out
    the others follow (`opt_out_follows` in ledare/listing.bzl), an entry
    of their own refused. A check of the pool fails without that entry
    only where the block has what it holds, as a MOSFET, and the PDK
    answers its hazard; and with it where the spec declares a DC state or
    an activity, again only where the block has what it holds: a check
    whose subject the block has none of, as the diode bias check's of a
    block without diodes, takes no exception to the entry either way
    (signoff/pool_reading.py, `opt_out_problem` and `opt_out_verdict`).

    `@activity(steered=...)` names the inputs that the period holds above
    their mirror images, as `operating_point`'s `steered` does for a
    state: one, as a comparator's run of a large input of one sign, or
    both of a pair, in turn, as a switched-capacitor stage's amplifier
    slews up and down:

        @activity(steered=("inp", "inn"))
        def slewing(self, condition: Condition) -> Activity: ..."""
    names = _inputs(steered, "@activity")

    def mark(method: _ActivityMethod[S]) -> _ActivityMethod[S]:
        setattr(method, _ACTIVITY_ATTRIBUTE, _Switching(names))
        return method

    return mark if method is None else mark(method)


@dataclass(frozen=True)
class DeclaredActivity:
    """An activity of a block, which its spec declares (`activity`): the
    name of the method that builds it, the method, and the inputs that its
    period holds above their mirror images, if any."""

    name: str
    method: Callable[[Any, Condition], Activity]
    steered: tuple[str, ...] = ()

    def activity(self, instance: Spec[Any, Any], condition: Condition) -> Activity:
        """`instance`'s block's period of this activity at `condition`."""
        built = self.method(instance, condition)
        if not isinstance(built, Activity):
            raise TypeError(
                f"{type(instance).__qualname__}.{self.name}, an @activity, returns "
                f"a {type(built).__name__}, not an Activity"
            )
        return built


def _declaration(value: object) -> _Declaration | None:
    found = getattr(value, _OPERATING_POINT_ATTRIBUTE, None)
    return found if isinstance(found, _Declaration) else None


def _switching(value: object) -> _Switching | None:
    found = getattr(value, _ACTIVITY_ATTRIBUTE, None)
    return found if isinstance(found, _Switching) else None


def _is_activity(value: object) -> bool:
    return _switching(value) is not None


def _check_direct(cls: type) -> None:
    """Raises TypeError if `cls` derives from a spec, a subclass of Spec
    other than Spec itself: a spec derives from Spec directly
    (decisions/specs.md, "A spec derives from Spec directly")."""
    specs = [
        base for base in cls.__bases__ if issubclass(base, Spec) and base is not Spec
    ]
    if specs:
        raise TypeError(
            f"{cls.__qualname__} derives from "
            f"{', '.join(base.__qualname__ for base in specs)}, a spec: a spec "
            "derives from Spec directly, Spec[Parameters, Requirements], so "
            "that it states every test that it checks. For another limit, "
            "state it in the block's requirements (a variant's, or the "
            "requirements file that a sweep reads); for other tests, write a "
            'spec of its own (decisions/specs.md, "A spec derives from Spec '
            'directly")'
        )


def _reason(name: str, keyword: str, reason: str | None, why: str) -> None:
    """Raises ValueError for a refusal, `keyword`, without a reason."""
    if reason is not None and (not isinstance(reason, str) or not reason.strip()):
        raise ValueError(f"{name}: {keyword} needs a reason, {why}")


def _answer(
    cls: type,
    reason: str | None,
    no_activity: str | None,
    no_steering: str | None,
) -> None:
    """Finds the DC states and the activities that `cls` declares and keeps
    them on it, with the reasons of its refusals, `reason` of DC states,
    `no_activity` of activities and `no_steering` of steered ones; raises,
    saying what to change, if one of its bases declares a hook, or it
    answers a question neither way (hooks or a refusal) or both, or marks
    hooks steered and says that its use holds no input apart, or doesn't
    mark exactly one state typical, or refuses without a reason."""
    name = cls.__qualname__
    _reason(name, "no_operating_point", reason, "why the block has no DC state")
    _reason(name, "no_activity", no_activity, "why the block has no activity")
    _reason(
        name,
        "no_steering",
        no_steering,
        "why the block's use holds no input above its mirror image",
    )
    for base in cls.__mro__[1:]:
        for attribute, value in vars(base).items():
            if _declaration(value) is not None:
                hook, decorator = "state", "@operating_point"
            elif _is_activity(value):
                hook, decorator = "activity", "@activity"
            else:
                continue
            raise TypeError(
                f"{name}'s base {base.__qualname__} declares "
                f"{'a DC state' if hook == 'state' else 'an activity'}, "
                f"{attribute}, with {decorator}: a spec's hooks are its own, "
                f"so declare the {hook} on {cls.__name__}, calling "
                f"{base.__qualname__}.{attribute} from it if needed ({_RULE})"
            )
    declared = {
        attribute: (value, declaration)
        for attribute, value in sorted(vars(cls).items())
        if (declaration := _declaration(value)) is not None
    }
    switching = {
        attribute: value
        for attribute, value in sorted(vars(cls).items())
        if _is_activity(value)
    }
    unanswered = []
    if not declared and reason is None:
        unanswered.append(
            "whether its block has DC states, which checks of its layout read "
            "(the symmetry test's drops, at the typical one, and the "
            "electromigration test's currents): decorate each method that "
            "builds a testbench of the block at one, (self, condition: "
            "Condition) -> Block, with @operating_point(), the typical one "
            "@operating_point(typical=True) (from ledare.spec.spec), or give "
            'its class statement the keyword no_operating_point="why it has '
            f'none", class {cls.__name__}(Spec[...], no_operating_point=...)'
        )
    if not switching and no_activity is None:
        unanswered.append(
            "whether its block switches, which the electromigration test reads: "
            "decorate each method that builds a period of its activity, (self, "
            "condition: Condition) -> Activity, with @activity (from "
            "ledare.spec.spec), or give its class statement the keyword "
            f'no_activity="why it has none", class {cls.__name__}(Spec[...], '
            "no_activity=...)"
        )
    if unanswered:
        raise TypeError(
            "; ".join(f"{name} doesn't say {item}" for item in unanswered)
            + f" ({_RULE})"
        )
    if declared and reason is not None:
        raise TypeError(
            f"{name} declares DC states ({', '.join(declared)}) and refuses "
            f"them, no_operating_point={reason!r}: a block has DC states or it "
            "has none"
        )
    if switching and no_activity is not None:
        raise TypeError(
            f"{name} declares activities ({', '.join(switching)}) and refuses "
            f"them, no_activity={no_activity!r}: a block switches or it doesn't"
        )
    steered = sorted(
        [attribute for attribute, (_, d) in declared.items() if d.steered]
        + [
            attribute
            for attribute, value in switching.items()
            if (mark := _switching(value)) is not None and mark.steered
        ]
    )
    if steered and no_steering is not None:
        raise TypeError(
            f"{name} marks hooks steered ({', '.join(steered)}) and says that "
            f"its use holds no input apart, no_steering={no_steering!r}: its use "
            "holds an input above its mirror image or it doesn't"
        )
    typical = [attribute for attribute, (_, d) in declared.items() if d.typical]
    if len(typical) > 1:
        raise TypeError(
            f"{name} declares {len(typical)} typical DC states, "
            f"{', '.join(typical)}: one is typical, "
            "@operating_point(typical=True), and the others @operating_point()"
        )
    if declared and not typical:
        raise TypeError(
            f"{name} declares {len(declared)} DC state"
            f"{'s' if len(declared) > 1 else ''}, {', '.join(declared)}, and "
            "none of them typical: mark the one at which its block typically "
            "runs, as its tests simulate it, @operating_point(typical=True), "
            "a lone state too, as the symmetry test takes the drops there"
        )
    setattr(cls, _REFUSAL_ATTRIBUTE, reason)
    setattr(cls, _NO_ACTIVITY_ATTRIBUTE, no_activity)
    setattr(cls, _NO_STEERING_ATTRIBUTE, no_steering)
    setattr(
        cls,
        _STATES_ATTRIBUTE,
        tuple(
            DcState(
                attribute,
                declaration.typical,
                cast("Callable[[Any, Condition], Block]", value),
                declaration.steered,
            )
            for attribute, (value, declaration) in declared.items()
        ),
    )
    setattr(
        cls,
        _ACTIVITIES_ATTRIBUTE,
        tuple(
            DeclaredActivity(
                attribute,
                cast("Callable[[Any, Condition], Activity]", value),
                mark.steered if (mark := _switching(value)) is not None else (),
            )
            for attribute, value in switching.items()
        ),
    )


def _answered(spec_class: type) -> Mapping[str, Any]:
    """What `spec_class` declares and refuses, by attribute."""
    if _STATES_ATTRIBUTE not in vars(spec_class):
        raise TypeError(
            f"{spec_class.__qualname__} answers for no block's DC states or "
            "activities: only a subclass of Spec does, which says whether its "
            f"block has any ({_RULE})"
        )
    return vars(spec_class)


def dc_states(spec_class: type[Spec[Any, Any]]) -> tuple[DcState, ...]:
    """The DC states that `spec_class` declares (`operating_point`), by
    the names of their methods; none if it refuses them
    (`no_operating_point="why"` in its class statement)."""
    return _answered(spec_class)[_STATES_ATTRIBUTE]


def typical_state(spec_class: type[Spec[Any, Any]]) -> DcState | None:
    """The typical DC state that `spec_class` declares, at which the
    symmetry test takes the drops; None if it refuses them."""
    return next((state for state in dc_states(spec_class) if state.typical), None)


def no_operating_point_reason(spec_class: type[Spec[Any, Any]]) -> str | None:
    """Why `spec_class` says that its block has no DC state
    (`no_operating_point` in its class statement); None if it declares
    states."""
    return _answered(spec_class)[_REFUSAL_ATTRIBUTE]


def activities(spec_class: type[Spec[Any, Any]]) -> tuple[DeclaredActivity, ...]:
    """The activities that `spec_class` declares (`activity`), by the
    names of their methods; none if it refuses them (`no_activity="why"`
    in its class statement)."""
    return _answered(spec_class)[_ACTIVITIES_ATTRIBUTE]


def no_activity_reason(spec_class: type[Spec[Any, Any]]) -> str | None:
    """Why `spec_class` says that its block doesn't switch (`no_activity`
    in its class statement); None if it declares activities."""
    return _answered(spec_class)[_NO_ACTIVITY_ATTRIBUTE]


def no_steering_reason(spec_class: type[Spec[Any, Any]]) -> str | None:
    """Why `spec_class` says that its block's use holds no input above its
    mirror image (`no_steering` in its class statement); None if it says
    nothing of it."""
    return _answered(spec_class)[_NO_STEERING_ATTRIBUTE]


# The confidence at which a statistic of Monte Carlo samples meets its
# limit: the one-sided bound of every `Estimate` (decisions/specs.md,
# "A statistic of Monte Carlo samples is checked by its confidence bound"),
# the expectation core's, at which it holds scipy's quantiles
# (ledare/spec/quantiles.rs).
CONFIDENCE: float = _expectations.CONFIDENCE


@dataclass(frozen=True)
class Estimate:
    """A statistic of a population that `samples` Monte Carlo samples
    estimate, such as the standard deviation of an offset: its point
    estimate, and the one-sided bounds below and above it at `confidence`.
    A limit holds the bound towards it, as the runner holds a spec's
    statistic, so that a margin that the samples can't support fails
    rather than passing by their luck:

        offsets = [result.offset for result in samples]  # Quantities, in V
        spread = 3 * sigma(offsets)  # at most a limit: its upper bound
        middle = abs(mean(offsets))

    `unit` is the unit of its figures, its samples being quantities
    (decisions/specs.md, "Monte Carlo statistics"): their normative unit,
    or the one that the statistic names, for a mean, and that unit's
    differences (`difference_unit`) for a spread, a standard deviation.
    It scales by a number, shifts by a quantity, and takes its absolute
    value as the statistic does, its bounds with it, keeping its unit;
    divided by a quantity, as by a target, it is an estimate of a number,
    of no unit, "", which the spec states where it computes it (`stated`)
    before a limit holds it, and which shifts by a number until then.
    What each means depends on its kind, never on a spelling
    (decisions/specs.md, "A statistic of quantities is of their values in
    one unit, ..."): it shifts by a difference of its unit, keeping its
    unit; a level or an absolute temperature less a value of its unit is a
    difference, `mean(levels) - 40 dB` in dB, `mean(temperatures) - target`
    in K; a difference of levels shifts by a difference alone, never by a
    gain in V/V. A level or an absolute temperature, as a mean in dB, dBm
    or degC is, takes no scale nor absolute value, which mean nothing of
    it.

    `spread` says whether it is a spread of the samples, a standard
    deviation (`sigma`), scaled or its absolute value, which a shift, as a
    mean's is, makes it no longer: only a spread may hold a guideline on
    resistors' size (a limit's `holds = "RESISTOR_SIZE"`). `negated` says
    whether a spread was scaled by a negative number, as by a negative
    target, an odd number of times, which its absolute value undoes: a
    spread is not negative by construction, so its sign is structural,
    this, never read from its value, which a spread that rounds to zero
    would leave in doubt. `difference` says whether it is a difference of
    values in `unit`, a spread or a statistic less a value of its unit, so
    that one in dB, a difference of levels, is held to a limit in dB
    alone, never converted as a level.

    Its arithmetic is the expectation core's (ledare/spec/estimates.rs),
    which raises `QuantityError` of a unit: each operation makes the core's
    value of its fields, and the estimate of the result's, which keeps
    each field of this one that the operation left as it was as this one's
    own object, as `dataclasses.replace` kept those that it didn't replace,
    so that an estimate of a NaN that `abs` or `stated` leaves is still
    equal to it."""

    estimate: float
    lower: float
    upper: float
    samples: int
    confidence: float = CONFIDENCE
    spread: bool = False
    negated: bool = False
    unit: str = ""
    difference: bool = False

    def _held(self) -> _expectations.Estimate:
        """The expectation core's value of its fields, on which an operation
        computes, its flags as Python reads their truth."""
        return _expectations.Estimate(
            self.estimate,
            self.lower,
            self.upper,
            self.samples,
            self.confidence,
            bool(self.spread),
            bool(self.negated),
            self.unit,
            bool(self.difference),
            QuantityError,
        )

    def _made(self, held: _expectations.Estimate) -> Estimate:
        """The estimate of `held`'s fields, an operation's result on this
        one, of each that it left as it was this one's own (`_kept`)."""
        return Estimate(
            *(
                _kept(getattr(self, name), getattr(held, name))
                for name in _ESTIMATE_FIELDS
            )
        )

    def __mul__(self, factor: float) -> Estimate:
        if isinstance(factor, Message):
            raise TypeError(
                "an estimate scales by a number; no arithmetic carries units, "
                "so a product with a quantity is made by hand where the spec "
                "computes it"
            )
        return self._made(self._held().scaled(factor))

    def __rmul__(self, factor: float) -> Estimate:
        return self * factor

    def __truediv__(self, divisor: float | Quantity) -> Estimate:
        """Divided by a number, keeping its unit; by a quantity, as by a
        target, an estimate of a number, of no unit, as no arithmetic
        carries units: the spec states its unit where it computes it,
        `(3 * sigma(ratios) / target).stated("1")`. Defined where it means
        something: an estimate in a linear unit by a linear quantity, of its
        dimension (their ratio, the quantity in its unit) or of another (in
        the estimate's unit over the quantity's), and a difference of
        levels by a difference in dB, their ratio; a level, a slope or an
        absolute temperature divides by nothing, nor anything by a level,
        as a spread in dB by 10 dBm."""
        if not isinstance(divisor, Quantity):
            return self * (1 / divisor)
        return self._made(self._held().divided(divisor.SerializeToString()))

    def __neg__(self) -> Estimate:
        return self * -1

    def stated(self, unit: str) -> Estimate:
        """This estimate of a number in `unit`, which the spec states where
        it computes it, as it makes a computed limit a quantity by hand: an
        estimate divided by a quantity, `(3 * sigma(ratios) /
        target).stated("1")`. A spread, a standard deviation, so divided
        is a difference, so it is stated in the unit of its differences
        and recorded as one (`difference`): a spread stated in dB stays a
        difference of dB, held to a limit in dB alone, and one in degC or
        dBm raises, as its unit is K or dB. Raises for an estimate that
        has a unit, which a unit stated by hand would replace."""
        return self._made(self._held().stated(unit))

    def __add__(self, offset: float | Quantity) -> Estimate:
        """Shifted by a difference of its unit, keeping its unit; or, of a
        level or an absolute temperature, less a value of its unit, a
        difference; or, an estimate of a number, by a number."""
        if isinstance(offset, Quantity):
            return self._made(self._held().plus(offset.SerializeToString()))
        return self._made(self._held().plus_number(offset))

    def __radd__(self, offset: float | Quantity) -> Estimate:
        return self + offset

    def __sub__(self, offset: float | Quantity) -> Estimate:
        if isinstance(offset, Quantity):
            return self._made(self._held().minus(offset.SerializeToString()))
        return self + -offset

    def __abs__(self) -> Estimate:
        """|x|: an interval about 0 gives 0 to the larger of its ends' sizes
        (its upper bound holds at the confidence, as each side's does)."""
        return self._made(self._held().absolute())


# `Estimate`'s fields, in order.
_ESTIMATE_FIELDS = tuple(field.name for field in fields(Estimate))


def _estimate_of(held: _expectations.Estimate) -> Estimate:
    """The estimate of the expectation core's value `held`, its fields
    read once each, so that each is one object."""
    return Estimate(
        held.estimate,
        held.lower,
        held.upper,
        held.samples,
        held.confidence,
        held.spread,
        held.negated,
        held.unit,
        held.difference,
    )


def _kept(own: Any, made: Any) -> Any:
    """`own`, a field of an estimate, where an operation's result on it,
    `made`, leaves it as it was, the same double to the bit or an equal
    value, else `made`."""
    if isinstance(own, float) and isinstance(made, float):
        return own if struct.pack("<d", own) == struct.pack("<d", made) else made
    return own if own == made else made


def _what(value: object) -> str:
    """What `value` is, as a refusal names it: "a number", "a Voltage"."""
    if isinstance(value, (int, float, np.number, np.bool_)):
        return "a number"
    return _a(type(value).__name__)


def _quantities(values: Iterable[Quantity], statistic: str) -> list[bytes]:
    """`values`, samples of the statistic named `statistic`, which are
    quantities, as `ledare.Quantity`'s bytes, as they cross to the
    expectation core. Raises for a value that isn't a quantity, as a
    number, whose unit nothing would state."""
    listed: list[object] = list(values)
    for value in listed:
        if not isinstance(value, Quantity):
            raise TypeError(
                f"{statistic}: the samples are quantities, not {_what(value)}: "
                "make each one in the unit that it is in, as "
                'Quantity(value=..., unit="V")'
            )
    return [cast(Quantity, value).SerializeToString() for value in listed]


def _samples(
    values: Iterable[Quantity], unit: str | None, statistic: str
) -> tuple[list[float], str]:
    """`values`, quantities, as numbers in one unit, and that unit: `unit`,
    or else their normative unit, which those whose units have one
    establish, whatever their order, the same for every unit of their
    dimension (ledare/spec/statistics.rs, `samples`). Raises for a value
    that isn't a quantity, as a number, whose unit nothing would state."""
    return _expectations.samples(
        _quantities(values, statistic), unit, statistic, QuantityError
    )


def sigma(values: Iterable[Quantity], unit: str | None = None) -> Estimate:
    """The standard deviation of the population that `values`, Monte Carlo
    samples, sample (ddof 1), with its bounds from the chi-square
    distribution of n - 1 degrees of freedom: exact for a normal
    population, as mismatch is to first order.

    The samples are quantities, and it is of their values in one unit,
    their normative unit (`normative`), or `unit` where the spec names one,
    and in that unit's differences (`difference_unit`): a spread of gains
    in V/V is in V/V, `sigma(gains, unit="dB")` the spread of their levels,
    in dB, and a spread of temperatures in degC is in K. A sample that is
    a number raises, as nothing would state its unit. The expectation core
    computes it (ledare/spec/statistics.rs), as numpy and scipy did, of at
    most 10,000 samples, of whose degrees it holds scipy's quantiles."""
    held = _expectations.sigma(_quantities(values, "sigma"), unit, QuantityError)
    return _estimate_of(held)


def mean(values: Iterable[Quantity], unit: str | None = None) -> Estimate:
    """The mean of the population that `values`, Monte Carlo samples,
    sample, with its bounds from Student's t distribution of n - 1 degrees
    of freedom, the mean plus or minus t s / sqrt(n).

    The samples are quantities, and it is of their values in one unit,
    their normative unit (`normative`), or `unit` where the spec names one,
    and in that unit: the mean of levels isn't the level of their mean, so
    a mean of gains is of V/V, unless the spec asks for the mean of their
    levels, `mean(gains, unit="dB")`. A sample that is a number raises, as
    nothing would state its unit. The expectation core computes it
    (ledare/spec/statistics.rs), as `sigma`."""
    held = _expectations.mean(_quantities(values, "mean"), unit, QuantityError)
    return _estimate_of(held)


def _a(name: str) -> str:
    """`name` with its indefinite article: "a Voltage", "an Angle"."""
    return f"{'an' if name[0] in 'AEIOU' else 'a'} {name}"


# The gradients at which a spec's `gradients(...)` population measures, the
# expectation core's (ledare/spec/gradients.rs), by which the runner divides
# a measurement's parts odd in them: 10 uV/um (10 mV/mm) of threshold and
# 1 %/mm of current factor, per metre. Small enough that what they change is
# linear in them (a common centroid's third order along a 170 um row shows
# at 100 uV/um), and large enough that ngspice's convergence doesn't show
# (see docs/proposals/done/gradient.md).
THRESHOLD_GRADIENT: float = _expectations.THRESHOLD_GRADIENT
CURRENT_FACTOR_GRADIENT: float = _expectations.CURRENT_FACTOR_GRADIENT
