// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The cut at which a break after layout splits the net of a device's
//! terminal in a block extracted from its layout
//! (decisions/netlists_and_simulation.md, "A break moves a device's terminal
//! onto a node of its own, ..."; proposals/done/loops_inside_blocks.md, "The
//! cut", the user's decision 7 of 2026-12-10): one node of the net's wiring
//! that separates every one of the device's fingers' terminals from the rest
//! of the net, every other terminal on it, a device's or the block's port, so
//! that the break moves the fingers' side onto a node of its own and the
//! circuit, rejoined at 0 V and 0 A, is the extracted circuit exactly; or a
//! refusal, where no such node is.
//!
//! - **The fingers** are the cards that the block's places name as the
//!   device's (`Place.device` and `Place.instance`), and of each its
//!   terminal: a gate is the card's gate, and a drain or a source the card's
//!   drain or source on the schematic terminal's net, as the extraction may
//!   swap a finger's drain and source.
//! - **The net's wiring** is a graph of the net's nodes, those that the
//!   extraction names after it (`net_names::net`), and of the elements
//!   between two of them: its resistors, and its capacitors, which are
//!   parallel paths at AC too. A capacitor to another net is a parasitic of
//!   the node that it is on, and stays on it.
//! - **A cut at a node** splits it: the fingers' terminals on it, and the
//!   ends on it of the elements that lead to the fingers' side, move onto
//!   the break's node, and everything else stays on it, the net's side. A
//!   cut at a wire, one element, is the cut at that element's end on the
//!   net's side, which moves that end alone; so every cut is a node's.
//! - **Which cut:** the one nearest the terminal, whose device side holds the
//!   fewest nodes of the wiring, a tie going to the node first by name. That
//!   is normally where the device's strap meets the net, so the strap's
//!   resistance is on the device's side; where every finger sits on one node,
//!   it is that node itself.
//! - **Its refusals:** a finger's mapping missing or ambiguous, naming the
//!   place and the finger; another device's terminal on the node of a
//!   finger's, as a dummy shares a finger's diffusion, naming them; the
//!   fingers reaching the rest of the net by two paths of its wiring that
//!   share no node, naming them; and the fingers' terminals reaching nothing
//!   else of their net. Where no cut is, a refusal names what to break
//!   instead: the device's other terminals that a cut separates, off the
//!   block's supplies, as the loop through the device passes them; or, where
//!   none is, a terminal of another device on the loop. A break needs one
//!   node or wire that carries the loop, Tian's critical wire at the scale of
//!   one net, and a gate is no better where the gate's own net has none, as
//!   at a mirror whose fingers interleave with another's.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;

use circuit_rust_proto::ledare::cards::{Card, card};
use circuit_rust_proto::ledare::{Cards, Module, Package, module, port};
use ledare_literals::quoted;
use sim_compile_terminal::Pin;

/// Where a break after layout splits its net: the node that it splits, the
/// terminals that move off it onto the break's node, and the device's side
/// of the wiring.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut {
    /// The terminal's net, as the flat schematic names it (`cm`, `XX1.mid`).
    pub net: String,
    /// The node that the cut splits, the net's side of the break, which
    /// keeps its name and every terminal on it but those that move.
    pub node: String,
    /// The terminals that move from `node` onto the break's node, the
    /// device's side, each a card's position among the module's cards and
    /// its terminal's among the card's nets, in their order: the fingers'
    /// own terminals on `node`, and the ends on it of the elements of the
    /// net's wiring that lead to the fingers' side.
    pub moved: Vec<(usize, usize)>,
    /// The nodes of the net's wiring on the device's side, which stay as
    /// they are, by name.
    pub device_side: Vec<String>,
}

/// Another terminal of the device that a refusal suggests in its place: its
/// pin, and the node of its net that a cut splits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instead {
    pub pin: Pin,
    pub node: String,
}

/// Why a break after layout finds no cut, as its refusal names it. Each
/// refusal where no cut is names the device and the pin broken, and the
/// device's other terminals that a cut separates, off the block's supplies
/// (`instead`), none where there are none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A finger's mapping missing or ambiguous: its words, which name the
    /// place and the finger.
    Mapping(String),
    /// Another terminal than the fingers' own on the node of a finger's
    /// terminal, as a dummy shares a finger's diffusion: each such node, by
    /// name, with what is on it.
    Shared {
        device: String,
        pin: Pin,
        nodes: Vec<(String, Vec<String>)>,
        instead: Vec<Instead>,
    },
    /// The fingers reach the rest of the net by paths of its wiring that
    /// share no node, which no one node separates: the net, and two of the
    /// paths, each in words.
    Parallel {
        device: String,
        pin: Pin,
        net: String,
        paths: Vec<String>,
        instead: Vec<Instead>,
    },
    /// The fingers' terminals reach no other terminal of their net through
    /// its wiring: the net.
    Unreached {
        device: String,
        pin: Pin,
        net: String,
        instead: Vec<Instead>,
    },
}

/// What a refusal of `device` where no cut is suggests: the device's
/// terminals of `instead`, which the loop through the device passes and a
/// cut separates; or, where there are none, another device's terminal.
fn instead_words(device: &str, instead: &[Instead]) -> String {
    if instead.is_empty() {
        return format!(
            "no other terminal of {device}'s off the block's supplies has a cut either, so the \
             break needs a terminal of another device on the loop, whose fingers meet the rest \
             of their net at one node, as a break needs one node or wire that carries the loop, \
             Tian's critical wire at the scale of one net"
        );
    }
    let each: Vec<String> = instead
        .iter()
        .map(|other| {
            format!(
                "{device}'s {}, whose net a cut splits at {}",
                other.pin.word(),
                other.node
            )
        })
        .collect();
    let (is, its) = if each.len() == 1 {
        ("it is", "its")
    } else {
        ("each is", "each one's")
    };
    format!(
        "break instead at {}: {is} on the loop through {device}, and {its} fingers meet the \
         rest of their net at that one node",
        each.join(", or at ")
    )
}

/// The most items that a refusal lists of one place, the rest counted.
const LISTED: usize = 6;

/// `items` as a refusal lists them, joined by commas, the last by "and",
/// the first [`LISTED`] of many and the number of the rest.
fn listed(items: &[String]) -> String {
    let shown: Vec<&str> = items.iter().take(LISTED).map(String::as_str).collect();
    let rest = items.len() - shown.len();
    match (shown.as_slice(), rest) {
        ([], _) => String::new(),
        ([one], 0) => (*one).to_string(),
        (_, 0) => format!(
            "{} and {}",
            shown[..shown.len() - 1].join(", "),
            shown[shown.len() - 1]
        ),
        (_, rest) => format!("{} and {rest} more", shown.join(", ")),
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Mapping(words) => f.write_str(words),
            Refusal::Shared {
                device,
                pin,
                nodes,
                instead,
            } => {
                let each: Vec<String> = nodes
                    .iter()
                    .map(|(node, on)| format!("on {node}, {}", listed(on)))
                    .collect();
                write!(
                    f,
                    "{device}'s {} doesn't break after layout: another terminal is on a node of \
                     its fingers', as a dummy shares a finger's diffusion, so that no node or \
                     wire of the net's wiring separates the fingers from it: {}; {}",
                    pin.word(),
                    each.join("; "),
                    instead_words(device, instead)
                )
            }
            Refusal::Parallel {
                device,
                pin,
                net,
                paths,
                instead,
            } => write!(
                f,
                "{device}'s {} doesn't break after layout: its fingers reach the rest of {net} \
                 by paths of its wiring that share no node, so that no one node or wire of \
                 {net} carries the loop: {}; {}",
                pin.word(),
                paths.join("; and "),
                instead_words(device, instead)
            ),
            Refusal::Unreached {
                device,
                pin,
                net,
                instead,
            } => write!(
                f,
                "{device}'s {} doesn't break after layout: its fingers' terminals reach no \
                 other terminal of {net} through its wiring, which joins them to nothing else of \
                 their net, so that no loop passes them; {}",
                pin.word(),
                instead_words(device, instead)
            ),
        }
    }
}

/// A terminal on a node of the net other than a finger's own: a card's
/// terminal, its position among the cards and its terminal's among its
/// nets, or the block's port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Other<'a> {
    Card(usize, usize),
    Port(&'a str),
}

/// The words of a MOSFET's terminal at `position` of an extracted card's
/// nets.
fn terminal_word(position: usize) -> &'static str {
    match position {
        0 => "drain",
        1 => "gate",
        2 => "source",
        _ => "body",
    }
}

/// The net, as the module's names state it, and the module's cards and
/// fingers, which a refusal reads to name what it found.
struct Named<'a> {
    cards: &'a [Card],
    /// The schematic device that each card is a finger of, by the places.
    fingers_of: HashMap<&'a str, &'a str>,
    /// The schematic's MOSFETs' cells, of which a card that no place names
    /// is a dummy.
    mosfet_cells: BTreeSet<String>,
}

impl Named<'_> {
    /// `other` in a refusal's words.
    fn other(&self, other: Other<'_>) -> String {
        let (at, position) = match other {
            Other::Port(port) => return format!("the block's port {port}"),
            Other::Card(at, position) => (at, position),
        };
        let found = &self.cards[at];
        match &found.element {
            Some(card::Element::Device(device)) => {
                let four = device.nets.len() == 4;
                if let Some(of) = self.fingers_of.get(found.name.as_str())
                    && four
                {
                    format!(
                        "{}'s {}, a finger of {of}",
                        found.name,
                        terminal_word(position)
                    )
                } else if four && self.mosfet_cells.contains(&device.cell) {
                    format!(
                        "{}'s {}, a dummy's, which no place names",
                        found.name,
                        terminal_word(position)
                    )
                } else {
                    format!(
                        "terminal {} of {}, a {}",
                        position + 1,
                        found.name,
                        device.cell
                    )
                }
            }
            Some(card::Element::Resistor(ideal)) => {
                let to = ideal
                    .nets
                    .iter()
                    .enumerate()
                    .find(|(end, _)| *end != position)
                    .map_or("", |(_, net)| net.as_str());
                format!("{}, a resistor to {to}", found.name)
            }
            Some(card::Element::Capacitor(_)) | None => found.name.clone(),
        }
    }
}

/// The net's wiring: its nodes, by name, each its position; the elements
/// between two of them; and on each node, the fingers' terminals and the
/// other terminals.
struct Wiring<'a> {
    names: Vec<&'a str>,
    /// Of each node, its neighbours, each with the position of the card of
    /// the element between them.
    neighbours: Vec<Vec<(usize, usize)>>,
    fingers: Vec<Vec<(usize, usize)>>,
    others: Vec<Vec<Other<'a>>>,
}

impl Wiring<'_> {
    /// Whether node `node` holds a finger's terminal.
    fn holds_finger(&self, node: usize) -> bool {
        !self.fingers[node].is_empty()
    }

    /// Whether node `node` holds another terminal.
    fn holds_other(&self, node: usize) -> bool {
        !self.others[node].is_empty()
    }

    /// The device's side of a cut at `node`: every node that a finger's
    /// node other than `node` reaches without passing `node`; none where
    /// one of them holds another terminal, which the cut wouldn't separate.
    fn device_side(&self, node: usize) -> Option<Vec<usize>> {
        let mut seen = vec![false; self.names.len()];
        seen[node] = true;
        let mut queue: VecDeque<usize> = VecDeque::new();
        for (at, _) in self.fingers.iter().enumerate() {
            if at != node && self.holds_finger(at) {
                seen[at] = true;
                queue.push_back(at);
            }
        }
        let mut side = Vec::new();
        while let Some(at) = queue.pop_front() {
            if self.holds_other(at) {
                return None;
            }
            side.push(at);
            for &(next, _) in &self.neighbours[at] {
                if !seen[next] {
                    seen[next] = true;
                    queue.push_back(next);
                }
            }
        }
        side.sort_unstable();
        Some(side)
    }
}

/// The cut at which a break of `pin` of `device`, a schematic MOSFET's path
/// in `schematic` (`M11`, `X1/M3`), splits its net in `module`, a module of
/// cards extracted from a layout of `schematic`, whose fingers `places`
/// name, each a card's name and the schematic device that it is a finger
/// of (`Place.instance` and `Place.device`), none where the block has no
/// places; or why there is none. Where no cut is, the refusal names the
/// device's other terminals that a cut separates ([`Instead`]), but those
/// on a port of the block's of a supply or ground, which carry no loop.
pub fn cut(
    module: &Module,
    schematic: &Package,
    places: Option<&[(&str, &str)]>,
    device: &str,
    pin: Pin,
) -> Result<Cut, Refusal> {
    let mut refused = match search(module, schematic, places, device, pin) {
        Ok(found) => return Ok(found),
        Err(refused) => refused,
    };
    if let Refusal::Shared { instead, .. }
    | Refusal::Parallel { instead, .. }
    | Refusal::Unreached { instead, .. } = &mut refused
    {
        let supplies: BTreeSet<&str> = schematic
            .modules
            .iter()
            .filter(|found| found.name == schematic.top)
            .flat_map(|top| &top.ports)
            .filter(|found| {
                matches!(
                    found.role.as_known(),
                    Some(port::Role::SUPPLY | port::Role::GROUND)
                )
            })
            .map(|found| found.name.as_str())
            .collect();
        *instead = Pin::ALL
            .into_iter()
            .filter(|other| *other != pin)
            .filter_map(|other| {
                let found = search(module, schematic, places, device, other).ok()?;
                (!supplies.contains(found.net.as_str())).then_some(Instead {
                    pin: other,
                    node: found.node,
                })
            })
            .collect();
    }
    Err(refused)
}

/// Who maps a device's fingers, which its refusals name and which pins it
/// takes of a drain or a source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Finder {
    /// A break's cut, which refuses a finger whose drain and source are both
    /// on the terminal's net.
    Break,
    /// A look's meter, which refuses too a drain or a source of a device
    /// whose drain and source share a net, which no finger's pins tell
    /// apart.
    Meter,
    /// A voltage's reading, which takes both channel pins of every finger as
    /// a drain or a source of a device whose drain and source share a net, as
    /// they can't be told apart.
    Reading,
}

/// What the mapping of a schematic device's fingers finds in a module of
/// cards: its cards, the terminal's net as the flat schematic names it, the
/// flat schematic's nets, the names that a refusal reads, and the fingers'
/// terminals,
/// each its card's position among the cards and its terminal's among the
/// card's nets.
struct Mapped<'a> {
    cards: &'a [Card],
    net: String,
    flat_nets: HashSet<String>,
    named: Named<'a>,
    fingers: BTreeSet<(usize, usize)>,
}

/// The fingers of the terminal at `position` of `device`, a schematic
/// MOSFET's path in `schematic`, among its terminals, drain, gate, source
/// and body (0 to 3), in `module`, a module of cards extracted from a layout
/// of `schematic`, whose fingers `places` name, each a card's name and the
/// schematic device that it is a finger of (`Place.instance` and
/// `Place.device`), none where the block has no places: a finger's gate and
/// body by their position in its card, each on the device's net; its drain
/// or source by net, the one of its channel's two on the terminal's net, as
/// an extraction swaps some fingers' drain and source, and of a reading, of a
/// device whose drain and source share a net, both. Or why its mapping is
/// missing or ambiguous, naming the place and the finger; and, of a meter, of
/// a drain or a source of a device whose drain and source share a net, that
/// no finger's pins tell them apart.
fn mapped<'a>(
    module: &'a Module,
    schematic: &Package,
    places: Option<&'a [(&'a str, &'a str)]>,
    device: &str,
    position: usize,
    finder: Finder,
) -> Result<Mapped<'a>, String> {
    // Who finds the fingers, as a refusal names it.
    let (who, finder_word) = match finder {
        Finder::Break => ("a break after layout", "the break"),
        Finder::Meter => ("a meter after layout", "the meter"),
        Finder::Reading => ("a reading after layout", "the reading"),
    };
    let word = terminal_word(position);
    let Some(module::Body::Cards(cards)) = &module.body else {
        return Err(format!(
            "{} isn't a module of cards, a block extracted from its layout",
            module.name
        ));
    };
    let cards: &[Card] = &cards.cards;
    let Some(places) = places else {
        return Err(format!(
            "{}, a block extracted from its layout, carries no places of its fingers \
             (`Annotated.places`), by which {who} finds the cards that are {device}'s fingers",
            module.name
        ));
    };
    let schematic_words =
        |raised: net_names::Raised| format!("the schematic of {}: {}", module.name, raised.words);
    let devices = net_names::schematic_devices_with_paths(schematic).map_err(schematic_words)?;
    let Some(found) = devices.iter().find(|found| found.path == device) else {
        return Err(format!(
            "the schematic of {} has no device {}",
            module.name,
            quoted(device)
        ));
    };
    let Some(net) = found.device.nets.get(position).cloned() else {
        return Err(format!(
            "{device} of the schematic of {} has no {word}",
            module.name
        ));
    };
    let nets = &found.device.nets;
    // A drain or a source of a device whose drain and source share a net:
    // every finger has both on the net, which a meter asks told apart, and
    // which a reading takes both of.
    let shared = matches!(position, 0 | 2) && nets.first() == nets.get(2);
    if finder == Finder::Meter && shared {
        return Err(format!(
            "{device}'s drain and source are both on {net}, so that a finger's channel pin on it \
             may be either, which the extraction doesn't say"
        ));
    }
    let flat_nets = net_names::flat_nets(schematic).map_err(schematic_words)?;
    let named = Named {
        cards,
        fingers_of: places.iter().map(|(card, of)| (*card, *of)).collect(),
        mosfet_cells: net_names::mosfet_cells(schematic).into_iter().collect(),
    };

    // The fingers, each its card's position and its terminal's.
    let mut of_card: HashMap<&str, Vec<&str>> = HashMap::new();
    for &(card_name, of) in places {
        of_card.entry(card_name).or_default().push(of);
    }
    let at_card: HashMap<&str, usize> = cards
        .iter()
        .enumerate()
        .map(|(at, found)| (found.name.as_str(), at))
        .collect();
    let mut fingers: BTreeSet<(usize, usize)> = BTreeSet::new();
    let reads_both = finder == Finder::Reading && shared;
    let mut seen_cards: BTreeSet<&str> = BTreeSet::new();
    for &(card_name, of) in places {
        if of != device || !seen_cards.insert(card_name) {
            continue;
        }
        // Each refusal names the place, `Place.instance` of the finger.
        let place = format!("the place of {device}'s finger {card_name}");
        let ofs = &of_card[card_name];
        if ofs.len() > 1 {
            return Err(format!(
                "{} places of {} name {card_name} (`Place.instance`), as a finger of {}, so \
                 which device it is a finger of isn't known",
                ofs.len(),
                module.name,
                listed(&ofs.iter().map(|of| (*of).to_string()).collect::<Vec<_>>())
            ));
        }
        let Some(&at) = at_card.get(card_name) else {
            return Err(format!(
                "{place} (`Place.instance`) names a card that {} lacks",
                module.name
            ));
        };
        let card_nets = match &cards[at].element {
            Some(card::Element::Device(found)) if found.nets.len() == 4 => &found.nets,
            _ => {
                return Err(format!(
                    "{place} (`Place.instance`) names no MOSFET's card of four terminals"
                ));
            }
        };
        let net_of = |node: &str| net_names::net(node, &flat_nets);
        let at_terminal = match position {
            // A gate and a body by their position.
            1 | 3 => {
                let node = &card_nets[position];
                if net_of(node) != net {
                    return Err(format!(
                        "{place} names a card whose {word} is on {node}, a node of {}, where \
                         {device}'s {word} is on {net}",
                        net_of(node)
                    ));
                }
                position
            }
            // A drain or a source by net.
            _ => {
                let on: Vec<usize> = [0, 2]
                    .into_iter()
                    .filter(|&channel| net_of(&card_nets[channel]) == net)
                    .collect();
                if reads_both {
                    if on.len() != 2 {
                        return Err(format!(
                            "{place} names a card with {} of its drain and its source on {net}, \
                             where both of {device}'s are",
                            if on.is_empty() { "neither" } else { "one" }
                        ));
                    }
                    fingers.insert((at, 0));
                    fingers.insert((at, 2));
                    continue;
                }
                match on.as_slice() {
                    [channel] => *channel,
                    [] => {
                        return Err(format!(
                            "{place} names a card with neither its drain nor its source on \
                             {net}, where {device}'s {word} is"
                        ));
                    }
                    _ => {
                        return Err(format!(
                            "{place} names a card with both its drain and its source on {net}, \
                             so which of them is {device}'s {word} isn't known"
                        ));
                    }
                }
            }
        };
        fingers.insert((at, at_terminal));
    }
    if fingers.is_empty() {
        return Err(format!(
            "no place of {}, a block extracted from its layout, names a card as a finger of \
             {device} (`Place.device`), so {finder_word} finds none of its fingers",
            module.name
        ));
    }
    Ok(Mapped {
        cards,
        net,
        flat_nets,
        named,
        fingers,
    })
}

/// The pins of the fingers of the terminal at `position` of `device`, a
/// MOSFET's drain, gate, source or body (0 to 3), in `module`, a module of
/// cards extracted from a layout of `schematic`, whose fingers `places`
/// name, as a break after layout finds them ([`cut`]), each its card's
/// position among the cards and its terminal's among the card's nets, in
/// their order: what a look's meter after layout meters
/// (proposals/done/looks.md, "A device's terminal current"). Refuses what the
/// break's mapping refuses, and a drain or a source of a device whose drain
/// and source share a net, which no finger's pins tell apart.
pub fn fingers(
    module: &Module,
    schematic: &Package,
    places: Option<&[(&str, &str)]>,
    device: &str,
    position: usize,
) -> Result<Vec<(usize, usize)>, String> {
    Ok(
        mapped(module, schematic, places, device, position, Finder::Meter)?
            .fingers
            .into_iter()
            .collect(),
    )
}

/// The pins of the fingers of the terminal at `position` of `device`, a
/// MOSFET's drain, gate or source (0 to 2), in `module`, a module of cards
/// extracted from a layout of `schematic`, whose fingers `places` name, as a
/// break after layout finds them ([`cut`]), each its card's position among
/// the cards and its terminal's among the card's nets, in their order: the
/// occurrences of the terminal whose voltages a reading after layout takes
/// the mean of (proposals/done/names_and_terminals.md, "A terminal of several
/// units"). A drain or a source of a device whose drain and source share a
/// net is both channel pins of every finger, which no finger's pins tell
/// apart. Refuses what the break's mapping refuses.
pub fn reading_fingers(
    module: &Module,
    schematic: &Package,
    places: Option<&[(&str, &str)]>,
    device: &str,
    position: usize,
) -> Result<Vec<(usize, usize)>, String> {
    Ok(
        mapped(module, schematic, places, device, position, Finder::Reading)?
            .fingers
            .into_iter()
            .collect(),
    )
}

/// The cut of [`cut`], or why there is none, of no suggestion.
fn search(
    module: &Module,
    schematic: &Package,
    places: Option<&[(&str, &str)]>,
    device: &str,
    pin: Pin,
) -> Result<Cut, Refusal> {
    let Mapped {
        cards,
        net,
        flat_nets,
        named,
        fingers,
        ..
    } = mapped(
        module,
        schematic,
        places,
        device,
        pin.position(),
        Finder::Break,
    )
    .map_err(Refusal::Mapping)?;

    // The net's wiring.
    let is_on = |node: &str| -> bool { net_names::net(node, &flat_nets) == net };
    let mut nodes: BTreeSet<&str> = BTreeSet::new();
    for found in cards {
        let nets: &[String] = match &found.element {
            Some(card::Element::Device(device)) => &device.nets,
            Some(card::Element::Resistor(ideal) | card::Element::Capacitor(ideal)) => &ideal.nets,
            None => &[],
        };
        nodes.extend(nets.iter().map(String::as_str).filter(|node| is_on(node)));
    }
    nodes.extend(
        module
            .ports
            .iter()
            .map(|port| port.name.as_str())
            .filter(|port| is_on(port)),
    );
    let index: BTreeMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(at, node)| (*node, at))
        .collect();
    let count = index.len();
    let mut wiring = Wiring {
        names: nodes.iter().copied().collect(),
        neighbours: vec![Vec::new(); count],
        fingers: vec![Vec::new(); count],
        others: vec![Vec::new(); count],
    };
    for (at, found) in cards.iter().enumerate() {
        match &found.element {
            Some(card::Element::Resistor(ideal) | card::Element::Capacitor(ideal)) => {
                let ends: Vec<Option<usize>> = ideal
                    .nets
                    .iter()
                    .map(|node| index.get(node.as_str()).copied())
                    .collect();
                let resistor = matches!(found.element, Some(card::Element::Resistor(_)));
                match ends.as_slice() {
                    [Some(a), Some(b)] => {
                        if a != b {
                            wiring.neighbours[*a].push((*b, at));
                            wiring.neighbours[*b].push((*a, at));
                        }
                    }
                    // A capacitor to another net is a parasitic of its
                    // node; a resistor to one carries current off the net,
                    // as a device's terminal does.
                    _ if resistor => {
                        for (position, end) in ends.iter().enumerate() {
                            if let Some(end) = end {
                                wiring.others[*end].push(Other::Card(at, position));
                            }
                        }
                    }
                    _ => {}
                }
            }
            Some(card::Element::Device(found)) => {
                for (position, node) in found.nets.iter().enumerate() {
                    let Some(&end) = index.get(node.as_str()) else {
                        continue;
                    };
                    if fingers.contains(&(at, position)) {
                        wiring.fingers[end].push((at, position));
                    } else {
                        wiring.others[end].push(Other::Card(at, position));
                    }
                }
            }
            None => {}
        }
    }
    for port in &module.ports {
        if let Some(&end) = index.get(port.name.as_str()) {
            wiring.others[end].push(Other::Port(&port.name));
        }
    }

    // Another device's terminal on a finger's node, which no node or wire
    // separates from it.
    let shared: Vec<(String, Vec<String>)> = (0..count)
        .filter(|&at| wiring.holds_finger(at))
        .filter_map(|at| {
            let on: Vec<String> = wiring.others[at]
                .iter()
                .filter(|other| matches!(other, Other::Card(..)))
                .map(|other| named.other(*other))
                .collect();
            (!on.is_empty()).then(|| (wiring.names[at].to_string(), on))
        })
        .collect();
    if !shared.is_empty() {
        return Err(Refusal::Shared {
            device: device.to_string(),
            pin,
            nodes: shared,
            instead: Vec::new(),
        });
    }

    // What the fingers reach of the wiring.
    let mut reached = vec![false; count];
    let mut queue: VecDeque<usize> = (0..count).filter(|&at| wiring.holds_finger(at)).collect();
    for &at in &queue {
        reached[at] = true;
    }
    while let Some(at) = queue.pop_front() {
        for &(next, _) in &wiring.neighbours[at] {
            if !reached[next] {
                reached[next] = true;
                queue.push_back(next);
            }
        }
    }
    if !(0..count).any(|at| reached[at] && wiring.holds_other(at)) {
        return Err(Refusal::Unreached {
            device: device.to_string(),
            pin,
            net,
            instead: Vec::new(),
        });
    }

    // The cut nearest the terminal: the fewest nodes on its device's side,
    // a tie to the node first by name, the order of their positions.
    let mut best: Option<(usize, Vec<usize>)> = None;
    for at in (0..count).filter(|&at| reached[at]) {
        let Some(side) = wiring.device_side(at) else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|(_, held)| side.len() < held.len())
        {
            best = Some((at, side));
        }
    }
    let Some((node, side)) = best else {
        return Err(Refusal::Parallel {
            device: device.to_string(),
            pin,
            paths: parallel(&wiring, &named),
            net,
            instead: Vec::new(),
        });
    };
    let on_side: BTreeSet<usize> = side.iter().copied().collect();
    let mut moved: Vec<(usize, usize)> = wiring.fingers[node].clone();
    for &(next, at) in &wiring.neighbours[node] {
        if !on_side.contains(&next) {
            continue;
        }
        let ends: &[String] = match &cards[at].element {
            Some(card::Element::Resistor(ideal) | card::Element::Capacitor(ideal)) => &ideal.nets,
            _ => &[],
        };
        if let Some(position) = ends.iter().position(|end| end == wiring.names[node]) {
            moved.push((at, position));
        }
    }
    moved.sort_unstable();
    moved.dedup();
    Ok(Cut {
        node: wiring.names[node].to_string(),
        net,
        moved,
        device_side: side
            .iter()
            .map(|&at| wiring.names[at].to_string())
            .collect(),
    })
}

/// Two paths of `wiring` that share no node, each from a finger's node to
/// a node that holds another terminal, in words, as a refusal names them:
/// augmenting paths of a flow of one through each node, from the fingers'
/// nodes to the others', which reaches two wherever no one node separates
/// them (Menger's theorem).
fn parallel(wiring: &Wiring<'_>, named: &Named<'_>) -> Vec<String> {
    let count = wiring.names.len();
    // Each node a way in, 2n, and a way out, 2n + 1, one apart; the source
    // and the sink after them.
    let (source, sink) = (2 * count, 2 * count + 1);
    let mut to: Vec<usize> = Vec::new();
    let mut capacity: Vec<i32> = Vec::new();
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); 2 * count + 2];
    let mut edge = |from: usize, into: usize| {
        out[from].push(to.len());
        to.push(into);
        capacity.push(1);
        out[into].push(to.len());
        to.push(from);
        capacity.push(0);
    };
    for at in 0..count {
        edge(2 * at, 2 * at + 1);
        if wiring.holds_finger(at) {
            edge(source, 2 * at);
        }
        if wiring.holds_other(at) {
            edge(2 * at + 1, sink);
        }
        let mut next: Vec<usize> = wiring.neighbours[at].iter().map(|(n, _)| *n).collect();
        next.sort_unstable();
        next.dedup();
        for n in next {
            edge(2 * at + 1, 2 * n);
        }
    }
    let mut flows = 0;
    while flows < 2 {
        let mut came: Vec<Option<usize>> = vec![None; 2 * count + 2];
        let mut queue = VecDeque::from([source]);
        while let Some(at) = queue.pop_front() {
            if at == sink {
                break;
            }
            for &e in &out[at] {
                let next = to[e];
                if capacity[e] > 0 && came[next].is_none() && next != source {
                    came[next] = Some(e);
                    queue.push_back(next);
                }
            }
        }
        if came[sink].is_none() {
            break;
        }
        let mut at = sink;
        while let Some(e) = came[at] {
            capacity[e] -= 1;
            capacity[e ^ 1] += 1;
            at = to[e ^ 1];
        }
        flows += 1;
    }
    // Each path, from the source along the edges that carry flow: an
    // original edge, of an even index, whose capacity is spent.
    let mut paths = Vec::new();
    let mut spent = vec![false; to.len()];
    let carrying = |at: usize, spent: &[bool], capacity: &[i32]| {
        out[at]
            .iter()
            .copied()
            .find(|&e| e.is_multiple_of(2) && capacity[e] == 0 && !spent[e])
    };
    while let Some(first) = carrying(source, &spent, &capacity) {
        spent[first] = true;
        let mut walked: Vec<usize> = Vec::new();
        let mut at = to[first];
        while at != sink {
            if at.is_multiple_of(2) {
                walked.push(at / 2);
            }
            let Some(e) = carrying(at, &spent, &capacity) else {
                break;
            };
            spent[e] = true;
            at = to[e];
        }
        paths.push(path_words(wiring, named, &walked));
    }
    paths
}

/// The path `walked`, nodes of `wiring` from a finger's to another
/// terminal's, in words: from the fingers' terminals on its first node, by
/// an element to each next, to what its last holds.
fn path_words(wiring: &Wiring<'_>, named: &Named<'_>, walked: &[usize]) -> String {
    let Some((&first, _)) = walked.split_first() else {
        return String::new();
    };
    let fingers: Vec<String> = wiring.fingers[first]
        .iter()
        .map(|&(at, position)| format!("{}'s {}", named.cards[at].name, terminal_word(position)))
        .collect();
    let mut words = format!("from {} on {}", listed(&fingers), wiring.names[first]);
    for pair in walked.windows(2) {
        let by = wiring.neighbours[pair[0]]
            .iter()
            .filter(|(next, _)| *next == pair[1])
            .map(|(_, at)| named.cards[*at].name.as_str())
            .min()
            .unwrap_or_default();
        words.push_str(&format!(", by {by} to {}", wiring.names[pair[1]]));
    }
    let last = walked[walked.len() - 1];
    let others: Vec<String> = wiring.others[last]
        .iter()
        .map(|other| named.other(*other))
        .collect();
    words.push_str(&format!(", which holds {}", listed(&others)));
    words
}

/// `cards` with the terminals that `cut` moves on the break's node, `node`.
pub fn apply(cards: &mut Cards, cut: &Cut, node: &str) {
    for &(at, position) in &cut.moved {
        let nets = match &mut cards.cards[at].element {
            Some(card::Element::Device(device)) => &mut device.nets,
            Some(card::Element::Resistor(ideal) | card::Element::Capacitor(ideal)) => {
                &mut ideal.nets
            }
            None => continue,
        };
        nets[position] = node.to_string();
    }
}

#[cfg(test)]
#[path = "cut_tests.rs"]
mod tests;
