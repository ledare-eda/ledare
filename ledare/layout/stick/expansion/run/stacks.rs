// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which of a wire's joins open as stepped via stacks (stepped.rs).

use stick_frontend::variant::Side;

use super::super::stepped;
use super::accesses::site_access;
use super::ends::Ends;
use super::facing::Facing;
use super::pairs::Pairs;
use super::spines::Rises;
use super::takes::Takes;
use super::{Construction, Expander, Made, Part, Plan, SteppedSlots, middle};
use crate::contacts::layer_of;

/// A join of a wire's that opens as a stepped via stack, by its index among
/// what the run takes, and its construction's name.
pub(super) struct Stack {
    pub join: usize,
    pub site: String,
}

impl Stack {
    /// Its lower via's slot.
    pub fn low_via(&self) -> String {
        constructions::slot_name(&self.site, "low_via")
    }

    /// Its upper via's slot, on the run.
    pub fn high_via(&self) -> String {
        constructions::slot_name(&self.site, "high_via")
    }
}

impl Expander<'_> {
    /// Each join that escapes from its row to a track two metals or more
    /// above its contact's metal, of no pair and taken once by the run,
    /// that opens as a stepped via stack (stepped.rs): where another net's
    /// wire on the contact's metal crosses its escape, or a pass opens it
    /// for its symmetry's sake, but where one keeps it plain. One that could
    /// open but doesn't keeps its plain via, whose name maps to its
    /// construction's (`Expander::stepped_plain`).
    pub(super) fn open_stacks(
        &mut self,
        takes: &Takes,
        rises: &Rises,
        facing: &Facing,
        pairs: &Pairs,
    ) -> Vec<Stack> {
        let run = takes.run;
        let taken = &takes.taken;
        let mut stacks = Vec::new();
        let (Some(_), Some(track)) = (run.wire, run.track) else {
            return stacks;
        };
        let has_fixed_stop = !run.to.is_empty()
            || run
                .items
                .iter()
                .flat_map(|(_, ps)| ps)
                .any(|p| matches!(p, Part::Column(_) | Part::End(_) | Part::Rail(..)));
        for (k, t) in taken.iter().enumerate() {
            let layer = layer_of(t.contact);
            let has_run_span = has_fixed_stop
                || taken
                    .iter()
                    .enumerate()
                    .any(|(j, other)| j != k && middle(other) != middle(t));
            let eligible = has_run_span
                && t.side.is_some()
                && t.foot.is_none()
                && pairs.of(k).is_none()
                && !facing.aligned.contains_key(&k)
                && !takes.in_brackets(k)
                && !rises.first.contains_key(&k)
                && !facing.pin_groups.contains(&takes.group_of(t))
                && !takes.twice.iter().any(|(_, u)| *u == k)
                && self.stack_mid(layer, &run.layer).is_some()
                && !self.facts.resistance_critical.contains(&t.net)
                && (t.gate || !self.excepted(t));
            if !eligible {
                continue;
            }
            let site = stepped::site_name(&run.name, &t.contact.name);
            let opens = !self.aligned.demote.contains(&site)
                && (self.aligned.promote.contains(&site)
                    || self.stack_crowded(t.band, track, &run.net, layer));
            if !opens {
                let via = format!("{}/{}.via", run.name, t.contact.name);
                self.stepped_plain.insert(via, Some(site));
                continue;
            }
            let stack = Stack { join: k, site };
            if self.claim(&stack.site, t.range)
                && self.claim(&stack.low_via(), t.range)
                && self.claim(&stack.high_via(), t.range)
            {
                stacks.push(stack);
            }
        }
        stacks
    }

    /// The via slots of `stacks` on the run that `takes` their joins, each
    /// with its metals.
    pub(super) fn stepped_slots(&self, takes: &Takes, stacks: &[Stack]) -> Vec<SteppedSlots> {
        stacks
            .iter()
            .map(|stack| {
                let bottom = layer_of(takes.taken[stack.join].contact).to_string();
                let mid = self
                    .stack_mid(&bottom, &takes.run.layer)
                    .expect("an eligible stack has a middle metal");
                SteppedSlots {
                    low: stack.low_via(),
                    high: stack.high_via(),
                    bottom,
                    mid,
                }
            })
            .collect()
    }

    /// Records each stepped via stack of the run of `plan`, which the
    /// constructions make a site of the graph once every statement is written
    /// (stepped.rs): its upper via lands between two nodes, of `ends`, of one
    /// straight run of the run as `made`. `envelope` is that of the wire's
    /// other contacts' accesses.
    pub(super) fn write_stacks(
        &mut self,
        plan: &Plan,
        made: &Made,
        ends: &Ends,
        envelope: &[String],
    ) {
        let run = plan.takes.run;
        for (s, stack) in plan.stacks.iter().enumerate() {
            let t = &plan.takes.taken[stack.join];
            let Some((left, right)) = ends.around(Construction::Stack(s)) else {
                continue;
            };
            if !made.one_run_holds(&left, &right) {
                let message = format!(
                    "the stack of vias of one of {} lands on {} between {left} and {right}, but \
                     no straight run of it holds both, as the lowering finds them: a fault of \
                     the expansion's",
                    t.set, run.words
                );
                self.fail(t.range, message);
                continue;
            }
            let layer = layer_of(t.contact).to_string();
            let Some(mid) = self.stack_mid(&layer, &run.layer) else {
                continue;
            };
            self.stepped.push(stepped::Stepped {
                site: stack.site.clone(),
                net: run.net.clone(),
                pin: t.contact.name.clone(),
                origin_pin: self.origin_pin(t),
                range: t.range,
                set: t.set.clone(),
                bottom: layer,
                mid,
                top: run.layer.clone(),
                track: (left, right),
                below: t.side == Some(Side::Up),
                access: site_access(t, envelope),
                words: run.words.clone(),
            });
        }
    }
}
