"""Specifications: what a block must achieve, written like unit tests.

A spec is a class deriving from `Spec`. Its tests are methods decorated with
`@spec(conditions, name=declaration, ...)`, which the framework runs once per
condition, passing each declared measurement's result by its name. Tests
state expectations on those results with `expect`. An expectation records its
value, limit and margin instead of aborting, so every expectation is evaluated
at every condition; a test fails if any of its expectations fails.

    class InverterSpec(
        Spec[InverterParameters, InverterRequirements],
        no_operating_point="CMOS logic: no current at rest but leakage",
    ):
        def _bench(self, condition: Condition) -> InverterBench:
            return InverterBench(self.dut, condition)

        # Its activity, `@activity` on a method (see `activity`).

        @spec(corners() * supplies(0.9, 1.1),
              vtc=(_bench, InverterBench.transfer_curve.call()))
        def test_output_levels(self, condition: Condition, vtc: TransferCurve) -> None:
            expect(vtc.high, "vout_high", "V").at_least(0.95 * condition.vdd)

A spec also bounds what the block costs, which is all that keeps a search
from buying performance with it: its power, from a bench's measurement of
the supply current, and its layout's area (`Spec.layout_size`). What a use
requires, its conditions (a load) and its limits (a delay, an area), are
the spec's `requirements`, a message that the block's requirement files
give on each process.

A spec also says whether its block has DC states and whether it
switches, which checks of its layout read (the symmetry test's drops, the
electromigration test's currents): `@operating_point()` on each method
that builds a testbench of the block at a DC state, one of them
`@operating_point(typical=True)`, or `no_operating_point="why"` in its
class statement, as the inverter, CMOS logic, has none; and `@activity`
on each method that builds a period of its activity, as the inverter's
input cycling at its use's rate, or `no_activity="why"`, as a current
mirror, biased at DC, has none. A spec that answers either question
neither way fails when its class is defined (decisions/specs.md, "The
hooks that a check reads are declared, ..."). A block whose schematic has
a differential pair at its inputs also says which of its states and
activities hold an input above its mirror image (`steered="inp"`), or why
its use doesn't (`no_steering="why"`), which the electromigration test
checks (decisions/specs.md, "A block with a differential pair at its
inputs declares its steered states, ...").
"""

from __future__ import annotations

import contextvars
import importlib
import inspect
import math
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass, replace
from typing import Any, Generic, Protocol, TypeVar, cast, get_args, get_origin, overload

import numpy as np
import numpy.typing as npt
from google.protobuf.message import Message

from ic.ledare import parameters as parameters_lib
from ic.ledare import units
from ic.ledare.circuit import external_spice, symmetry
from ic.ledare.layout import names, parasitics
from ic.ledare.parameters_pb2 import NoRequirements
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block
from ic.ledare.sim.gradient import Gradient, Parameter, Polarity
from ic.ledare.sim.simulator import Tran
from ic.ledare.sim.tolerances import VNTOL
from ic.ledare.spec import holds_pb2, measurement_pb2
from ic.ledare.spec._gradient_cases import GRADIENT_CASES as _GRADIENT_CASES
from ic.ledare.spec.bench import BenchUse, MeasurementCall, use
from ic.ledare.spec.conditions import Condition, Conditions, nominal

P = TypeVar("P", bound=Message)
R = TypeVar("R", bound=Message)


@dataclass(frozen=True)
class LayoutSize:
    """The size of a block's layout: the bounding box of its cell, over
    every shape, pin and placed block, which is what a parent places. In
    meters, as every measurement is in SI units."""

    width: float
    height: float

    @property
    def area(self) -> float:
        """In square meters: 4.3e-10 is 430 um^2."""
        return self.width * self.height


class Spec(Generic[P, R]):
    """Base class of block specifications, generic in the types of the
    block's parameters and of what a use requires of it:

        class InverterSpec(
            Spec[InverterParameters, InverterRequirements],
            no_operating_point="CMOS logic: no current at rest but leakage",
        ): ...

    A spec derives from `Spec` directly, never from another spec, so that
    it states every test that it checks, and says whether its block has DC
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
    `layout_size` measures the layout that the block's layout generator
    draws from `parameters`, if it has one; the framework passes it in, and
    tests call `self.layout_size()`.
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
        layout_size: Callable[[], LayoutSize] | None = None,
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
        self._layout_size = layout_size

    def layout_size(self) -> LayoutSize:
        """The size of the block's layout, which its layout generator draws
        from `parameters` for `pdk`; the same before and after layout:

            expect(self.layout_size().area, "area", "m^2").at_most(400e-12)

        Raises if the block has no layout generator, or, in a sweep, which
        draws its variants' layouts in process, if the layout can't be
        drawn (a `LayoutError`); a spec check reads the cells that the
        block's layout action drew, which fails to build without them."""
        if self._layout_size is None:
            raise RuntimeError(
                f"{self.dut.name} has no layout generator, so its spec can't "
                "measure its layout"
            )
        return self._layout_size()

    def coupling(self, net: str, *, difference: bool = True) -> dict[str, float]:
        """Extracted wiring coupling into a sensitive signal, in farads by aggressor.

        A mirrored victim measures C(aggressor, net) - C(aggressor, image),
        what moves the pair apart; with ``difference=False``, C(aggressor,
        net) alone, as a single-ended victim does, what moves the net
        whether or not it moves its image alike, such as a clock's charge
        into a latch's outputs. The victim and its image are excluded as
        aggressors. Before layout, every contribution is zero. Intrinsic
        device capacitances are excluded. Classification supplies no limit or
        swing: the Spec owns those.
        """
        source = self.dut.schematic or self.dut
        if not source.module.HasField("netlist"):
            raise ValueError("coupling needs the extracted block's source schematic")
        if net not in source.sensitive:
            raise ValueError(f"{source.name}: {net!r} is not a sensitive net")
        modules = {m.name: m for m in source.package.modules}
        image = symmetry.partial(modules, source.name).get(net, net)
        aggressors = sorted(source.aggressors - {net, image})
        if self.dut.module.HasField("netlist"):
            return dict.fromkeys(aggressors, 0.0)
        spice = external_spice.parse(
            self.dut.module.name,
            self.dut.module.external_spice.spice,
            external_spice.vocabulary(self.pdk.descriptor),
        )
        capacitances = parasitics.capacitances(spice, names.flat_nets(source.package))
        return {
            aggressor: capacitances.get(frozenset((aggressor, net)), 0.0)
            - (
                capacitances.get(frozenset((aggressor, image)), 0.0)
                if image != net and difference
                else 0.0
            )
            for aggressor in aggressors
        }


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
    """The parameter type a Spec subclass declares, e.g. InverterParameters
    for `class InverterSpec(Spec[InverterParameters, InverterRequirements])`;
    None if it declares none."""
    return _declared(spec_class, 0)


def requirements_type(spec_class: type) -> type[Message]:
    """The requirements type a Spec subclass declares, e.g.
    InverterRequirements for `class InverterSpec(Spec[InverterParameters,
    InverterRequirements])`; NoRequirements for `Spec` itself, which
    declares none."""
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


@dataclass(frozen=True)
class MonteCarlo:
    """A measurement's population, sampled with explicit variation flags.

    ``@spec(offsets=MonteCarlo((_bench, Bench.offset.call()), 100))``
    passes ``offsets``, a ``Samples`` of the measurement's results, which
    a test reduces with `sigma` and `mean` for a statistic.
    Sample k has seed k, and each device's mismatch in it is dealt by the
    device's identity (ic/ledare/sim/mismatch.py); scheduling does not
    change the population or the PDK's complete simulator sessions.
    """

    bench: object
    samples: int
    mismatch: bool = True
    process: bool = False

    def __post_init__(self) -> None:
        if type(self.samples) is not int or self.samples < 1:
            raise ValueError("MonteCarlo.samples must be a positive integer")

    def conditions(self, condition: Condition) -> list[Condition]:
        return [
            self.condition(condition, sample) for sample in range(1, self.samples + 1)
        ]

    def condition(self, condition: Condition, sample: int) -> Condition:
        """One sample without materializing the other actions' work."""
        return replace(
            condition, sample=sample, mismatch=self.mismatch, process=self.process
        )


@dataclass(frozen=True)
class Gradients:
    """A measurement at the framework's sixteen signed gradient cases.

    ``@spec(offsets=Gradients((_bench, Bench.offset.call())))`` passes
    ``offsets``, a ``Samples`` of the measurement's results in stable case
    order, which a test reduces with `gradient_sensitivity` (values) or
    `gradient_sensitivities` (mappings of values).
    """

    bench: object

    @property
    def samples(self) -> int:
        """Number of measurements; their IDs do not change Monte Carlo seeds."""
        return len(_GRADIENT_CASES)

    def conditions(self, condition: Condition) -> list[Condition]:
        return gradient_conditions(condition)

    def condition(self, condition: Condition, sample: int) -> Condition:
        return _gradient_condition(condition, _GRADIENT_CASES[sample - 1])


F = TypeVar("F", bound=Callable[..., None])

_CONDITIONS_ATTRIBUTE = "_ledare_conditions"
_MEASUREMENTS_ATTRIBUTE = "_ledare_measurements"

_DECLARATION = (
    "(bench_factory, Bench.method.call(...)), a method that returns "
    "use(bench, Bench.method.call(...)), or either in MonteCarlo or Gradients"
)


def spec(
    conditions: Conditions = nominal, /, **measurements: object
) -> Callable[[F], F]:
    """Marks a method of a Spec as a test, run at each of `conditions`,
    which receives each of `measurements`' results by its name:

        @spec(pvt, loop=(_bench, OtaBench.loop.call()))
        def test_loop(self, condition: Condition, loop: Loop) -> None:
            expect(loop.phase_margin, "phase_margin").at_least(Angle(degrees=60))

    A name declares one measurement: `(factory, Bench.method.call(...))`,
    a method of the spec that returns `use(bench, Bench.method.call(...))`
    where the call's arguments depend on the condition or the spec, or
    either of them in `MonteCarlo` or `Gradients`, whose result is the
    population's `Samples`. Raises TypeError, as the class is defined, for
    a tuple of another form or a declaration that is neither, or where the
    test's parameters after `condition` are not the declared names, each
    passed by keyword; a factory that returns other than one call is
    refused where the spec's measurements are resolved (`declared_use`)
    (decisions/specs.md, "A test receives each measurement's result by the
    name that declares it")."""
    for name, declaration in measurements.items():
        own = (
            declaration.bench
            if isinstance(declaration, (MonteCarlo, Gradients))
            else declaration
        )
        if isinstance(own, tuple):
            if (
                len(own) != 2
                or not callable(own[0])
                or not isinstance(own[1], MeasurementCall)
            ):
                raise TypeError(
                    f"{name}= declares one measurement, (bench_factory, "
                    "Bench.method.call(...)); declare each call by a name of its own"
                )
        elif not callable(own):
            raise TypeError(f"{name}= expects {_DECLARATION}")

    def decorator(method: F) -> F:
        test = getattr(method, "__qualname__", method)
        found = list(inspect.signature(method).parameters.values())[2:]
        parameters = [parameter.name for parameter in found]
        missing = [name for name in measurements if name not in parameters]
        undeclared = [name for name in parameters if name not in measurements]
        if missing or undeclared:
            raise TypeError(
                f"{test}: the parameters after condition are the names of its "
                "@spec's measurements"
                + (f"; no parameter {', '.join(missing)}" if missing else "")
                + (f"; nothing declares {', '.join(undeclared)}" if undeclared else "")
            )
        if positional := [
            parameter.name
            for parameter in found
            if parameter.kind is inspect.Parameter.POSITIONAL_ONLY
        ]:
            raise TypeError(
                f"{test}: a test receives its measurements by keyword, so "
                f"{', '.join(positional)} can't be positional only"
            )
        setattr(method, _CONDITIONS_ATTRIBUTE, conditions)
        setattr(method, _MEASUREMENTS_ATTRIBUTE, dict(measurements))
        return method

    return decorator


def conditions_of(method: object) -> Conditions | None:
    """The conditions a test method was declared with, or None if it is not a
    test."""
    value = getattr(method, _CONDITIONS_ATTRIBUTE, None)
    return value if isinstance(value, Conditions) else None


def measurements_of(method: object) -> Mapping[str, object]:
    """The measurement declarations of a test, by the names that its
    parameters receive their results by, in their order."""
    return getattr(method, _MEASUREMENTS_ATTRIBUTE, {})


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
    (see ic/ledare/signoff/symmetry/mirror.py); the electromigration test simulates
    every state at its use's conditions, and the voltage test reads each
    device's terminals' voltages from the same simulations; the children
    test checks the blocks that every state's testbench places. A spec
    whose block has no DC state says so in its class statement instead,
    `no_operating_point="why"`:

        class StrongArmSpec(
            Spec[StrongArmParameters, StrongArmRequirements],
            no_operating_point=(
                "a clocked comparator: no DC state carries its current, "
                "which comes from its activity"
            ),
        ):

    A refusal is a fact of the circuit, not an excusal: the symmetry test
    then has no currents for the drops of the block's matched groups, and
    fails where a group asks for them unless the block's target says so,
    `unchecked = {"drops": "why"}`.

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
    use drives it without pause; `transient`, the analysis that simulates
    it, as a bench of the spec's tests simulates the same testbench; and
    `period_s`, the period, in seconds, which is the transient's last: the
    transient runs as many periods before it as the block needs to reach
    its periodic state from the initial operating point, which the method
    states by the transient's stop time. The electromigration test takes
    each wire's averages over that period."""

    testbench: Block
    transient: Tran
    period_s: float

    def __post_init__(self) -> None:
        if not (0 < self.period_s <= self.transient.stop_s):
            raise ValueError(
                f"an activity's period, {self.period_s:g} s, is the last of its "
                f"transient, which stops at {self.transient.stop_s:g} s: a period "
                "above 0, no longer than the transient"
            )

    @property
    def start_s(self) -> float:
        """When the period that the test measures starts, in seconds."""
        return self.transient.stop_s - self.period_s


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

        class CurrentMirrorSpec(
            Spec[CurrentMirrorParameters, CurrentMirrorRequirements],
            no_activity="biased at DC: nothing in it switches",
        ):

    A refusal is a fact of the circuit, not an excusal: a block whose spec
    refuses DC states and activities has nothing that the electromigration
    and voltage tests read, which fail unless its target says so,
    `unchecked = {"electromigration": "why", "voltages": "why"}`.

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
            "@operating_point(typical=True) (from ic.ledare.spec.spec), or give "
            'its class statement the keyword no_operating_point="why it has '
            f'none", class {cls.__name__}(Spec[...], no_operating_point=...)'
        )
    if not switching and no_activity is None:
        unanswered.append(
            "whether its block switches, which the electromigration test reads: "
            "decorate each method that builds a period of its activity, (self, "
            "condition: Condition) -> Activity, with @activity (from "
            "ic.ledare.spec.spec), or give its class statement the keyword "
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


V = TypeVar("V")


@dataclass(frozen=True)
class Samples(Sequence[V]):
    """A population's results, a measurement's in each of its samples, in
    the framework's stable order: Monte Carlo sample k at index k - 1, and
    the gradients' cases in `GRADIENT_CASES`' order."""

    values: tuple[V, ...]

    def __len__(self) -> int:
        return len(self.values)

    @overload
    def __getitem__(self, index: int) -> V: ...

    @overload
    def __getitem__(self, index: slice) -> tuple[V, ...]: ...

    def __getitem__(self, index: int | slice) -> V | tuple[V, ...]:
        return self.values[index]


def declared_use(declaration: object, instance: Spec, condition: Condition) -> BenchUse:
    """The bench and the call of a test's measurement declaration, a tuple
    or a factory (see `spec`), at `condition`, without running any
    measurement reader."""
    if isinstance(declaration, tuple):
        factory, call = declaration
        return use(factory(instance, condition), call)
    if not callable(declaration):
        raise TypeError(f"expected {_DECLARATION}")
    result = declaration(instance, condition)
    if not isinstance(result, BenchUse):
        raise TypeError("a measurement's factory must return use(bench, call)")
    if len(result.calls) != 1:
        raise TypeError(
            "a measurement's factory returns use(bench, call) of one call; "
            "declare each call by a name of its own"
        )
    return result


@dataclass
class _Recording:
    test: str
    condition: Condition
    measurements: list[measurement_pb2.Measurement]


_current: contextvars.ContextVar[_Recording] = contextvars.ContextVar("ledare_spec")


def record(test: str, condition: Condition) -> _Recording:
    """Starts recording the expectations of one test at one condition, in the
    current context. For the runner."""
    recording = _Recording(test, condition, [])
    _current.set(recording)
    return recording


def _margins(value: float, limit: measurement_pb2.Limit) -> tuple[float, float]:
    kind = limit.WhichOneof("kind")
    if kind == "at_least":
        margin = value - limit.at_least
        return margin, margin / (abs(limit.at_least) or 1.0)
    if kind == "at_most":
        margin = limit.at_most - value
        return margin, margin / (abs(limit.at_most) or 1.0)
    low, high = limit.between.low, limit.between.high
    margin = min(value - low, high - value)
    return margin, margin / ((high - low) / 2 or 1.0)


# The confidence at which a statistic of Monte Carlo samples meets its
# limit: the one-sided bound of every `Estimate` (decisions/specs.md,
# "A statistic of Monte Carlo samples is checked by its confidence bound").
CONFIDENCE = 0.95


@dataclass(frozen=True)
class Estimate:
    """A statistic of a population that `samples` Monte Carlo samples
    estimate, such as the standard deviation of an offset: its point
    estimate, and the one-sided bounds below and above it at `confidence`.
    `expect` checks the bound towards the limit, so that a margin that the
    samples can't support fails rather than passing by their luck:

        offsets = [bench.offset() for bench in samples]
        expect(3 * sigma(offsets), "offset_3sigma", "V").at_most(limit)
        expect(abs(mean(offsets)), "offset_mean", "V").at_most(limit)

    It scales by a number, shifts by one and takes its absolute value as
    the statistic does, its bounds with it. `spread` says whether it is a
    spread of the samples, a standard deviation (`sigma`), scaled or its
    absolute value, which a shift, as a mean's is, makes it no longer:
    only a spread may hold a guideline on resistors' size (`expect`'s
    `holds=RESISTOR_SIZE`). `negated` says whether a spread was scaled by
    a negative number, as by a negative target, an odd number of times,
    which its absolute value undoes: a spread is not negative by
    construction, so its sign is structural, this, never read from its
    value, which a spread that rounds to zero would leave in doubt."""

    estimate: float
    lower: float
    upper: float
    samples: int
    confidence: float = CONFIDENCE
    spread: bool = False
    negated: bool = False

    def _mapped(self, low: float, high: float, estimate: float) -> Estimate:
        return replace(
            self, estimate=estimate, lower=min(low, high), upper=max(low, high)
        )

    def __mul__(self, factor: float) -> Estimate:
        scaled = self._mapped(
            self.lower * factor, self.upper * factor, self.estimate * factor
        )
        return replace(scaled, negated=self.spread and self.negated != (factor < 0))

    def __rmul__(self, factor: float) -> Estimate:
        return self * factor

    def __truediv__(self, divisor: float) -> Estimate:
        return self * (1 / divisor)

    def __neg__(self) -> Estimate:
        return self * -1

    def __add__(self, offset: float) -> Estimate:
        shifted = self._mapped(
            self.lower + offset, self.upper + offset, self.estimate + offset
        )
        return replace(shifted, spread=False, negated=False)

    def __radd__(self, offset: float) -> Estimate:
        return self + offset

    def __sub__(self, offset: float) -> Estimate:
        return self + -offset

    def __abs__(self) -> Estimate:
        """|x|: an interval about 0 gives 0 to the larger of its ends' sizes
        (its upper bound holds at the confidence, as each side's does)."""
        if self.lower >= 0:
            return replace(self, negated=False)
        if self.upper <= 0:
            return replace(-self, negated=False)
        return replace(
            self,
            estimate=abs(self.estimate),
            lower=0.0,
            upper=max(-self.lower, self.upper),
            negated=False,
        )


def _samples(values: npt.ArrayLike) -> npt.NDArray[np.float64]:
    array = np.asarray(values, dtype=np.float64)
    if array.ndim != 1 or array.size < 2:
        raise ValueError(
            f"a statistic of samples needs at least two values, got {array.shape}"
        )
    return array


class _Quantiles(Protocol):
    """The quantiles that bound a Monte Carlo statistic, scipy's
    (quantiles.py)."""

    def chi_square_exceeded(self, degrees: int, probability: float) -> float: ...

    def student_t(self, degrees: int, probability: float) -> float: ...


def _quantiles() -> _Quantiles:
    """The quantiles, imported by name when a statistic is bounded: a spec
    check's planner imports this module, with a block's spec, and runs none
    of its tests, so that this library doesn't depend on them, and scipy is
    in none of the planners' runfiles; a program that runs a spec's tests
    depends on //ic/ledare/spec:quantiles, or on a block, which carries them
    (decisions/netlists_and_simulation.md, "A spec check's simulations and
    reports are rules ...")."""
    try:
        module = importlib.import_module("ic.ledare.spec.quantiles")
    except ModuleNotFoundError as error:
        if error.name != "ic.ledare.spec.quantiles":
            raise
        raise ModuleNotFoundError(
            "bounding a Monte Carlo statistic needs scipy's quantiles"
            " (ic/ledare/spec/quantiles.py), which this program doesn't carry:"
            " depend on //ic/ledare/spec:quantiles, or on a block, which carries them",
            name=error.name,
        ) from error
    return cast(_Quantiles, module)


def sigma(values: npt.ArrayLike) -> Estimate:
    """The standard deviation of the population that `values`, Monte Carlo
    samples, sample (ddof 1), with its bounds from the chi-square
    distribution of n - 1 degrees of freedom: exact for a normal
    population, as mismatch is to first order."""
    quantiles = _quantiles()
    array = _samples(values)
    n = array.size
    s = float(np.std(array, ddof=1))
    tail = 1 - CONFIDENCE
    # The chi-square values that n - 1 degrees exceed with probability
    # `tail` and 1 - `tail`.
    high = quantiles.chi_square_exceeded(n - 1, tail)
    low = quantiles.chi_square_exceeded(n - 1, 1 - tail)
    return Estimate(
        estimate=s,
        lower=s * math.sqrt((n - 1) / high),
        upper=s * math.sqrt((n - 1) / low),
        samples=n,
        spread=True,
    )


def mean(values: npt.ArrayLike) -> Estimate:
    """The mean of the population that `values`, Monte Carlo samples,
    sample, with its bounds from Student's t distribution of n - 1 degrees
    of freedom, the mean plus or minus t s / sqrt(n)."""
    quantiles = _quantiles()
    array = _samples(values)
    n = array.size
    m = float(np.mean(array))
    half = (
        quantiles.student_t(n - 1, CONFIDENCE)
        * float(np.std(array, ddof=1))
        / math.sqrt(n)
    )
    return Estimate(estimate=m, lower=m - half, upper=m + half, samples=n)


def _bound(estimate: Estimate, limit: measurement_pb2.Limit) -> float:
    """The bound of `estimate` that `limit` is checked against: the upper
    for an upper limit, the lower for a lower one, and for a range the one
    nearer its end."""
    kind = limit.WhichOneof("kind")
    if kind == "at_least":
        return estimate.lower
    if kind == "at_most":
        return estimate.upper
    low, high = limit.between.low, limit.between.high
    return (
        estimate.lower
        if estimate.lower - low < high - estimate.upper
        else estimate.upper
    )


# Bounds that lie closer together than this fraction of their size or the
# limit's are the rounding of samples that don't vary, about 1e-16 of
# them: the blocks' checks' bounds stand 0.66 % of their limits from their
# estimates at the least.
_UNSPREAD = 1e-12


def _check_spread(estimate: Estimate, limit: measurement_pb2.Limit, label: str) -> None:
    """Raises for an estimate whose samples don't spread: they measure no
    mismatch, and a check of them would pass measuring nothing
    (decisions/specs.md, "A statistic of samples that don't spread is
    refused"). A bound or a limit that isn't finite is checked as any
    other, so that a sample that isn't a number fails the check rather
    than reading as samples that don't spread."""
    kind = limit.WhichOneof("kind")
    ends = (
        (limit.between.low, limit.between.high)
        if kind == "between"
        else (getattr(limit, kind),)
    )
    values = (estimate.lower, estimate.upper, *ends)
    if not all(map(math.isfinite, values)):
        return
    size = max(map(abs, values))
    if estimate.upper - estimate.lower > _UNSPREAD * size:
        return
    raise ValueError(
        f"{label}: its {estimate.samples} samples don't spread, so they measure "
        "no mismatch, and a check of them would pass measuring nothing: the "
        "models vary none of the devices that it depends on, or how it is "
        "computed fixes it, as a line through two codes does their errors. "
        "Give those devices a mismatch, or leave the statistic out "
        "(decisions/specs.md, \"A statistic of samples that don't spread is "
        'refused")'
    )


# What a limit holds beside its use's requirement, as `expect`'s `holds`
# states it: a guideline of the PDK's that only a limit of the block's
# spec can hold, which the sign-off table finds by it (holds.proto;
# decisions/verification.md, "A guideline of the PDK's that only a limit
# of the block's spec can hold ..."). A limit on a spread of Monte Carlo
# samples that the block's resistors' mismatch gives what its use
# requires holds one on resistors' size; a limit on a drop of a supply or
# ground at the current that its use draws, after layout, one on a
# supply's or ground's wiring.
RESISTOR_SIZE = holds_pb2.RESISTOR_SIZE
SUPPLY_WIRING = holds_pb2.SUPPLY_WIRING

# How far below zero a drop that holds a supply's wiring may come out and
# still be a drop of zero: ngspice converges each node's voltage to its
# vntol (tolerances.py's `VNTOL`), so a difference of two, as a drop is,
# to twice that.
_DROP_NOISE = 2 * VNTOL


def _holding(
    value: float | Estimate, label: str, unit: str, holds: holds_pb2.Holds
) -> None:
    """Raises ValueError where the expectation `label` of `value`, in
    `unit`, can't hold what `holds` says that it holds: a guideline on
    resistors' size is held by a spread's bound alone (`Estimate.spread`),
    not by a mean, a shifted statistic or a plain value, and one on a
    supply's wiring by a value in V, a sanity check of its unit only; and
    either by a value that isn't negative, which its limit's upper bound
    bounds: a spread scaled by a negative number, as by a negative target
    (`Estimate.negated`), or a drop stated from the load's side, would
    pass any such limit, however large. A drop below zero by no more than
    the simulator's noise (`_DROP_NOISE`) is a drop of zero. The table
    trusts what a report records."""
    if holds == RESISTOR_SIZE and not (isinstance(value, Estimate) and value.spread):
        raise ValueError(
            f"{label}: only a spread of Monte Carlo samples, a standard "
            "deviation's bound (`sigma`, scaled or its absolute value), may "
            "hold resistors' size (holds=RESISTOR_SIZE), not a mean, a "
            "shifted statistic or a plain value, as it says that the limit "
            "bounds the spread that the resistors' mismatch gives "
            "(decisions/verification.md, \"A guideline of the PDK's that only "
            "a limit of the block's spec can hold ...\")"
        )
    if holds == SUPPLY_WIRING and unit != "V":
        raise ValueError(
            f"{label}: only a drop of a supply or ground, in V, may hold a "
            f"supply's wiring (holds=SUPPLY_WIRING), not a value in "
            f"{unit or 'no unit'}"
        )
    if holds == RESISTOR_SIZE and isinstance(value, Estimate) and value.negated:
        raise ValueError(
            f"{label}: a spread that holds resistors' size (holds=RESISTOR_SIZE) "
            "isn't negated, as its limit's upper bound bounds it, where one "
            "scaled by a negative number, as by a negative target, would pass "
            "it however large: take its size, abs(...)"
        )
    drop = value.estimate if isinstance(value, Estimate) else value
    if holds == SUPPLY_WIRING and drop < -_DROP_NOISE:
        raise ValueError(
            f"{label}: a drop that holds a supply's wiring (holds=SUPPLY_WIRING) "
            f"isn't negative, as its limit's upper bound bounds it, and this is "
            f"{drop:g} V, below zero by more than the simulator's noise, "
            f"{_DROP_NOISE:g} V: state it from the supply's side, its port "
            "above the load's"
        )


def _keyed(
    values: Mapping[Any, V] | Iterable[V], start: int, name: str
) -> list[tuple[Any, V]]:
    """`values` by their keys: a mapping's own, other values' positions,
    counted from `start` as `enumerate` counts; for `every` and `each`,
    `name`, which raise for none."""
    if isinstance(values, Mapping):
        if start:
            raise TypeError(
                f"{name}: a mapping's keys name its values, and `start` numbers "
                "the positions of other values"
            )
        items = list(values.items())
    else:
        items = [(start + n, value) for n, value in enumerate(values)]
    if not items:
        raise ValueError(
            f"{name}: no values, and a check of none would pass measuring nothing"
        )
    return items


@dataclass(frozen=True)
class Every:
    """Several values, every one of which an expectation holds to its
    limit, each by its key (`every`)."""

    values: tuple[tuple[str, float | Estimate], ...]


def every(
    values: Mapping[Any, float | Estimate] | Iterable[float | Estimate],
    *,
    start: int = 0,
) -> Every:
    """Several values, every one of which `expect` holds to its limit, as a
    requirement that every cycle decides in time, or that every code's
    spread is within its budget, states it. The expectation records the
    one nearest failing, which its limit picks, and which of them it is
    (`Measurement.every`):

        expect(every(c.decision_time for c in cycles), "decision_time",
               "s").at_most(limit)
        energies = every([c.energy for c in cycles[1:]], start=1)
        expect(energies, "energy", "J").at_least(floor)
        expect(energies, "energy_budget", "J").at_most(budget)

    The one nearest failing has the least margin: under `at_most` the
    largest, under `at_least` the smallest, under a range the nearest one
    of its ends, the first of those that tie, and a value that isn't a
    number before any, so that it fails the check. A mapping's keys name
    its values; other values are named by their positions, counted from
    `start` as `enumerate` counts, so that the cycles after the first are
    named from 1. Either all the values are statistics of Monte Carlo
    samples (`sigma`, `mean`), each checked by its bound towards the
    limit, or none is. Samples that don't spread are refused only in the
    statistic that the expectation records, as the CDAC's spread at its
    end codes is 0 by the line through them; `expect`'s `holds` is
    checked on every value. `expect_true` takes `every` of conditions."""
    items = [(str(key), value) for key, value in _keyed(values, start, "every")]
    sampled = [isinstance(value, Estimate) for _, value in items]
    if any(sampled) and not all(sampled):
        raise TypeError(
            "every: the values are all statistics of Monte Carlo samples "
            "(`sigma`, `mean`), or none is"
        )
    return Every(
        tuple(
            (key, value if isinstance(value, Estimate) else float(value))
            for key, value in items
        )
    )


@dataclass(frozen=True)
class Each:
    """Values that expectations hold to their limits one by one, each a
    measurement of its own, by its key (`each`)."""

    values: tuple[tuple[Any, float | Estimate | Every | Message], ...]


def each(
    values: Mapping[Any, float | Estimate | Every | Message]
    | Iterable[float | Estimate | Every | Message],
    *,
    start: int = 0,
) -> Each:
    """Values that `expect` holds to their limits one by one, each a
    measurement of its own, as requirements on every output's ratio, or on
    each code's current, state them. The label names each by its key in
    `{}`, and a limit is a number or a unit message, the same for every
    key, or a mapping of one to each key, its own:

        ratios = {net: point.currents[net] / reference for net in nets}
        expect(each(ratios), "ratio_{}").within_relative(weights, tolerance)
        expect(each(curve.current_budget_a), "current_code{}", "A").at_most(limit)

    A mapping's keys name its values, and other values' positions do,
    counted from `start` as `enumerate` counts; a limit's mapping has the
    same keys, a mapping's own or the positions, as numbers. A value may be
    several (`every`), which its measurement holds to the limit every one
    of:

        expect(each({"dnl": every(dnl_spreads), "inl": every(inl_spreads)}),
               "{}_3sigma", "LSB").at_most(limit)

    One measurement holds values that one requirement covers alike
    (`every`); `each` gives values that the report should name apart a
    measurement each."""
    return Each(tuple(_keyed(values, start, "each")))


def _at_least(limit: float) -> measurement_pb2.Limit:
    return measurement_pb2.Limit(at_least=limit)


def _at_most(limit: float) -> measurement_pb2.Limit:
    return measurement_pb2.Limit(at_most=limit)


def _between(low: float, high: float) -> measurement_pb2.Limit:
    if not low <= high:
        raise ValueError(f"empty range [{low}, {high}]")
    return measurement_pb2.Limit(between=measurement_pb2.Range(low=low, high=high))


def _within(target: float, tolerance: float) -> measurement_pb2.Limit:
    return _between(target - tolerance, target + tolerance)


def _within_relative(target: float, fraction: float) -> measurement_pb2.Limit:
    tolerance = abs(target) * fraction
    return _between(target - tolerance, target + tolerance)


def _a(name: str) -> str:
    """`name` with its indefinite article: "a Voltage", "an Angle"."""
    return f"{'an' if name[0] in 'AEIOU' else 'a'} {name}"


class Expectation:
    """A measured value, or several (`every`), waiting for its limit."""

    def __init__(
        self,
        value: float | Estimate | Every | Message,
        label: str,
        unit: str,
        holds: holds_pb2.Holds | None = None,
    ) -> None:
        # A unit message's type gives its unit, and its limits that type.
        self._kind: type[Message] | None = None
        if isinstance(value, Message):
            if unit:
                raise ValueError(
                    f"{label}: {_a(type(value).__name__)}'s type gives its unit, "
                    f"so it takes none, not {unit!r}"
                )
            self._kind = type(value)
            value, unit = units.quantity(value)
        # One value is named by nothing, as its label names it.
        self._values = (
            value.values
            if isinstance(value, Every)
            else (("", value if isinstance(value, Estimate) else float(value)),)
        )
        self._every = isinstance(value, Every)
        if holds is not None:
            for key, one in self._values:
                _holding(one, self._named(label, key), unit, holds)
        self._label = label
        self._unit = unit
        self._holds = holds_pb2.HOLDS_UNSPECIFIED if holds is None else holds

    def _named(self, label: str, key: str) -> str:
        """`label`, and of several values, the key of the one meant:
        "dnl_3sigma[0]"."""
        return f"{label}[{key}]" if self._every else label

    def _record(self, limit: measurement_pb2.Limit) -> bool:
        recording = _current.get(None)
        if recording is None:
            raise RuntimeError("expect() was called outside of a spec test")
        if self._holds and limit.WhichOneof("kind") == "at_least":
            raise ValueError(
                f"{self._label}: a limit that holds "
                f"{holds_pb2.Holds.Name(self._holds)} bounds it from above "
                "(`at_most`, `between`, `within`), as a budget does"
            )

        def checked(value: float | Estimate) -> float:
            return _bound(value, limit) if isinstance(value, Estimate) else value

        def nearest_failing(index: int) -> tuple[bool, float]:
            # A value that isn't a number before any, an infinite one too.
            margin, _ = _margins(checked(self._values[index][1]), limit)
            if math.isnan(margin):
                return (False, 0.0)
            return (True, margin)

        key, chosen = self._values[min(range(len(self._values)), key=nearest_failing)]
        sampled: measurement_pb2.Sampled | None = None
        if isinstance(chosen, Estimate):
            _check_spread(chosen, limit, self._named(self._label, key))
            sampled = measurement_pb2.Sampled(
                estimate=chosen.estimate,
                samples=chosen.samples,
                confidence=chosen.confidence,
            )
        value = checked(chosen)
        margin, relative = _margins(value, limit)
        passed = margin >= 0
        recording.measurements.append(
            measurement_pb2.Measurement(
                test=recording.test,
                label=self._label,
                condition=recording.condition.proto(),
                value=value,
                unit=self._unit,
                limit=limit,
                passed=passed,
                margin=margin,
                relative_margin=relative,
                sampled=sampled,
                holds=self._holds,
                every=(
                    measurement_pb2.Every(key=key, count=len(self._values))
                    if self._every
                    else None
                ),
            )
        )
        return passed

    def _scalar(self, limit: float | Message) -> float:
        """`limit` as a number in the value's unit. A unit message's
        value is held to a message of its type, `Voltage(volts=0)` for 0
        too; a number's to a number, or to a unit message in the unit that
        the expectation states."""
        if not isinstance(limit, Message):
            if self._kind is not None:
                name = self._kind.__name__
                raise TypeError(
                    f"{self._label}: {_a(name)} is held to {_a(name)}, not to "
                    f"a number: make one, as {name}(...)"
                )
            return limit
        scalar, unit = units.quantity(limit)
        if self._kind is not None and type(limit) is not self._kind:
            raise TypeError(
                f"{self._label}: {_a(self._kind.__name__)} is held to "
                f"{_a(self._kind.__name__)}, not to {_a(type(limit).__name__)}"
            )
        if unit != self._unit:
            raise ValueError(
                f"{self._label}: a value in {self._unit or 'no unit'} is held to "
                f"{_a(type(limit).__name__)}, in {unit}"
            )
        return scalar

    def _at_least(self, limit: float | Message) -> measurement_pb2.Limit:
        return _at_least(self._scalar(limit))

    def _at_most(self, limit: float | Message) -> measurement_pb2.Limit:
        return _at_most(self._scalar(limit))

    def _between(
        self, low: float | Message, high: float | Message
    ) -> measurement_pb2.Limit:
        return _between(self._scalar(low), self._scalar(high))

    def _within(
        self, target: float | Message, tolerance: float | Message
    ) -> measurement_pb2.Limit:
        return _within(self._scalar(target), self._scalar(tolerance))

    def _within_relative(
        self, target: float | Message, fraction: float
    ) -> measurement_pb2.Limit:
        return _within_relative(self._scalar(target), fraction)

    def at_least(self, limit: float | Message) -> bool:
        return self._record(self._at_least(limit))

    def at_most(self, limit: float | Message) -> bool:
        return self._record(self._at_most(limit))

    def between(self, low: float | Message, high: float | Message) -> bool:
        return self._record(self._between(low, high))

    def within(self, target: float | Message, tolerance: float | Message) -> bool:
        """Within `tolerance` of `target`, in absolute terms."""
        return self._record(self._within(target, tolerance))

    def within_relative(self, target: float | Message, fraction: float) -> bool:
        """Within `fraction` of `target`, e.g. 0.05 for ±5 %."""
        return self._record(self._within_relative(target, fraction))


# A limit of expectations of values by their keys (`each`): a number or a
# unit message, the same for every key, or a mapping of one to each key.
_PerKey = float | Message | Mapping[Any, float | Message]


class Expectations:
    """Values' expectations, one a key, waiting for their limits (`each`),
    each recorded as a measurement of its own, by its label with its key
    in `{}`."""

    def __init__(
        self, values: Each, label: str, unit: str, holds: holds_pb2.Holds | None
    ) -> None:
        if label.count("{}") != 1:
            raise ValueError(
                f"{label}: a label of several values' expectations (`each`) "
                "names each by its key in `{}`, once"
            )
        labels = [label.replace("{}", str(key)) for key, _ in values.values]
        if len(set(labels)) != len(labels):
            raise ValueError(f"{label}: two keys name one measurement, of {labels}")
        self._label = label
        self._expectations = [
            (key, Expectation(value, named, unit, holds))
            for (key, value), named in zip(values.values, labels)
        ]

    def _limit(self, limit: _PerKey, key: Any) -> float | Message:
        """`limit` at `key`: its own, of a mapping, or the one for all."""
        if not isinstance(limit, Mapping):
            return limit
        if set(limit) != {key for key, _ in self._expectations}:
            raise ValueError(
                f"{self._label}: a limit's keys "
                f"{sorted(map(str, limit))} aren't the values' "
                f"{sorted(str(key) for key, _ in self._expectations)}"
            )
        return limit[key]

    def _check(
        self, limit: Callable[..., measurement_pb2.Limit], *bounds: _PerKey
    ) -> bool:
        """Checks every key's expectation against its limit, made by
        `limit`, an `Expectation`'s, of its `bounds`, and whether they all
        passed. Every key's limit is made before any is recorded, so that
        one that can't be, as an empty range or one of another unit,
        refuses the statement whole."""
        limits = [
            (
                expectation,
                limit(expectation, *(self._limit(bound, key) for bound in bounds)),
            )
            for key, expectation in self._expectations
        ]
        passed = [expectation._record(made) for expectation, made in limits]
        return all(passed)

    def at_least(self, limit: _PerKey) -> bool:
        return self._check(Expectation._at_least, limit)

    def at_most(self, limit: _PerKey) -> bool:
        return self._check(Expectation._at_most, limit)

    def between(self, low: _PerKey, high: _PerKey) -> bool:
        return self._check(Expectation._between, low, high)

    def within(self, target: _PerKey, tolerance: _PerKey) -> bool:
        """Within `tolerance` of `target`, in absolute terms."""
        return self._check(Expectation._within, target, tolerance)

    def within_relative(
        self, target: _PerKey, fraction: float | Mapping[Any, float]
    ) -> bool:
        """Within `fraction` of `target`, e.g. 0.05 for ±5 %."""
        return self._check(Expectation._within_relative, target, fraction)


@overload
def expect(
    value: Each,
    label: str,
    unit: str = "",
    *,
    holds: holds_pb2.Holds | None = None,
) -> Expectations: ...


@overload
def expect(
    value: float | Estimate | Every | Message,
    label: str,
    unit: str = "",
    *,
    holds: holds_pb2.Holds | None = None,
) -> Expectation: ...


def expect(
    value: float | Estimate | Every | Each | Message,
    label: str,
    unit: str = "",
    *,
    holds: holds_pb2.Holds | None = None,
) -> Expectation | Expectations:
    """Starts an expectation on a measured value. Complete it with a limit:

        expect(loop.phase_margin, "phase_margin").at_least(
            required.min_phase_margin)

    `label` identifies the expectation in reports; keep it stable over time.
    A unit message of ic/ledare/units.proto, as a measurement returns one
    (`Angle`), gives the expectation its unit, and is held to a limit of
    its type: one of another type raises, as does a number, which a limit
    computed from numbers makes into its type,
    `Voltage(volts=0.95 * condition.vdd)`, and 0 too, `Voltage(volts=0)`.
    A plain number states its unit,

        expect(3 * sigma(volts), "offset_3sigma", "V").at_most(
            required.max_offset_3sigma)

    and may be held to a number, or to a unit message in that unit.
    Specs whose measurements return plain numbers state units this way
    until their measurements return unit messages.

    A statistic of Monte Carlo samples (`sigma`, `mean`) is checked by its
    confidence bound towards the limit, which the report records as the
    value, with the estimate (`Measurement.sampled`); one whose samples
    don't spread raises, as they measure no mismatch. Of several values
    (`every`), it holds every one to the limit and records the one nearest
    failing, and which it is (`Measurement.every`):

        expect(every(c.decision_time for c in cycles), "decision_time",
               "s").at_most(limit)

    Of values that the report names apart (`each`), it starts an
    expectation of each, its label naming it by its key in `{}`, which
    its limit holds by a number or a unit message, or by a mapping of one
    to each key:

        expect(each(ratios), "ratio_{}").within_relative(weights, tolerance)

    `holds` says what the limit holds beside the use's requirement, a
    guideline of the PDK's that only a limit of the block's spec can hold,
    by which the sign-off table finds it, whatever its label:

        expect(3 * sigma(ratios) / target, "ratio_3sigma",
               holds=RESISTOR_SIZE).at_most(limit)

    `RESISTOR_SIZE` on a spread of Monte Carlo samples that the block's
    resistors' mismatch gives what its use requires, and `SUPPLY_WIRING`
    on a drop of a supply or ground, in V, after layout, stated positive
    from the supply's side, its port above the load's. A value that can't
    hold it raises: for `RESISTOR_SIZE`, one that isn't a spread's
    (`Estimate.spread`), and for `SUPPLY_WIRING`, one in another unit, a
    sanity check of its unit alone; a spread negated by a negative factor,
    as by a negative target (`Estimate.negated`; take `abs`), and a drop
    below zero by more than twice ngspice's vntol, 2 uV, its noise in a
    difference of two nodes; and so does a limit without an upper bound
    (`at_least`). The guideline is held by
    the limit's upper bound; a lower one, as `between` and `within` give,
    is the spec's own.
    """
    if isinstance(value, Each):
        return Expectations(value, label, unit, holds)
    return Expectation(value, label, unit, holds)


T = TypeVar("T")


# The gradients at which `Gradients` measures: 10 uV/um (10 mV/mm) of
# threshold and 1 %/mm of current factor, per metre. Small enough that what
# they change is linear in them (a common centroid's third order along a
# 170 um row shows at 100 uV/um), and large enough that ngspice's
# convergence doesn't show (see ic/ledare/docs/proposals/done/gradient.md).
THRESHOLD_GRADIENT = 10.0
CURRENT_FACTOR_GRADIENT = 10.0
# A current factor's gradient of 1 %/mm, as a fraction per metre: the unit
# of `GradientSensitivity.current_factor`.
PERCENT_PER_MM = 10.0


@dataclass(frozen=True)
class Sensitivity:
    """How much a measurement changes per unit of a linear gradient of one
    parameter, for each polarity's fingers along x and along y, with the
    other polarity's as they are. It is linear in the direction: along a
    unit vector (ux, uy) it is x ux + y uy, so the worst direction gives
    the length of (x, y)."""

    nmos_x: float
    nmos_y: float
    pmos_x: float
    pmos_y: float

    @property
    def nmos(self) -> float:
        """The NMOS fingers' worst, over the direction."""
        return math.hypot(self.nmos_x, self.nmos_y)

    @property
    def pmos(self) -> float:
        """The PMOS fingers' worst, over the direction."""
        return math.hypot(self.pmos_x, self.pmos_y)

    @property
    def worst(self) -> float:
        """The most that a gradient of each polarity, each of size one in a
        direction of its own, changes the measurement by: the sum of the
        two polarities' worsts. The polarities' dopings, wells and
        responses to stress differ, so their gradients needn't be alike,
        and one gradient for both would let their parts cancel by the sign
        convention's accident."""
        return self.nmos + self.pmos


@dataclass(frozen=True)
class GradientSensitivity:
    """A measurement's change per unit of a linear gradient across the
    block (`Gradients`): of threshold, per V/m (a measurement in volts
    gives a length, 1e-6 m being 1 uV of it per mV/mm), and of current
    factor, per %/mm."""

    threshold: Sensitivity
    current_factor: Sensitivity


K = TypeVar("K")


_GradientCase = tuple[Parameter, Polarity, str, float]


def _gradient_condition(condition: Condition, case: _GradientCase) -> Condition:
    parameter, polarity, axis, sign = case
    size = THRESHOLD_GRADIENT if parameter == "threshold" else CURRENT_FACTOR_GRADIENT
    return replace(
        condition,
        gradient=Gradient(
            parameter,
            polarity,
            1.0 if axis == "x" else 0.0,
            1.0 if axis == "y" else 0.0,
            sign * size,
        ),
    )


def gradient_conditions(condition: Condition) -> list[Condition]:
    """The shared, stable case order of in-process and Bazel gradient runs."""
    return [_gradient_condition(condition, case) for case in _GRADIENT_CASES]


def gradient_sensitivity(values: Sequence[float]) -> GradientSensitivity:
    """Combine all sixteen scalar measurements into the original sensitivity."""
    return gradient_sensitivities([{"": value} for value in values])[""]


def gradient_sensitivities(
    measured_values: Sequence[Mapping[K, float]],
) -> dict[K, GradientSensitivity]:
    """Finite differences of complete, ordered keyed gradient measurements."""
    cases = _GRADIENT_CASES
    if len(measured_values) != len(cases):
        raise ValueError(
            f"a gradient needs {len(cases)} measurements, got {len(measured_values)}"
        )
    values = dict(zip(cases, measured_values))
    keys = list(values[cases[0]])
    for case, measured in values.items():
        if set(measured) != set(keys):
            raise ValueError(
                f"the measurement's keys under a gradient differ: {sorted(map(str, keys))} "
                f"and {sorted(map(str, measured))} ({case})"
            )
    # Per V/m for the threshold, per %/mm for the current factor.
    units = {
        "threshold": THRESHOLD_GRADIENT,
        "current_factor": CURRENT_FACTOR_GRADIENT / PERCENT_PER_MM,
    }

    def odd(key: K, parameter: Parameter, polarity: Polarity, axis: str) -> float:
        rise = values[(parameter, polarity, axis, 1.0)][key]
        fall = values[(parameter, polarity, axis, -1.0)][key]
        return (rise - fall) / (2 * units[parameter])

    def sensitivity(key: K, parameter: Parameter) -> Sensitivity:
        return Sensitivity(
            nmos_x=odd(key, parameter, "nmos", "x"),
            nmos_y=odd(key, parameter, "nmos", "y"),
            pmos_x=odd(key, parameter, "pmos", "x"),
            pmos_y=odd(key, parameter, "pmos", "y"),
        )

    return {
        key: GradientSensitivity(
            threshold=sensitivity(key, "threshold"),
            current_factor=sensitivity(key, "current_factor"),
        )
        for key in keys
    }


def expect_true(condition: bool | Every, label: str) -> bool:
    """A functional check, recorded as 1 (true) or 0 (false), at least 1;
    of several conditions (`every`), each, and the record names the first
    that is false, or the first of all where none is:

        expect_true(
            every(c.decision == (1 if c.input_difference > 0 else -1)
                  for c in cycles),
            "correct_decisions",
        )
    """
    if isinstance(condition, Each):
        raise TypeError(
            f"{label}: a functional check holds conditions every one (`every`), "
            "not each a measurement (`each`)"
        )
    if not isinstance(condition, Every):
        return Expectation(1.0 if condition else 0.0, label, "").at_least(1.0)
    if any(isinstance(value, Estimate) for _, value in condition.values):
        raise TypeError(
            f"{label}: a functional check takes conditions, not statistics of "
            "Monte Carlo samples"
        )
    return Expectation(
        Every(tuple((key, 1.0 if value else 0.0) for key, value in condition.values)),
        label,
        "",
    ).at_least(1.0)
