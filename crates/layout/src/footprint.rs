//! Archetypes and footprints: how much ground a part takes.
//!
//! A part's footprint depends only on the part itself (its kind and how many
//! grouped resources it holds), never on its edges, so adding a connection
//! somewhere else can never make it grow and push its neighbours around.

use rosetta_ir::Node;

pub use rosetta_profile::Archetype;

/// Ground an archetype takes at the smallest size bucket, in lots.
fn base(arch: Archetype) -> (i32, i32) {
    match arch {
        Archetype::Interface | Archetype::Compute | Archetype::Store => (2, 2),
        // Docks and gates stand in single file: wide enough for a name.
        Archetype::External | Archetype::Gate => (3, 1),
        Archetype::Stream | Archetype::Blob => (2, 1),
        Archetype::Function | Archetype::Library => (1, 1),
    }
}

/// Size bucket from the part's own weight: 1, 2 or 3.
pub fn size_bucket(node: &Node) -> i32 {
    match node.members.len() {
        0..=2 => 1,
        3..=9 => 2,
        _ => 3,
    }
}

/// Width and height in lots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Footprint {
    pub w: i32,
    pub h: i32,
}

impl Footprint {
    pub fn of(node: &Node) -> Footprint {
        let arch = node.kind.archetype();
        let (w, h) = base(arch);
        // Docks and gates sit in a single file: one size for all.
        let grow = match arch {
            Archetype::External | Archetype::Gate => 0,
            _ => size_bucket(node) - 1,
        };
        Footprint {
            w: w + grow,
            h: h + grow,
        }
    }
    pub fn area(self) -> i64 {
        i64::from(self.w) * i64::from(self.h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosetta_ir::{Id, Kind};

    #[test]
    fn footprints_grow_with_members_only() {
        let mut n = Node::new(Id::parse("svc:a").unwrap(), Kind::Service, "a");
        assert_eq!(Footprint::of(&n), Footprint { w: 2, h: 2 });
        n.members = (0..5).map(|i| i.to_string()).collect();
        assert_eq!(Footprint::of(&n), Footprint { w: 3, h: 3 });
        n.members = (0..12).map(|i| i.to_string()).collect();
        assert_eq!(Footprint::of(&n), Footprint { w: 4, h: 4 });
        let mut e = Node::new(Id::parse("ext:x").unwrap(), Kind::External, "x");
        e.members = (0..12).map(|i| i.to_string()).collect();
        assert_eq!(Footprint::of(&e), Footprint { w: 3, h: 1 });
    }
}
