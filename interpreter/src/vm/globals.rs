//! Shared variables of a program: one name table for the whole exploration and
//! one copy-on-write value slot per variable.

use std::{
    collections::BTreeMap,
    fmt,
    hash::{Hash, Hasher},
    ops::Index,
    rc::Rc,
};

use crate::ast::token::literal::Literal;

#[derive(Clone)]
pub struct Globals {
    /// Sorted variable names, shared by every state.
    names: Rc<Vec<String>>,
    /// Values in the same order, shared until one of them is written.
    values: Rc<Vec<Literal>>,
}

impl Globals {
    pub fn new(initial: &BTreeMap<String, Literal>) -> Self {
        Self {
            names: Rc::new(initial.keys().cloned().collect()),
            values: Rc::new(initial.values().cloned().collect()),
        }
    }

    fn slot(&self, name: &str) -> Option<usize> {
        self.names.binary_search_by(|n| n.as_str().cmp(name)).ok()
    }

    pub fn get(&self, name: &str) -> Option<&Literal> {
        self.slot(name).map(|slot| &self.values[slot])
    }

    /// Write a declared variable. The compiler guarantees that `name` exists.
    pub fn set(&mut self, name: &str, value: Literal) {
        let slot = self
            .slot(name)
            .unwrap_or_else(|| panic!("global variable '{name}' not found"));
        Rc::make_mut(&mut self.values)[slot] = value;
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Literal)> {
        self.names
            .iter()
            .map(String::as_str)
            .zip(self.values.iter())
    }

    /// True when no variable was written since the two states diverged.
    pub(crate) fn is_shared_with(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.values, &other.values)
    }
}

impl Index<&str> for Globals {
    type Output = Literal;

    fn index(&self, name: &str) -> &Literal {
        self.get(name)
            .unwrap_or_else(|| panic!("global variable '{name}' not found"))
    }
}

impl PartialEq for Globals {
    fn eq(&self, other: &Self) -> bool {
        self.is_shared_with(other)
            || (self.values == other.values
                && (Rc::ptr_eq(&self.names, &other.names) || self.names == other.names))
    }
}

impl Eq for Globals {}

impl Hash for Globals {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.values.hash(state);
    }
}

impl fmt::Debug for Globals {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_do_not_affect_the_state_they_were_cloned_from() {
        let initial = BTreeMap::from([
            ("A".to_string(), Literal::Int(1)),
            ("B".to_string(), Literal::Int(2)),
        ]);
        let before = Globals::new(&initial);
        let mut after = before.clone();
        assert!(after.is_shared_with(&before));

        after.set("B", Literal::Int(3));
        assert_eq!(before["B"], Literal::Int(2));
        assert_eq!(after["B"], Literal::Int(3));
        assert_eq!(after["A"], Literal::Int(1));
        assert_ne!(before, after);

        after.set("B", Literal::Int(2));
        assert_eq!(before, after);
        assert_eq!(after.get("C"), None);
    }
}
