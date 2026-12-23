// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A walk of a model that unsets every place and gives each expression to a
//! function, in the order of the model, its formulas first, as its file
//! writes them: so that two models compare but for
//! their places and their expressions' texts, as `format` compares what it
//! read with what its canonical text reads back to (print.rs), and the
//! printer's tests do (print_tests.rs).

use buffa::{MessageField, ProtoBox};

use crate::model::{
    Argument, Axis, AxisNames, Bench, ConditionOverride, Conditions, Expression, FixtureUse,
    Formula, Instance, Look, Place, Reason, Reference, Spec, argument, axis, element, expectation,
    formula, label, measure, monte_carlo, query, simulated, source, wire_step,
};

fn unplace<P: ProtoBox<Place>>(place: &mut MessageField<Place, P>) {
    *place = MessageField::none();
}

struct Walk<'f> {
    expression: &'f mut dyn FnMut(&mut Expression),
}

impl Walk<'_> {
    fn expression(&mut self, expression: &mut Expression) {
        unplace(&mut expression.place);
        (self.expression)(expression);
    }

    fn field<P: ProtoBox<Expression>>(&mut self, expression: &mut MessageField<Expression, P>) {
        if let Some(expression) = expression.as_option_mut() {
            self.expression(expression);
        }
    }

    fn reference<P: ProtoBox<Reference>>(&mut self, reference: &mut MessageField<Reference, P>) {
        if let Some(reference) = reference.as_option_mut() {
            unplace(&mut reference.place);
        }
    }

    fn axis_names<P: ProtoBox<AxisNames>>(&mut self, axes: &mut MessageField<AxisNames, P>) {
        if let Some(axes) = axes.as_option_mut() {
            self.reference(&mut axes.formula);
            for name in &mut axes.names {
                unplace(&mut name.place);
            }
        }
    }

    fn reason<P: ProtoBox<Reason>>(&mut self, reason: &mut MessageField<Reason, P>) {
        if let Some(reason) = reason.as_option_mut() {
            unplace(&mut reason.place);
        }
    }

    fn fixture_use<P: ProtoBox<FixtureUse>>(&mut self, used: &mut MessageField<FixtureUse, P>) {
        if let Some(used) = used.as_option_mut() {
            self.reference(&mut used.fixture);
            for binding in &mut used.parameters {
                unplace(&mut binding.place);
                self.field(&mut binding.value);
            }
        }
    }

    fn axes(&mut self, axes: &mut [Axis]) {
        for condition in axes {
            unplace(&mut condition.place);
            match &mut condition.kind {
                Some(axis::Kind::Corners(names)) | Some(axis::Kind::PassiveCorners(names)) => {
                    for name in &mut names.names {
                        unplace(&mut name.place);
                    }
                }
                Some(axis::Kind::Formula(name)) => unplace(&mut name.place),
                Some(axis::Kind::Sweep(sweep)) => {
                    self.reference(&mut sweep.name);
                    for value in &mut sweep.values {
                        self.expression(value);
                    }
                }
                Some(axis::Kind::Points(points)) => {
                    self.reference(&mut points.name);
                    for column in &mut points.columns {
                        unplace(&mut column.place);
                    }
                    for row in &mut points.rows {
                        unplace(&mut row.place);
                        for value in &mut row.values {
                            self.expression(value);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn formulas(&mut self, formulas: &mut [Formula]) {
        for bound in formulas {
            unplace(&mut bound.place);
            match &mut bound.value {
                Some(formula::Value::Expression(value)) => self.expression(value),
                Some(formula::Value::Conditions(conditions)) => {
                    self.axes(&mut conditions.axes);
                    for added in &mut conditions.added {
                        self.axes(&mut added.axes);
                    }
                }
                Some(formula::Value::Table(table)) => {
                    unplace(&mut table.place);
                    self.field(&mut table.key);
                    for case in &mut table.cases {
                        unplace(&mut case.place);
                        self.field(&mut case.value);
                    }
                }
                Some(formula::Value::Keyed(keyed)) => {
                    unplace(&mut keyed.place);
                    for entry in &mut keyed.entries {
                        unplace(&mut entry.place);
                        self.field(&mut entry.value);
                    }
                }
                Some(formula::Value::Axes(axes)) => {
                    for name in &mut axes.names {
                        unplace(&mut name.place);
                    }
                }
                None => {}
            }
        }
    }

    fn bench(&mut self, bench: &mut Bench) {
        self.formulas(&mut bench.formulas);
        for fixture in &mut bench.fixtures {
            unplace(&mut fixture.place);
            for parameter in &mut fixture.parameters {
                unplace(&mut parameter.place);
            }
            self.reference(&mut fixture.ground);
            for drawn in &mut fixture.elements {
                unplace(&mut drawn.place);
                if let Some(at) = drawn.at.as_option_mut() {
                    unplace(&mut at.place);
                }
                match &mut drawn.kind {
                    Some(element::Kind::VoltageSource(source))
                    | Some(element::Kind::CurrentSource(source)) => {
                        self.field(&mut source.dc);
                        self.field(&mut source.ac);
                        self.field(&mut source.ac_phase);
                        match &mut source.transient {
                            Some(source::Transient::Pulse(pulse)) => {
                                for value in [
                                    &mut pulse.initial,
                                    &mut pulse.pulsed,
                                    &mut pulse.delay,
                                    &mut pulse.rise,
                                    &mut pulse.fall,
                                    &mut pulse.width,
                                    &mut pulse.period,
                                ] {
                                    self.field(value);
                                }
                            }
                            Some(source::Transient::PiecewiseLinear(waveform)) => {
                                for point in &mut waveform.points {
                                    self.field(&mut point.time);
                                    self.field(&mut point.value);
                                }
                            }
                            None => {}
                        }
                    }
                    Some(element::Kind::Resistor(passive))
                    | Some(element::Kind::Capacitor(passive))
                    | Some(element::Kind::Inductor(passive)) => self.field(&mut passive.value),
                    Some(element::Kind::Driver(driver)) => {
                        self.reference(&mut driver.child);
                        self.reference(&mut driver.input);
                    }
                    Some(element::Kind::Vcvs(controlled))
                    | Some(element::Kind::Vccs(controlled)) => self.field(&mut controlled.value),
                    // Its values in their signature's order (elements.rs).
                    Some(element::Kind::Switch(switch)) => {
                        for value in [
                            &mut switch.on,
                            &mut switch.off,
                            &mut switch.threshold,
                            &mut switch.width,
                        ] {
                            self.field(value);
                        }
                    }
                    Some(element::Kind::Dut(_)) | None => {}
                }
            }
            for wire in &mut fixture.wires {
                unplace(&mut wire.place);
                for step in &mut wire.steps {
                    unplace(&mut step.place);
                    match &mut step.kind {
                        Some(wire_step::Kind::Connection(connection)) => {
                            unplace(&mut connection.place)
                        }
                        Some(wire_step::Kind::Point(point)) => unplace(&mut point.place),
                        Some(wire_step::Kind::TrackX(_) | wire_step::Kind::TrackY(_)) | None => {}
                    }
                }
            }
            for label in &mut fixture.labels {
                unplace(&mut label.place);
                unplace(&mut label.side_place);
                match &mut label.at {
                    Some(label::At::Connection(connection)) => unplace(&mut connection.place),
                    Some(label::At::Point(point)) => unplace(&mut point.place),
                    None => {}
                }
            }
        }
        for instance in &mut bench.measurements {
            self.instance(instance);
        }
    }

    fn instance(&mut self, instance: &mut Instance) {
        unplace(&mut instance.place);
        self.reference(&mut instance.r#type);
        self.fixture_use(&mut instance.fixture);
        self.arguments(&mut instance.arguments);
        self.over(&mut instance.at);
    }

    fn arguments(&mut self, arguments: &mut [Argument]) {
        for argument in arguments {
            unplace(&mut argument.place);
            match &mut argument.value {
                Some(argument::Value::Expression(value)) => self.expression(value),
                Some(argument::Value::Reference(name)) => unplace(&mut name.place),
                Some(argument::Value::References(names)) => {
                    unplace(&mut names.place);
                    for name in &mut names.names {
                        unplace(&mut name.place);
                    }
                }
                Some(argument::Value::Flag(flag)) => unplace(&mut flag.place),
                Some(argument::Value::Expressions(values)) => {
                    unplace(&mut values.place);
                    for value in &mut values.values {
                        self.expression(value);
                    }
                }
                Some(argument::Value::SourcesFor(sf)) => {
                    unplace(&mut sf.place);
                    unplace(&mut sf.sources_place);
                    self.reference(&mut sf.group);
                    for source in &mut sf.sources {
                        unplace(&mut source.place);
                    }
                    self.reference(&mut sf.terminal);
                }
                None => {}
            }
        }
    }

    fn over<P: ProtoBox<ConditionOverride>>(
        &mut self,
        over: &mut MessageField<ConditionOverride, P>,
    ) {
        if let Some(over) = over.as_option_mut() {
            unplace(&mut over.place);
            self.reference(&mut over.corner);
        }
    }

    fn conditions<P: ProtoBox<Conditions>>(
        &mut self,
        conditions: &mut MessageField<Conditions, P>,
    ) {
        if let Some(conditions) = conditions.as_option_mut() {
            self.axes(&mut conditions.axes);
            for added in &mut conditions.added {
                self.axes(&mut added.axes);
            }
        }
    }

    fn look(&mut self, look: &mut Look) {
        self.formulas(&mut look.formulas);
        for query in &mut look.queries {
            unplace(&mut query.place);
            match &mut query.source {
                Some(query::Source::Test(name)) | Some(query::Source::Activity(name)) => {
                    unplace(&mut name.place);
                }
                Some(query::Source::Simulate(simulate)) => {
                    unplace(&mut simulate.place);
                    for measure in &mut simulate.measures {
                        unplace(&mut measure.place);
                        match &mut measure.measure {
                            Some(simulated::Measure::Instance(name)) => unplace(&mut name.place),
                            Some(simulated::Measure::Altered(altered)) => {
                                unplace(&mut altered.place);
                                self.reference(&mut altered.instance);
                                self.arguments(&mut altered.arguments);
                                for binding in &mut altered.fixture {
                                    unplace(&mut binding.place);
                                    self.field(&mut binding.value);
                                }
                                self.over(&mut altered.at);
                            }
                            Some(simulated::Measure::Written(instance)) => self.instance(instance),
                            None => {}
                        }
                        if let Some(samples) = measure.monte_carlo.as_option_mut() {
                            unplace(&mut samples.place);
                            match &mut samples.mask {
                                Some(
                                    monte_carlo::Mask::Only(found)
                                    | monte_carlo::Mask::Without(found),
                                ) => {
                                    unplace(&mut found.place);
                                    for path in &mut found.names {
                                        unplace(&mut path.place);
                                    }
                                }
                                None => {}
                            }
                        }
                        if let Some(ablation) = measure.wiring_ablation.as_option_mut() {
                            unplace(&mut ablation.place);
                            for group in &mut ablation.together {
                                unplace(&mut group.place);
                                for net in &mut group.nets {
                                    unplace(&mut net.place);
                                }
                            }
                        }
                    }
                }
                None => {}
            }
            self.conditions(&mut query.r#where);
            self.conditions(&mut query.conditions);
            self.reference(&mut query.measure);
            for column in &mut query.columns {
                unplace(&mut column.place);
                self.field(&mut column.value);
            }
            if let Some(window) = query.window.as_option_mut() {
                unplace(&mut window.place);
                self.field(&mut window.start);
                self.field(&mut window.stop);
            }
            if let Some(seeds) = query.seeds.as_option_mut() {
                unplace(&mut seeds.place);
            }
            for name in &mut query.named {
                unplace(&mut name.place);
            }
        }
    }

    fn spec(&mut self, spec: &mut Spec) {
        self.formulas(&mut spec.formulas);
        for state in &mut spec.dc_states {
            unplace(&mut state.place);
            self.fixture_use(&mut state.fixture);
            self.reference(&mut state.steered);
        }
        self.reason(&mut spec.no_dc_state);
        for activity in &mut spec.activities {
            unplace(&mut activity.place);
            self.fixture_use(&mut activity.fixture);
            self.field(&mut activity.stop);
            self.field(&mut activity.step);
            self.field(&mut activity.max_step);
            self.field(&mut activity.period);
            for port in &mut activity.steered {
                unplace(&mut port.place);
            }
        }
        self.reason(&mut spec.no_activity);
        self.reason(&mut spec.no_steering);
        for test in &mut spec.tests {
            unplace(&mut test.place);
            self.axes(&mut test.conditions);
            for added in &mut test.added {
                self.axes(&mut added.axes);
            }
            for read in &mut test.measures {
                unplace(&mut read.place);
                self.reference(&mut read.instance);
                match &mut read.population {
                    Some(measure::Population::MonteCarlo(samples)) => unplace(&mut samples.place),
                    Some(measure::Population::Gradients(cases)) => unplace(&mut cases.place),
                    None => {}
                }
            }
            for derived in &mut test.derived {
                unplace(&mut derived.place);
                self.field(&mut derived.value);
                self.axis_names(&mut derived.over);
                self.axis_names(&mut derived.per);
            }
            if let Some(after) = test.after_layout.as_option_mut() {
                unplace(&mut after.place);
                self.axes(&mut after.conditions);
                for added in &mut after.added {
                    self.axes(&mut added.axes);
                }
                unplace(&mut after.samples_place);
                for pdk in &mut after.pdks {
                    unplace(&mut pdk.place);
                }
                self.reason(&mut after.why);
            }
            if let Some(marked) = test.run_only.as_option_mut() {
                unplace(&mut marked.place);
                self.axes(&mut marked.conditions);
                for added in &mut marked.added {
                    self.axes(&mut added.axes);
                }
            }
            for expected in &mut test.expectations {
                unplace(&mut expected.place);
                self.reference(&mut expected.holds);
                self.axis_names(&mut expected.over);
                self.axis_names(&mut expected.per);
                self.field(&mut expected.value);
                for entry in &mut expected.entries {
                    unplace(&mut entry.place);
                    self.field(&mut entry.value);
                }
                match &mut expected.limit {
                    Some(expectation::Limit::AtLeast(limit))
                    | Some(expectation::Limit::AtMost(limit)) => self.expression(limit),
                    Some(expectation::Limit::Between(range)) => {
                        self.field(&mut range.low);
                        self.field(&mut range.high);
                    }
                    Some(expectation::Limit::Within(tolerance)) => {
                        self.field(&mut tolerance.target);
                        if let Some(by) = crate::band_mut(tolerance) {
                            self.expression(by);
                        }
                    }
                    Some(expectation::Limit::IsTrue(_)) | None => {}
                }
            }
        }
    }
}

/// Every place of `bench` unset, and each of its expressions, with its
/// place unset, given to `expression`.
pub(crate) fn bench(bench: &mut Bench, expression: &mut dyn FnMut(&mut Expression)) {
    Walk { expression }.bench(bench);
}

/// As [`bench`], of a spec.
pub(crate) fn spec(spec: &mut Spec, expression: &mut dyn FnMut(&mut Expression)) {
    Walk { expression }.spec(spec);
}

/// As [`bench`], of a look.
pub(crate) fn look(look: &mut Look, expression: &mut dyn FnMut(&mut Expression)) {
    Walk { expression }.look(look);
}
