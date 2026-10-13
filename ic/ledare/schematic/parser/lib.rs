//! Parser for ASCII schematic drawings.
//!
//! A drawing is text in which element names (`MP`, `R1`) are connected by
//! wires (`-`, `|`, `/`, `\`, `*`, `+`, `x`) and labeled nets (`[vdd]`). Pins
//! are identified by lower-case labels next to an element's name (`gMP`, `MPd`)
//! or by pin lists (`X1(a y vdd)`). The parser finds which pin of which element
//! is on which net. It knows nothing about devices or sizes.
//!
//! The syntax is described in ic/ledare/docs/schematic_syntax.md. This is a
//! port of retone's C++ `CircuitBuilder` (dsp/circuit/ascii_schematic).
//!
//! # How connectivity is computed
//!
//! Each character cell of the drawing has eight connection points, one per
//! direction:
//!
//! ```text
//!   0 1 2
//!   3   4
//!   5 6 7
//! ```
//!
//! Points facing each other in adjacent cells are always joined (for example
//! point 4 of a cell and point 3 of the cell to its right). A wire character
//! joins points within its own cell: `-` joins 3 and 4, `+` joins 1 with 6 and
//! 3 with 4 but not the two pairs with each other, and `*` joins all eight.
//! Nets are the connected sets of points, kept in a union-find structure.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

#[cfg(test)]
mod tests;

/// Connectivity of a drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connectivity {
    /// Sorted by name.
    pub elements: Vec<Element>,
    /// Names of labeled nets, sorted.
    pub labeled_nets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub name: String,
    /// In pin order.
    pub pins: Vec<Pin>,
    /// 1-based position of the element's name.
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub name: String,
    /// None if the pin is not connected.
    pub net: Option<String>,
}

/// A problem with a drawing. Positions are 1-based; 0 means unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub line: usize,
    pub column: usize,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            write!(f, "{}", self.message)
        } else {
            write!(f, "{}:{}: {}", self.line, self.column, self.message)
        }
    }
}

impl std::error::Error for ParseError {}

type Result<T> = std::result::Result<T, ParseError>;

fn error_at(message: impl Into<String>, x: usize, y: usize) -> ParseError {
    ParseError {
        message: message.into(),
        line: y + 1,
        column: x + 1,
    }
}

/// Pin names of elements, in pin order.
pub type PinNames = HashMap<String, Vec<String>>;

/// Parses `drawing`. Elements without an entry in `pin_names` have pins named
/// "a", "b", ... in pin order.
pub fn parse(drawing: &str, pin_names: &PinNames) -> Result<Connectivity> {
    let mut grid = Grid::new(drawing)?;
    grid.process_wires()?;
    let labels = grid.find_labels()?;
    grid.process_net_labels(&labels.nets)?;
    grid.process_elements(&labels, pin_names)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    TopLeft = 0,
    Top = 1,
    TopRight = 2,
    Left = 3,
    Right = 4,
    BottomLeft = 5,
    Bottom = 6,
    BottomRight = 7,
}

const DIRECTIONS: usize = 8;

const ALL_DIRECTIONS: [Direction; DIRECTIONS] = [
    Direction::TopLeft,
    Direction::Top,
    Direction::TopRight,
    Direction::Left,
    Direction::Right,
    Direction::BottomLeft,
    Direction::Bottom,
    Direction::BottomRight,
];

fn is_lowercase(c: u8) -> bool {
    c.is_ascii_lowercase()
}

fn is_alphanumeric(c: u8) -> bool {
    c.is_ascii_alphanumeric()
}

fn is_uppercase_or_digit(c: u8) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit()
}

/// A union-find (disjoint set) structure with path compression and union by
/// size.
struct DisjointSet {
    parent: Vec<usize>,
    size: Vec<usize>,
}

impl DisjointSet {
    fn new(len: usize) -> Self {
        DisjointSet {
            parent: (0..len).collect(),
            size: vec![1; len],
        }
    }

    fn find(&mut self, mut node: usize) -> usize {
        let mut root = node;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        while self.parent[node] != root {
            let next = self.parent[node];
            self.parent[node] = root;
            node = next;
        }
        root
    }

    fn union(&mut self, a: usize, b: usize) {
        let (mut a, mut b) = (self.find(a), self.find(b));
        if a == b {
            return;
        }
        if self.size[a] < self.size[b] {
            std::mem::swap(&mut a, &mut b);
        }
        self.parent[b] = a;
        self.size[a] += self.size[b];
    }
}

/// A run of characters on one line: an element name, a net label or a pin
/// label.
#[derive(Clone, Debug)]
struct Label {
    name: String,
    y: usize,
    /// The cell that connects to the label. Equal to `start_x`, except for
    /// labels in a pin list, which connect at the list's opening parenthesis.
    x: usize,
    start_x: usize,
    /// One past the last character.
    end_x: usize,
    in_pin_list: bool,
}

struct Labels {
    elements: Vec<Label>,
    nets: Vec<Label>,
    pins: Vec<Label>,
}

struct Grid {
    width: usize,
    height: usize,
    cells: Vec<u8>,
    nets: DisjointSet,
    /// Whether a connection point is part of a wire.
    has_net: Vec<bool>,
}

impl Grid {
    fn new(drawing: &str) -> Result<Self> {
        let lines: Vec<&str> = drawing.split('\n').collect();
        for (y, line) in lines.iter().enumerate() {
            if let Some((x, c)) = line.chars().enumerate().find(|(_, c)| !c.is_ascii()) {
                return Err(error_at(format!("non-ASCII character '{c}'"), x, y));
            }
        }
        let width = lines.iter().map(|line| line.len()).max().unwrap_or(0);
        let height = lines.len();
        let mut cells = vec![b' '; width * height];
        for (y, line) in lines.iter().enumerate() {
            cells[y * width..y * width + line.len()].copy_from_slice(line.as_bytes());
        }
        let points = width * height * DIRECTIONS;
        let mut grid = Grid {
            width,
            height,
            cells,
            nets: DisjointSet::new(points),
            has_net: vec![false; points],
        };
        grid.join_adjacent_points();
        Ok(grid)
    }

    fn cell(&self, x: usize, y: usize) -> u8 {
        self.cells[x + y * self.width]
    }

    fn in_bounds(&self, x: isize, y: isize) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height
    }

    fn point(&self, x: usize, y: usize, direction: Direction) -> usize {
        (x + y * self.width) * DIRECTIONS + direction as usize
    }

    /// Joins the facing connection points of adjacent cells.
    ///
    /// Letters only connect to each other horizontally, as parts of one word.
    /// Pin labels act as wire junctions, so without this rule a label touching
    /// another vertically or diagonally (as `s` above `b` in a compact MOSFET
    /// symbol) would silently short the two pins. This differs from retone's
    /// C++ parser.
    fn join_adjacent_points(&mut self) {
        let pairs = [
            (Direction::TopLeft, -1, -1, Direction::BottomRight),
            (Direction::Top, 0, -1, Direction::Bottom),
            (Direction::TopRight, 1, -1, Direction::BottomLeft),
            (Direction::Left, -1, 0, Direction::Right),
        ];
        for y in 0..self.height {
            for x in 0..self.width {
                for (inner, dx, dy, outer) in pairs {
                    let (x2, y2) = (x as isize + dx, y as isize + dy);
                    if self.in_bounds(x2, y2) {
                        let (x2u, y2u) = (x2 as usize, y2 as usize);
                        let letters = is_alphanumeric(self.cell(x, y))
                            && is_alphanumeric(self.cell(x2u, y2u));
                        if letters && dy != 0 {
                            continue;
                        }
                        let a = self.point(x, y, inner);
                        let b = self.point(x2 as usize, y2 as usize, outer);
                        self.nets.union(a, b);
                    }
                }
            }
        }
    }

    /// Joins two connection points within a cell, as a wire does.
    fn join_internal(&mut self, x: usize, y: usize, a: Direction, b: Direction) {
        let (a, b) = (self.point(x, y, a), self.point(x, y, b));
        self.nets.union(a, b);
        self.has_net[a] = true;
        self.has_net[b] = true;
    }

    fn join_all(&mut self, x: usize, y: usize) {
        for pair in ALL_DIRECTIONS.windows(2) {
            self.join_internal(x, y, pair[0], pair[1]);
        }
    }

    /// Whether the cell is next to a letter or digit on the same line.
    fn in_word(&self, x: usize, y: usize) -> bool {
        (x > 0 && is_alphanumeric(self.cell(x - 1, y)))
            || (x + 1 < self.width && is_alphanumeric(self.cell(x + 1, y)))
    }

    fn process_wires(&mut self) -> Result<()> {
        use Direction::*;
        for y in 0..self.height {
            for x in 0..self.width {
                match self.cell(x, y) {
                    b'-' | b'(' => self.join_internal(x, y, Left, Right),
                    b'|' => self.join_internal(x, y, Top, Bottom),
                    b'/' => self.join_internal(x, y, TopRight, BottomLeft),
                    b'\\' => self.join_internal(x, y, TopLeft, BottomRight),
                    b'+' => {
                        self.join_internal(x, y, Left, Right);
                        self.join_internal(x, y, Top, Bottom);
                    }
                    // A lone x is a crossing of diagonal wires; an x in a
                    // word (e.g. the pin label "xin") is a letter.
                    b'x' if !self.in_word(x, y) => {
                        self.join_internal(x, y, TopLeft, BottomRight);
                        self.join_internal(x, y, TopRight, BottomLeft);
                    }
                    c if c == b'*' || c == b'[' || c == b']' || is_lowercase(c) => {
                        self.join_all(x, y)
                    }
                    c if c == b' ' || c == b')' || is_alphanumeric(c) => {}
                    c => {
                        return Err(error_at(
                            format!("unexpected character '{}'", c as char),
                            x,
                            y,
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Reads a pin list such as the `(a y vdd)` of `X1(a y vdd)`. `x` is the
    /// column after the opening parenthesis. Returns the number of characters
    /// up to and including the closing parenthesis.
    fn process_pin_list(&self, x: usize, y: usize, pins: &mut Vec<Label>) -> Result<usize> {
        let mut name_start = x;
        for i in x..self.width {
            let c = self.cell(i, y);
            let mut save = |end: usize| {
                if name_start < end {
                    let name = String::from_utf8_lossy(
                        &self.cells[name_start + y * self.width..end + y * self.width],
                    )
                    .into_owned();
                    pins.push(Label {
                        name,
                        y,
                        // The labels connect where the list does: at the
                        // opening parenthesis, next to the element.
                        x: x - 1,
                        start_x: name_start,
                        end_x: end,
                        in_pin_list: true,
                    });
                }
            };
            match c {
                b')' => {
                    save(i);
                    return Ok(i + 1 - x);
                }
                b'(' => return Err(error_at("nested parenthesis", i, y)),
                b' ' => {
                    save(i);
                    name_start = i + 1;
                }
                c if is_lowercase(c) => {}
                c => {
                    return Err(error_at(
                        format!("unexpected character '{}' in pin list", c as char),
                        i,
                        y,
                    ));
                }
            }
        }
        Err(error_at("unmatched opening parenthesis", x - 1, y))
    }

    fn text(&self, start: usize, end: usize, y: usize) -> String {
        String::from_utf8_lossy(&self.cells[start + y * self.width..end + y * self.width])
            .into_owned()
    }

    fn label(&self, start: usize, end: usize, y: usize) -> Label {
        Label {
            name: self.text(start, end, y),
            y,
            x: start,
            start_x: start,
            end_x: end,
            in_pin_list: false,
        }
    }

    fn find_labels(&self) -> Result<Labels> {
        let mut labels = Labels {
            elements: Vec::new(),
            nets: Vec::new(),
            pins: Vec::new(),
        };
        for y in 0..self.height {
            let mut x = 0;
            while x < self.width {
                let c = self.cell(x, y);
                let net_label = match c {
                    b']' => return Err(error_at("unmatched closing bracket", x, y)),
                    b')' => return Err(error_at("unmatched closing parenthesis", x, y)),
                    b'(' => {
                        if x + 1 == self.width {
                            return Err(error_at("opening parenthesis at the end of a line", x, y));
                        }
                        x += self.process_pin_list(x + 1, y, &mut labels.pins)? + 1;
                        continue;
                    }
                    b'[' => true,
                    // Digits at the start of a name are not part of the name.
                    c if !is_alphanumeric(c) || c.is_ascii_digit() => {
                        x += 1;
                        continue;
                    }
                    _ => false,
                };
                let start = if net_label { x + 1 } else { x };
                let mut end = start;
                while end < self.width && is_alphanumeric(self.cell(end, y)) {
                    end += 1;
                }
                if net_label {
                    if end == self.width {
                        return Err(error_at("unmatched opening bracket", x, y));
                    } else if self.cell(end, y) != b']' {
                        return Err(error_at("net label with a non-alphanumeric name", x, y));
                    } else if start == end {
                        return Err(error_at("net label with an empty name", x, y));
                    }
                    labels.nets.push(self.label(start, end, y));
                    x = end + 1;
                    continue;
                }
                // Lower-case letters before and after an element's name are
                // pin labels.
                let (original_start, original_end) = (start, end);
                let (mut start, mut end) = (start, end);
                while start < end && is_lowercase(self.cell(start, y)) {
                    start += 1;
                }
                while start < end && is_lowercase(self.cell(end - 1, y)) {
                    end -= 1;
                }
                if start != original_start {
                    labels.pins.push(self.label(original_start, start, y));
                }
                if end != original_end {
                    labels.pins.push(self.label(end, original_end, y));
                }
                if let Some(i) = (start..end).find(|&i| !is_uppercase_or_digit(self.cell(i, y))) {
                    return Err(error_at(
                        format!(
                            "element name '{}' contains lower case letters",
                            self.text(original_start, original_end, y)
                        ),
                        i,
                        y,
                    ));
                }
                if end < self.width && self.cell(end, y) == b']' {
                    return Err(error_at("unmatched closing bracket", end, y));
                }
                if start != end {
                    labels.elements.push(self.label(start, end, y));
                }
                x = original_end;
            }
        }
        // A lone "x" is a crossing of diagonal wires, not a pin label.
        labels.pins.retain(|label| label.name != "x");
        Ok(labels)
    }

    fn process_net_labels(&mut self, nets: &[Label]) -> Result<()> {
        for label in nets {
            for x in label.start_x..label.end_x {
                self.join_all(x, label.y);
            }
        }
        // Labels with the same name are the same net.
        let mut first: HashMap<&str, usize> = HashMap::new();
        for label in nets {
            let point = self.point(label.start_x, label.y, Direction::Top);
            match first.get(label.name.as_str()) {
                Some(&other) => self.nets.union(point, other),
                None => {
                    first.insert(&label.name, point);
                }
            }
        }
        // Labels with different names must not be connected.
        let mut names_by_root: BTreeMap<usize, &str> = BTreeMap::new();
        for label in nets {
            let root = self
                .nets
                .find(self.point(label.start_x, label.y, Direction::Top));
            if let Some(&other) = names_by_root.get(&root) {
                if other != label.name {
                    let (a, b) = if other < label.name.as_str() {
                        (other, label.name.as_str())
                    } else {
                        (label.name.as_str(), other)
                    };
                    return Err(error_at(
                        format!("net has multiple names: {a} and {b}"),
                        label.start_x - 1,
                        label.y,
                    ));
                }
            } else {
                names_by_root.insert(root, &label.name);
            }
        }
        Ok(())
    }

    fn pin_number(&self, element: &str, label: &Label, pin_names: &PinNames) -> Result<usize> {
        match pin_names.get(element) {
            Some(names) => names
                .iter()
                .position(|name| *name == label.name)
                .ok_or_else(|| {
                    error_at(
                        format!(
                            "element {element} has no pin '{}' (its pins are: {})",
                            label.name,
                            names.join(", ")
                        ),
                        label.start_x,
                        label.y,
                    )
                }),
            None => {
                let bytes = label.name.as_bytes();
                if bytes.len() != 1 {
                    return Err(error_at(
                        format!(
                            "pin label '{}' of element {element} must have one letter, \
                             as the element's pin names are not declared",
                            label.name
                        ),
                        label.start_x,
                        label.y,
                    ));
                }
                Ok((bytes[0] - b'a') as usize)
            }
        }
    }

    fn process_elements(&mut self, labels: &Labels, pin_names: &PinNames) -> Result<Connectivity> {
        // For each cell, the indices of the pin labels covering it. A pin
        // list's opening parenthesis is covered by all labels of the list.
        let mut pin_label_map: Vec<Vec<usize>> = vec![Vec::new(); self.width * self.height];
        for (i, label) in labels.pins.iter().enumerate() {
            pin_label_map[label.x + label.y * self.width].push(i);
            for x in label.start_x..label.end_x {
                if x != label.x {
                    pin_label_map[x + label.y * self.width].push(i);
                }
            }
        }
        // Which element each pin label was used by.
        let mut used_pin_labels: Vec<Option<usize>> = vec![None; labels.pins.len()];
        // For each cell, the last element connected through it, so that a
        // star touching an element in several places counts once.
        let mut connected_cells: Vec<Option<usize>> = vec![None; self.width * self.height];

        let mut seen: BTreeSet<&str> = BTreeSet::new();
        // Per element: pin slots holding a net (root point), or None.
        let mut element_pins: Vec<Vec<Option<usize>>> = Vec::new();

        for (index, element) in labels.elements.iter().enumerate() {
            if !seen.insert(&element.name) {
                return Err(error_at(
                    format!("element {} appears more than once", element.name),
                    element.start_x,
                    element.y,
                ));
            }
            let mut connections = Connections {
                labeled: Vec::new(),
                unlabeled: Vec::new(),
            };
            let (start, end, y) = (
                element.start_x as isize,
                element.end_x as isize,
                element.y as isize,
            );
            use Direction::*;
            let mut probes = vec![(start - 1, y, Right), (end, y, Left)];
            for i in start..end {
                probes.extend([
                    (i, y - 1, Bottom),
                    (i, y + 1, Top),
                    (i - 1, y - 1, BottomRight),
                    (i + 1, y - 1, BottomLeft),
                    (i - 1, y + 1, TopRight),
                    (i + 1, y + 1, TopLeft),
                ]);
            }
            for (x, y, direction) in probes {
                if !self.in_bounds(x, y) {
                    continue;
                }
                let (x, y) = (x as usize, y as usize);
                let point = self.point(x, y, direction);
                if !self.has_net[point] {
                    continue;
                }
                let cell = x + y * self.width;
                if connected_cells[cell] == Some(index) {
                    continue;
                }
                connected_cells[cell] = Some(index);
                if pin_label_map[cell].is_empty() {
                    let root = self.nets.find(point);
                    connections.unlabeled.push(root);
                    continue;
                }
                for &label_index in &pin_label_map[cell] {
                    let label = &labels.pins[label_index];
                    if label.in_pin_list && direction != Left {
                        return Err(error_at(
                            format!(
                                "element {} connects to pin label '{}' of a pin list; \
                                 a pin list must directly follow the element's name",
                                element.name, label.name
                            ),
                            label.start_x,
                            label.y,
                        ));
                    }
                    if let Some(other) = used_pin_labels[label_index]
                        && other != index
                    {
                        return Err(error_at(
                            format!(
                                "pin label '{}' is used by multiple elements: {} and {}",
                                label.name, labels.elements[other].name, element.name
                            ),
                            label.start_x,
                            label.y,
                        ));
                    }
                    used_pin_labels[label_index] = Some(index);
                    let number = self.pin_number(&element.name, label, pin_names)?;
                    if connections.labeled.len() <= number {
                        connections.labeled.resize(number + 1, None);
                    }
                    if let Some(other) = connections.labeled[number]
                        && other != label_index
                    {
                        return Err(error_at(
                            format!(
                                "pin '{}' of element {} is labeled more than once",
                                label.name, element.name
                            ),
                            label.start_x,
                            label.y,
                        ));
                    }
                    connections.labeled[number] = Some(label_index);
                }
            }
            element_pins.push(self.assign_pins(&connections, labels));
        }

        if let Some(i) = used_pin_labels.iter().position(Option::is_none) {
            let label = &labels.pins[i];
            return Err(error_at(
                format!("pin label '{}' is not next to an element", label.name),
                label.start_x,
                label.y,
            ));
        }

        self.connectivity(labels, pin_names, &element_pins)
    }

    /// Orders an element's connections into pin slots: labeled connections
    /// take their pin's slot, and unlabeled ones fill the free slots in the
    /// order they were found.
    fn assign_pins(&mut self, connections: &Connections, labels: &Labels) -> Vec<Option<usize>> {
        let mut slots: Vec<Option<usize>> = connections
            .labeled
            .iter()
            .map(|label_index| {
                label_index.map(|i| {
                    let label = &labels.pins[i];
                    self.nets
                        .find(self.point(label.start_x, label.y, Direction::Top))
                })
            })
            .collect();
        let mut next = 0;
        for &net in &connections.unlabeled {
            while next < slots.len() && slots[next].is_some() {
                next += 1;
            }
            if next == slots.len() {
                slots.push(None);
            }
            slots[next] = Some(net);
            next += 1;
        }
        slots
    }

    fn connectivity(
        &mut self,
        labels: &Labels,
        pin_names: &PinNames,
        element_pins: &[Vec<Option<usize>>],
    ) -> Result<Connectivity> {
        // Name every net: by its label if it has one, otherwise after the
        // alphabetically first pin on it.
        let mut net_names: HashMap<usize, String> = HashMap::new();
        for label in &labels.nets {
            let root = self
                .nets
                .find(self.point(label.start_x, label.y, Direction::Top));
            net_names.insert(root, label.name.clone());
        }

        let mut elements = Vec::new();
        for (element, slots) in labels.elements.iter().zip(element_pins) {
            let names: Vec<String> = match pin_names.get(&element.name) {
                Some(names) => {
                    if slots.len() > names.len() {
                        return Err(error_at(
                            format!(
                                "element {} has {} connections but only {} pins ({}); \
                                 label the pins",
                                element.name,
                                slots.len(),
                                names.len(),
                                names.join(", ")
                            ),
                            element.start_x,
                            element.y,
                        ));
                    }
                    names.clone()
                }
                None => (0..slots.len())
                    .map(|i| char::from(b'a' + i as u8).to_string())
                    .collect(),
            };
            let pins = names
                .iter()
                .enumerate()
                .map(|(i, name)| (name.clone(), slots.get(i).copied().flatten()))
                .collect::<Vec<_>>();
            elements.push((element, pins));
        }

        let labeled_roots: BTreeSet<usize> = net_names.keys().copied().collect();
        for (element, pins) in &elements {
            for (pin, net) in pins {
                let Some(root) = net else { continue };
                if labeled_roots.contains(root) {
                    continue;
                }
                let candidate = format!("{}.{}", element.name, pin);
                net_names
                    .entry(*root)
                    .and_modify(|name| {
                        if candidate < *name {
                            *name = candidate.clone();
                        }
                    })
                    .or_insert(candidate);
            }
        }

        let mut result: Vec<Element> = elements
            .into_iter()
            .map(|(element, pins)| Element {
                name: element.name.clone(),
                pins: pins
                    .into_iter()
                    .map(|(name, net)| Pin {
                        name,
                        net: net.map(|root| net_names[&root].clone()),
                    })
                    .collect(),
                line: element.y + 1,
                column: element.start_x + 1,
            })
            .collect();
        result.sort_by(|a, b| a.name.cmp(&b.name));

        let labeled_nets: BTreeSet<String> = labels.nets.iter().map(|l| l.name.clone()).collect();
        Ok(Connectivity {
            elements: result,
            labeled_nets: labeled_nets.into_iter().collect(),
        })
    }
}

/// The connections found next to one element.
struct Connections {
    /// Per pin number, the index of the pin label connecting it.
    labeled: Vec<Option<usize>>,
    /// Nets (root points) connected without a pin label, in the order found.
    unlabeled: Vec<usize>,
}
