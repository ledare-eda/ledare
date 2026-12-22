// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the surroundings of a block that a cell places could change of its
//! matched groups' rules, and the shapes and placements around it that a
//! measurement of them reads, found without flattening the cell
//! (proposals/done/hierarchical_matching.md, step 4): the crate
//! `matching_surroundings`.
//!
//! The bounds of what each cell draws, its own and below it, by layer, and
//! the shapes near a rectangle, in the order and with the identity that
//! `Tree::flat` gives them, are [`bounds`]', which reads nothing of
//! matching's. This chooses the layers, the rectangles and the placements
//! left out, of the trigger table of the proposal's step 4, for each
//! instance `H` of the top: the shapes of the top's own and of its other
//! instances, at every level, which may change a rule of a group inside
//! `H`'s box, `B_H` ([`Interference`]); and the shapes and placements of
//! all but a placement inside `H` that a measurement in that placement's
//! frame reads ([`Surroundings::conductors`], [`Surroundings::wells`] and
//! [`Surroundings::devices`]). Which rules each fact reopens, and what is
//! measured then, is the report's.

use std::collections::{HashMap, HashSet};

use cell_tree::{Flat, Overflow, Tree};
use circuit_rust_proto::ledare::{Instance, Module, module};
use geometry::Rect;
use matching_measures::{METALS, UNDER_METALS, WELL_REACH_NM};
use pdk_rust_proto::ledare::LayoutRules;

#[path = "surroundings_bounds.rs"]
pub mod bounds;

use bounds::{Bounds, EVERYWHERE, Layers, PlacedCell, Query};

/// The layer of the n-wells (fingers.py's).
pub const NWELL: &str = "nwell";
/// The layers of a transistor's diffusion and its gates (cell.proto).
const DIFFUSION: &str = "diff";
const POLY: &str = "poly";

/// What the shapes outside an instance `H` of the top, the top's own and
/// its other instances' at every level, are where `H`'s shapes are, of the
/// proposal's trigger table: what may change a rule of a group inside `H`.
/// `B_H` is the box of `H`'s shapes in the top; "meets" includes a shared
/// edge or corner (`Rect::meets`), "overlaps" shares area
/// (`Rect::overlaps`). An instance that draws nothing has no box, and none
/// of these but `aliased`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Interference {
    /// The metal layers, of `METALS` in its order, on which a shape
    /// overlaps `B_H` (`metal_layers(H)`): the same metal reads those over
    /// its units, the no MIM above `MIM`'s.
    pub metal_layers: Vec<&'static str>,
    /// Whether a shape of `METALS` or `UNDER_METALS` overlaps `B_H`.
    pub under: bool,
    /// Whether the top's netlist joins two of `H`'s ports to one net.
    pub aliased: bool,
    /// Whether an n-well meets `B_H` grown by `WELL_REACH_NM`
    /// (`nwell_halo(H)`).
    pub nwell_halo: bool,
    /// Whether a shape of a device, on diffusion, poly, a resistor's body
    /// or a capacitor's top plate, meets `B_H` (`device_overlap(H)`): a
    /// dummy's too, as its shapes are on those layers.
    pub device_overlap: bool,
    /// Whether a shape on diffusion, poly or a cut to diffusion meets `B_H`.
    pub active: bool,
}

impl Interference {
    /// `under_or_alias(H)`: a conductor over or under `B_H`, or ports
    /// joined where `unrelated`, `H`'s own no unrelated conductors found
    /// some (a shortfall or crossings), as joining two of its nets can
    /// only make fewer of them unrelated.
    pub fn under_or_alias(&self, unrelated: bool) -> bool {
        self.under || (self.aliased && unrelated)
    }

    /// `active_fallback(H)`: active shapes at `B_H`, or ports joined where
    /// `contacts`, a group of `H`'s transistors asks for the same contact
    /// positions, as two diffusions that touch join where their nets do.
    pub fn active_fallback(&self, contacts: bool) -> bool {
        self.active || (self.aliased && contacts)
    }
}

/// A tree's bounds, with the layers that matching's rules read of each
/// kind, of a PDK's layout rules, and whether the top's netlist joins two
/// ports of each of its instances.
pub struct Surroundings<'t> {
    bounds: Bounds<'t>,
    /// Each of `METALS`, by itself, in its order.
    metals: Vec<(&'static str, Layers)>,
    conductors: Layers,
    wells: Layers,
    devices: Layers,
    active: Layers,
    aliased: Vec<bool>,
}

impl<'t> Surroundings<'t> {
    /// The surroundings of `tree`, whose top's module and its netlist are
    /// `modules`', the last module of each name, and whose PDK's layout
    /// rules `rules` give its resistors' bodies, its capacitors' top plates
    /// and its cuts to diffusion; an overflow where `Tree::flat` gives one.
    pub fn new(
        tree: &'t Tree,
        modules: &HashMap<&str, &Module>,
        rules: &LayoutRules,
    ) -> Result<Surroundings<'t>, Overflow> {
        let bounds = Bounds::of(tree)?;
        let metals = (METALS.iter())
            .map(|&metal| (metal, bounds.layers([metal])))
            .collect();
        let conductors = bounds.layers(METALS.iter().chain(&UNDER_METALS).copied());
        let wells = bounds.layers([NWELL]);
        let devices = bounds.layers(
            [DIFFUSION, POLY]
                .into_iter()
                .chain(rules.resistors.iter().map(|r| r.body.as_str()))
                .chain(rules.capacitors.iter().map(|c| c.plate.as_str())),
        );
        let active = bounds.layers(
            [DIFFUSION, POLY].into_iter().chain(
                (rules.cuts.iter())
                    .filter(|c| c.below.iter().any(|b| b == DIFFUSION))
                    .map(|c| c.name.as_str()),
            ),
        );
        let instances = match modules.get(tree.name(0)).and_then(|m| m.body.as_ref()) {
            Some(module::Body::Netlist(netlist)) => netlist.instances.as_slice(),
            _ => &[],
        };
        let aliased = port_aliases(tree, instances.iter());
        Ok(Surroundings {
            bounds,
            metals,
            conductors,
            wells,
            devices,
            active,
            aliased,
        })
    }

    /// The bounds that the surroundings read.
    pub fn bounds(&self) -> &Bounds<'t> {
        &self.bounds
    }

    /// What the shapes outside the top's instance at `instance` are where
    /// its shapes are.
    pub fn of(&self, instance: usize) -> Interference {
        let aliased = self.aliased[instance];
        let Some(placed) = self.bounds.placed(instance) else {
            return Interference {
                aliased,
                ..Interference::default()
            };
        };
        let outside = [instance];
        let any = |layers: &Layers, region: Rect, overlap: bool| {
            self.bounds.any(&Query {
                region,
                overlap,
                layers,
                excluding: Some(&outside),
            })
        };
        let (metal_layers, under) = self.over(placed, &outside);
        Interference {
            metal_layers,
            under,
            aliased,
            nwell_halo: any(&self.wells, halo(placed), false),
            device_overlap: any(&self.devices, placed, false),
            active: any(&self.active, placed, false),
        }
    }

    /// The metal layers, of `METALS` in its order, on which a shape of all
    /// but the placement at `excluding` and below it overlaps `region`, and
    /// whether any shape of `METALS` or `UNDER_METALS` does: `Interference`'s
    /// `metal_layers` and `under` of a region inside a placement's box, a
    /// group's array, which a rule of the metal over or under its units
    /// reads alone.
    pub fn over(&self, region: Rect, excluding: &[usize]) -> (Vec<&'static str>, bool) {
        let any = |layers: &Layers| {
            self.bounds.any(&Query {
                region,
                overlap: true,
                layers,
                excluding: Some(excluding),
            })
        };
        let metal_layers = (self.metals.iter())
            .filter(|(_, layers)| any(layers))
            .map(|(metal, _)| *metal)
            .collect();
        (metal_layers, any(&self.conductors))
    }

    /// Every shape of `METALS` and `UNDER_METALS` that meets `region`, the
    /// placement's own and its surroundings', as `Tree::flat` gives them:
    /// what a measurement along a placement's frame reads of the
    /// conductors, `region` the frame's box, each clipped to it.
    pub fn conductors_at(&self, region: Rect) -> Vec<Flat> {
        self.bounds.shapes(&Query {
            region,
            overlap: false,
            layers: &self.conductors,
            excluding: None,
        })
    }

    /// Every n-well of the tree, as `Tree::flat` gives them, in its order:
    /// what numbers the wells' connected parts as a reading of the whole
    /// tree numbers them.
    pub fn every_well(&self) -> Vec<Flat> {
        self.bounds.shapes(&Query {
            region: EVERYWHERE,
            overlap: false,
            layers: &self.wells,
            excluding: None,
        })
    }

    /// The shapes of `METALS` and `UNDER_METALS` that overlap `region`, of
    /// all but the placement at `excluding` and below it, as `Tree::flat`
    /// gives them: what the same metal, the no MIM above and the no
    /// unrelated conductors read of a placement's surroundings, `region`
    /// its box.
    pub fn conductors(&self, region: Rect, excluding: &[usize]) -> Vec<Flat> {
        self.bounds.shapes(&Query {
            region,
            overlap: true,
            layers: &self.conductors,
            excluding: Some(excluding),
        })
    }

    /// Every n-well of all but the placement at `excluding` and below it,
    /// as `Tree::flat` gives them: what the well edges and the same well
    /// read of a placement's surroundings, whose wells' outlines and joins
    /// any n-well may change.
    pub fn wells(&self, excluding: &[usize]) -> Vec<Flat> {
        self.bounds.shapes(&Query {
            region: EVERYWHERE,
            overlap: false,
            layers: &self.wells,
            excluding: Some(excluding),
        })
    }

    /// The placements of all but the one at `excluding` and below it whose
    /// own shapes of devices meet `region`, in `Tree::flat`'s order: whose
    /// fingers and units the compactness and a passive group's end dummies
    /// read of a placement's surroundings, `region` its box.
    pub fn devices(&self, region: Rect, excluding: &[usize]) -> Vec<PlacedCell> {
        self.bounds.cells(&Query {
            region,
            overlap: false,
            layers: &self.devices,
            excluding: Some(excluding),
        })
    }
}

/// `rect` grown by `WELL_REACH_NM` on every side, held within 64 bits.
fn halo(rect: Rect) -> Rect {
    Rect::new(
        rect.x0.saturating_sub(WELL_REACH_NM),
        rect.y0.saturating_sub(WELL_REACH_NM),
        rect.x1.saturating_add(WELL_REACH_NM),
        rect.y1.saturating_add(WELL_REACH_NM),
    )
}

/// Index the netlist once, then look up each placement in drawing order.
/// As in `cell_tree::Nets`, the last instance of each name and the last
/// connection of each port win. An empty net joins nothing.
fn port_aliases<'a>(tree: &Tree, instances: impl Iterator<Item = &'a Instance>) -> Vec<bool> {
    let by_name: HashMap<_, _> = instances.map(|i| (i.name.as_str(), i)).collect();
    tree.cells()[0]
        .instances
        .iter()
        .map(|i| {
            by_name
                .get(i.name.as_str())
                .is_some_and(|placed| aliased(placed))
        })
        .collect()
}

fn aliased(placed: &Instance) -> bool {
    let nets: HashMap<&str, &str> = (placed.connections.iter())
        .map(|c| (c.port.as_str(), c.net.as_str()))
        .collect();
    let mut seen: HashSet<&str> = HashSet::new();
    nets.values()
        .any(|net| !net.is_empty() && !seen.insert(net))
}

#[cfg(test)]
#[path = "surroundings_tests.rs"]
mod tests;
