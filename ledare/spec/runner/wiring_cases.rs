// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The cases of a look's `wiring_ablation(...)`, the crate `spec_wiring_cases`
//! (decisions/specs.md, "A look's wiring ablation is a population of the
//! wiring's parts, ..."): the wiring of the block under test as extracted, none
//! of it, and one case for each class of its capacitance and for each net's
//! resistance, taken out alone. `spec_runner plan --look` gives them to the
//! planner (`spec_runner::plan::Own::ablated`), and the look's program chooses
//! its calls by them, both through [`cases`], so that they name the same calls.
//!
//! - **A net and its mirror image are one side of a class,** by the symmetric and
//!   the mirrored pairs of the schematic and of each block placed in it
//!   (`flat_mirror`), as taking the wiring off one of the two alone measures the
//!   imbalance that this makes. Where the pairs contradict each other no net has
//!   an image ([`Measured::one_sided`]).
//! - **A group of nets that the look names is one side,** by its name
//!   (wiring_groups.rs).
//! - **Every capacitor is in one class,** the pair of the sides that it is
//!   between, so that the classes are all of the capacitance.
//! - **Their order** is of falling capacitance and then of names, so that the
//!   classes which `largest` keeps are the first of those without it.
//! - **A net that a loop break cuts, and its image,** keep their resistance in
//!   every case: the break finds its cut there, and to take it off the other
//!   alone would be an imbalance too. So `R` takes out what the cases `R a` do.
//! - **Nothing here is refused by the compile program,** which would end the
//!   whole stage (ledare/toolbox/ngspice/compile/ablation.rs): no case is
//!   without anything to take out, and a measure that reads a net which a case
//!   can take off the circuit is refused ([`Wiring::bare`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use buffa_descriptor::DescriptorPool;
use circuit_references::{INSIDE, MEMBERS};
use circuit_rust_proto::ledare::cards::card::Element;
use circuit_rust_proto::ledare::{Instance, Module, Netlist, module};
use flat_mirror::FlatMirror;
use reference_kinds::Kind;
use spec_format::MeasurementType;
use spec_format::model::{self, Bench, element};
use spec_look_paths::schematic_of;
use spec_lowered::{Ablated, Lowered, Refusal};
use spec_runner::BlockUnderTest;
use spec_runner::compile::wiring_ablation::Pair;
use spec_runner::compile::{Fixture, WiringAblation};
use spec_runner::conditions::NO_WIRING;
use spec_runner::plan::{inside, resolved_terminal};

#[path = "wiring_groups.rs"]
mod groups;

use groups::Named;

/// The most cases of a measure at a condition that no `largest` bounds.
pub const MOST: usize = 200;

/// What the cases are found of beside the look: the block under test that its
/// pool plans on, and its measurement types with their descriptors.
#[derive(Clone, Copy)]
pub struct Given<'a> {
    pub block: &'a BlockUnderTest,
    pub types: &'a [MeasurementType],
    pub pool: &'a DescriptorPool,
}

/// One case.
#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    /// What its simulation leaves out; none of all of the wiring, whose request
    /// is then that of the same query without the word.
    pub ablation: Option<WiringAblation>,
    /// The capacitance that it leaves out, in farads; none of one that leaves
    /// out no capacitor.
    pub farads: Option<f64>,
}

impl Case {
    pub fn name(&self) -> &str {
        case_name(self.ablation.as_ref())
    }
}

/// The name of the case that leaves `ablation` out.
pub fn case_name(ablation: Option<&WiringAblation>) -> &str {
    ablation.map_or("all wiring", |ablation| &ablation.case)
}

/// The cases of one measure, at each of its conditions.
#[derive(Clone, Debug, PartialEq)]
pub struct Measured {
    /// Each by its place, which its call's id ends in.
    pub cases: Vec<Case>,
    /// Why no net has a mirror image, where the schematic's pairs contradict
    /// each other.
    pub one_sided: Option<String>,
    /// The nets whose resistance every case keeps, each with its mirror image,
    /// `outn+outp`, as a loop break of the measure cuts one of the two.
    pub kept: Vec<String>,
}

impl Measured {
    /// Those of a block without wiring, as its schematic is.
    fn whole() -> Measured {
        Measured {
            cases: vec![Case {
                ablation: None,
                farads: None,
            }],
            one_sided: None,
            kept: Vec::new(),
        }
    }

    /// What each case leaves out, as a condition states it.
    pub fn ablations(&self) -> Vec<Option<WiringAblation>> {
        self.cases
            .iter()
            .map(|case| case.ablation.clone())
            .collect()
    }
}

/// The cases of each measure that is a wiring ablation, by its test's name and
/// its own.
pub type Cases = BTreeMap<(String, String), Measured>;

/// The cases of `lowered`'s wiring ablations, their instances those of `bench`,
/// the block's with the look's beside them (`Lowered::bench`); or why each
/// can't be planned, at its place.
pub fn cases(lowered: &Lowered, bench: &Bench, given: &Given) -> Result<Cases, Vec<Refusal>> {
    let mut found = Cases::new();
    let Some(first) = lowered.ablated.first() else {
        return Ok(found);
    };
    let wiring = Wiring::of(given.block)
        .map_err(|why| vec![(first.at, format!("the block's extracted wiring: {why}"))])?;
    let measured = |ablated: &Ablated| -> Result<Measured, Vec<Refusal>> {
        let (test, measure) = (&ablated.test, &ablated.measure);
        let refused = |why| vec![(ablated.at, format!("query {test}'s {measure}: {why}"))];
        if wiring.is_none() && ablated.together.is_empty() {
            return Ok(Measured::whole());
        }
        let (instance, dut) = placed(ablated, bench).map_err(refused)?;
        let Some(wiring) = &wiring else {
            // Before layout, its groups are refused as they would be after it.
            let schematic = (schematic_of(given.block))
                .ok_or_else(|| refused("the block has no schematic".to_string()))?;
            let named = Named::of(schematic).map_err(refused)?;
            named.groups(&ablated.together, dut)?;
            return Ok(Measured::whole());
        };
        let groups = wiring.named.groups(&ablated.together, dut)?;
        (wiring.measured(ablated, instance, dut, &groups, given)).map_err(refused)
    };
    let mut refusals = Vec::new();
    for ablated in &lowered.ablated {
        match measured(ablated) {
            Ok(measured) => {
                found.insert((ablated.test.clone(), ablated.measure.clone()), measured);
            }
            Err(refused) => refusals.extend(refused),
        }
    }
    if refusals.is_empty() {
        Ok(found)
    } else {
        Err(refusals)
    }
}

/// The instance of `bench` that `ablated` measures, and the name by which its
/// fixture places the block under test.
fn placed<'b>(
    ablated: &Ablated,
    bench: &'b Bench,
) -> Result<(&'b model::Instance, &'b str), String> {
    let instance = (bench.measurements.iter())
        .find(|instance| instance.name == ablated.instance)
        .ok_or_else(|| format!("the bench has no measurement {}", ablated.instance))?;
    let dut = (bench.fixtures.iter())
        .filter(|fixture| fixture.name == instance.fixture.fixture.name)
        .flat_map(|fixture| &fixture.elements)
        .find(|element| matches!(element.kind, Some(element::Kind::Dut(_))))
        .ok_or("its fixture places no block under test")?;
    Ok((instance, &dut.name))
}

/// What the classes are between: a net, or a net and its mirror image, by the
/// names that sign-off gives them, `outn+outp`, or a group of nets, by its name;
/// and their flat names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Side {
    name: String,
    nets: Vec<String>,
}

impl Side {
    /// Whether one of its nets is of `nets`.
    fn is_among(&self, nets: &BTreeSet<String>) -> bool {
        self.nets.iter().any(|net| nets.contains(net))
    }
}

/// The wiring of a block extracted from its layout.
struct Wiring<'a> {
    dut: &'a Fixture,
    named: Named<'a>,
    /// Each net of its schematic, by its flat name, and its side where no group has
    /// it.
    sides: BTreeMap<String, Side>,
    /// The nets that have resistance.
    resistive: BTreeSet<String>,
    /// Each capacitor, in the netlist's order: its nets and its farads.
    capacitors: Vec<([String; 2], f64)>,
    /// The nets inside that no device is on, as sign-off names them. A case that
    /// takes out their capacitors takes them off the circuit, so that nothing
    /// can read them there.
    bare: BTreeSet<String>,
    /// The ports of placed blocks on such nets, `X1.out`, as a path inside the
    /// block names each.
    bare_ports: BTreeSet<String>,
}

/// A class of capacitance, the two sides that it is between, and its farads.
type Class<'s> = ([&'s Side; 2], f64);

impl<'a> Wiring<'a> {
    /// That of `block`; none of a block that isn't extracted from its layout.
    fn of(block: &'a BlockUnderTest) -> Result<Option<Wiring<'a>>, String> {
        let Some((dut, package)) = (block.dut.as_option())
            .and_then(|dut| dut.testbench.as_option().map(|package| (dut, package)))
        else {
            return Ok(None);
        };
        let top = (package.modules.iter()).find(|module| module.name == package.top);
        let Some((module, cards)) =
            top.and_then(|top| circuit_cards::body(top).map(|cards| (top, cards)))
        else {
            return Ok(None);
        };
        let schematic = (dut.annotated.iter())
            .find(|annotated| annotated.module == module.name)
            .and_then(|annotated| annotated.schematic.as_option())
            .ok_or("it comes without its schematic, which names its nets")?;
        let wires = rc_reduction::wiring::wires(schematic, module)?;
        let named = Named::of(schematic)?;
        let mirror = &named.mirror;
        let sides: BTreeMap<String, Side> = (wires.keys())
            .map(|net| {
                // An image that the wiring doesn't have, the compile program
                // refuses.
                let image = Some(mirror.net(net)).filter(|image| wires.contains_key(*image));
                (net.clone(), side(net, image, mirror))
            })
            .collect();
        let net_of: HashMap<&str, &str> = (wires.iter())
            .flat_map(|(net, nodes)| nodes.iter().map(|node| (node.as_str(), net.as_str())))
            .collect();
        let mut capacitors = Vec::new();
        let mut held: BTreeSet<&str> = module.ports.iter().map(|port| &*port.name).collect();
        for card in &cards.cards {
            match &card.element {
                Some(Element::Capacitor(capacitor)) => {
                    let nets = [0, 1].map(|end| net_of[&*capacitor.nets[end]].to_string());
                    let farads = circuit_cards::number(&capacitor.value, 0)
                        .map_err(|error| error.to_string())?;
                    capacitors.push((nets, farads));
                }
                Some(Element::Device(device)) => {
                    held.extend(device.nets.iter().map(|node| net_of[&**node]));
                }
                Some(Element::Resistor(_)) | None => {}
            }
        }
        // A port is read at the nodes that the extraction found it at.
        let bare_ports = (dut.annotated.iter())
            .filter(|annotated| annotated.module == module.name)
            .flat_map(|annotated| &annotated.pins)
            .filter(|port| {
                let mut nodes = port.points.iter().flat_map(|point| &point.nodes);
                nodes.any(|read| (net_of.get(&*read.node)).is_some_and(|net| !held.contains(net)))
            })
            .map(|port| circuit_references::connection(&port.instance, &port.pin))
            .collect();
        Ok(Some(Wiring {
            dut,
            resistive: (wires.iter())
                .filter(|(_, nodes)| nodes.len() > 1)
                .map(|(net, _)| net.clone())
                .collect(),
            bare: (wires.keys())
                .filter(|net| !held.contains(net.as_str()))
                .map(|net| mirror.net_name(net))
                .collect(),
            bare_ports,
            sides,
            capacitors,
            named,
        }))
    }

    /// The classes of capacitance between `sides`, each net's, the largest first.
    fn classes<'s>(&self, sides: &BTreeMap<&str, &'s Side>) -> Vec<Class<'s>> {
        let mut classes: BTreeMap<[&Side; 2], f64> = BTreeMap::new();
        for (nets, farads) in &self.capacitors {
            let mut pair = [0, 1].map(|end| sides[&*nets[end]]);
            pair.sort();
            *classes.entry(pair).or_default() += farads;
        }
        let mut classes: Vec<Class> = classes.into_iter().collect();
        // Stable, so that those of one size stay in the order of their names.
        classes.sort_by(|(_, a), (_, b)| b.total_cmp(a));
        classes
    }

    /// The cases of `ablated`, which measures `instance`, whose fixture places the
    /// block as `dut`, each net of `groups` with its group; or why it can't be
    /// planned.
    fn measured(
        &self,
        ablated: &Ablated,
        instance: &model::Instance,
        dut: &str,
        groups: &BTreeMap<String, Side>,
        given: &Given,
    ) -> Result<Measured, String> {
        let measurement = (given.types.iter())
            .find(|measurement| measurement.name == instance.r#type.name)
            .ok_or_else(|| format!("the bench has no type {}", instance.r#type.name))?;
        let bound = inside(given.pool, instance, measurement)?;
        let probed = (bound.probes.iter()).map(|probe| (probe.kind, &probe.path));
        let read = (ablated.nets.iter()).map(|path| (Kind::Net, path));
        let ports = (ablated.connections.iter()).map(|path| (Kind::PartPort, path));
        for (kind, path) in probed.chain(read).chain(ports) {
            let bare = if kind == Kind::Net {
                &self.bare
            } else {
                &self.bare_ports
            };
            if (path.split_once(INSIDE)).is_some_and(|(_, inside)| bare.contains(inside)) {
                return Err(format!(
                    "it reads {}, on a net without a device, which a case without its wiring doesn't have",
                    kind.written(path)
                ));
            }
        }
        let mut broken = BTreeSet::new();
        if !bound.terminals.is_empty() {
            let testbench = testbench(self.dut, dut);
            for terminal in &bound.terminals {
                if let Some((_, net)) = resolved_terminal(&testbench, terminal)? {
                    broken.insert(net);
                }
            }
        }
        let sides: BTreeMap<&str, &Side> = (self.sides.iter())
            .map(|(net, side)| (&**net, groups.get(net).unwrap_or(side)))
            .collect();
        let every: BTreeSet<&Side> = sides.values().copied().collect();
        let (kept, joined): (Vec<&Side>, Vec<&Side>) = (every.into_iter())
            .filter(|side| side.is_among(&self.resistive))
            .partition(|side| side.is_among(&broken));
        let classes = self.classes(&sides);
        let cases = self.cases(dut, &classes, &joined, ablated.largest);
        if ablated.largest.is_none() && cases.len() > MOST {
            return Err(format!(
                "its wiring makes {} cases at each condition, {} of them classes of capacitance, more than {MOST}: state largest = 40, which keeps the 40 classes of most capacitance and takes the others out together, as C rest, or name nets that matter together as one, as together = {{\"slices\": [net(\"{dut}/mid0\"), net(\"{dut}/mid1\")]}}",
                cases.len(),
                classes.len(),
            ));
        }
        Ok(Measured {
            cases,
            one_sided: self.named.one_sided.clone(),
            kept: kept.iter().map(|side| side.name.clone()).collect(),
        })
    }

    /// The cases of a measure whose testbench places the block as `instance`:
    /// the `largest` of `classes` a case each, or all where none, and each of
    /// `joined`, which can go without its resistance.
    fn cases(
        &self,
        instance: &str,
        classes: &[Class],
        joined: &[&Side],
        largest: Option<usize>,
    ) -> Vec<Case> {
        let mut found = Measured::whole().cases;
        let mut add = |case: String, capacitance: Vec<Pair>, resistance: Vec<String>, farads| {
            // The compile program refuses a case that leaves nothing out.
            if !capacitance.is_empty() || !resistance.is_empty() {
                found.push(Case {
                    farads: (!capacitance.is_empty()).then_some(farads),
                    ablation: Some(WiringAblation {
                        instance: instance.to_string(),
                        capacitance,
                        resistance,
                        case,
                        ..Default::default()
                    }),
                });
            }
        };
        let every: Vec<String> = self.sides.keys().cloned().collect();
        let everything = if classes.is_empty() {
            Vec::new()
        } else {
            vec![Pair {
                a: every.clone(),
                b: every,
                ..Default::default()
            }]
        };
        let resistance: Vec<String> = (joined.iter())
            .flat_map(|side| side.nets.iter().cloned())
            .collect();
        let sum = |classes: &[Class]| classes.iter().map(|(_, farads)| farads).sum();
        let total: f64 = sum(classes);
        let no_wiring = NO_WIRING.to_string();
        add(no_wiring, everything.clone(), resistance.clone(), total);
        add("C".to_string(), everything, Vec::new(), total);
        add("R".to_string(), Vec::new(), resistance, 0.0);
        let apart = largest.map_or(classes.len(), |most| most.min(classes.len()));
        let (apart, rest) = classes.split_at(apart);
        for (pair, farads) in apart {
            let [a, b] = pair;
            let name = format!("C {}|{}", a.name, b.name);
            add(name, vec![between(pair)], Vec::new(), *farads);
        }
        let others = rest.iter().map(|(pair, _)| between(pair)).collect();
        add("C rest".to_string(), others, Vec::new(), sum(rest));
        for side in joined {
            let name = format!("R {}", side.name);
            add(name, Vec::new(), side.nets.clone(), 0.0);
        }
        found
    }
}

/// The capacitors between the two sides of a class.
fn between([a, b]: &[&Side; 2]) -> Pair {
    Pair {
        a: a.nets.clone(),
        b: b.nets.clone(),
        ..Default::default()
    }
}

/// `net` with its `image`, each by its flat name, which `mirror` names.
fn side(net: &str, image: Option<&str>, mirror: &FlatMirror) -> Side {
    let named: BTreeMap<String, String> = (image.into_iter().chain([net]))
        .map(|net| (mirror.net_name(net), net.to_string()))
        .collect();
    Side {
        name: (named.keys().map(String::as_str).collect::<Vec<_>>()).join(&MEMBERS.to_string()),
        nets: named.into_values().collect(),
    }
}

/// A testbench of `dut` alone, placed as `instance`, in which the walk of a
/// terminal's path finds its device.
fn testbench(dut: &Fixture, instance: &str) -> Fixture {
    let mut fixture = dut.clone();
    let package = fixture.testbench.get_or_insert_default();
    // No module is named so.
    let top = String::new();
    package.modules.push(Module {
        name: top.clone(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: vec![Instance {
                name: instance.to_string(),
                module: std::mem::replace(&mut package.top, top),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    });
    fixture
}

#[cfg(test)]
#[path = "wiring_cases_tests.rs"]
mod tests;
