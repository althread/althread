use core::fmt;
use ordered_float::OrderedFloat;
use serde::ser::{Serialize, SerializeStruct, Serializer};
use std::{fmt::Formatter, hash::Hash, rc::Rc};

use crate::ast::display::{AstDisplay, Prefix};

use super::datatype::DataType;

/// A runtime value. States store many of them, so names and element types are
/// shared to keep a value small and cheap to clone.
#[derive(Debug, Clone, PartialEq, Hash, Eq)]
pub enum Literal {
    Null,
    Bool(bool),
    Int(i64),
    Float(OrderedFloat<f64>),
    String(String),
    Process(Rc<str>, usize),
    Tuple(Vec<Literal>),
    /// The type of the elements and the elements. See [`Literal::list`].
    List(Rc<DataType>, Rc<Vec<Literal>>),
}

impl Serialize for Literal {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut state = serializer.serialize_struct("Literal", 1)?;
        match self {
            Self::Null => state.serialize_field("null", &true)?,
            Self::Bool(value) => state.serialize_field("bool", value)?,
            Self::Int(value) => state.serialize_field("int", value)?,
            Self::Float(value) => state.serialize_field("float", value.as_ref())?,
            Self::String(value) => state.serialize_field("string", value)?,
            Self::Process(name, pid) => {
                state.serialize_field("program", name)?;
                state.serialize_field("pid", pid)?;
            }
            Self::Tuple(values) => state.serialize_field("tuple", values)?,
            Self::List(datatype, values) => {
                state.serialize_field("list_datatype", datatype)?;
                state.serialize_field("list", values.as_ref())?;
            }
        }
        state.end()
    }
}

impl Literal {
    pub fn get_datatype(&self) -> DataType {
        match self {
            Self::Null => DataType::Void,
            Self::Bool(_) => DataType::Boolean,
            Self::Int(_) => DataType::Integer,
            Self::Float(_) => DataType::Float,
            Self::String(_) => DataType::String,
            Self::Process(n, _) => DataType::Process(n.to_string()),
            Self::Tuple(t) => DataType::Tuple(t.iter().map(Literal::get_datatype).collect()),
            Self::List(d, _) => DataType::List(Box::new(d.as_ref().clone())),
        }
    }

    pub fn list(element_type: DataType, elements: Vec<Literal>) -> Self {
        Self::List(Rc::new(element_type), Rc::new(elements))
    }

    pub fn empty_tuple() -> Self {
        Self::Tuple(Vec::new())
    }
    pub fn to_integer(&self) -> Result<i64, String> {
        match self {
            Self::Int(i) => Ok(*i),
            i => Err(format!("Cannot convert {} to integer", i.get_datatype())),
        }
    }
    pub fn to_pid(&self) -> Result<usize, String> {
        match self {
            Self::Process(_, pid) => Ok(*pid),
            i => Err(format!("Cannot convert {} to pid", i.get_datatype())),
        }
    }
    pub fn to_tuple(&self) -> Result<&Vec<Literal>, String> {
        match self {
            Self::Tuple(t) => Ok(t),
            i => Err(format!("Cannot convert {} to tuple", i.get_datatype())),
        }
    }
    pub fn into_tuple(self) -> Result<Vec<Literal>, String> {
        match self {
            Self::Tuple(t) => Ok(t),
            i => Err(format!("Cannot convert {} to tuple", i.get_datatype())),
        }
    }

    pub fn is_true(&self) -> bool {
        match self {
            Self::Null => false,
            Self::Int(i) if *i == 0 => false,
            Self::Float(f) if *f == 0.0 => false,
            Self::Bool(b) if !*b => false,
            Self::String(s) if s.is_empty() => false,
            _ => true,
        }
    }

    pub fn positive(&self) -> Result<Self, String> {
        match self {
            Self::Int(i) => Ok(Self::Int(*i)),
            Self::Float(f) => Ok(Self::Float(*f)),
            i => Err(format!("Cannot make {} positive", i.get_datatype())),
        }
    }

    pub fn negative(&self) -> Result<Self, String> {
        match self {
            Self::Int(i) => Ok(Self::Int(-i)),
            Self::Float(f) => Ok(Self::Float(-f)),
            i => Err(format!("Cannot negate {}", i.get_datatype())),
        }
    }

    pub fn not(&self) -> Result<Self, String> {
        match self {
            Self::Bool(b) => Ok(Self::Bool(!b)),
            Self::Int(i) => Ok(Self::Int(!i)),
            i => Err(format!("Cannot negate {}", i.get_datatype())),
        }
    }

    pub fn add(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Int(i), Self::Int(j)) => Ok(Self::Int(i + j)),
            (Self::Float(i), Self::Float(j)) => Ok(Self::Float(i + *j)),
            (Self::String(i), Self::String(j)) => Ok(Self::String(format!("{}{}", i, j))),
            (Self::String(s), other) => Ok(Self::String(format!("{}{}", s, other))),
            (other, Self::String(s)) => Ok(Self::String(format!("{}{}", other, s))),
            (i, j) => Err(format!(
                "Cannot add {} and {}",
                i.get_datatype(),
                j.get_datatype()
            )),
        }
    }

    pub fn subtract(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Int(i), Self::Int(j)) => Ok(Self::Int(i - j)),
            (Self::Float(i), Self::Float(j)) => Ok(Self::Float(i - *j)),
            (i, j) => Err(format!(
                "Cannot subtract {} by {}",
                i.get_datatype(),
                j.get_datatype()
            )),
        }
    }

    pub fn multiply(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Int(i), Self::Int(j)) => Ok(Self::Int(i * j)),
            (Self::Float(i), Self::Float(j)) => Ok(Self::Float(i * *j)),
            (i, j) => Err(format!(
                "Cannot multiply {} by {}",
                i.get_datatype(),
                j.get_datatype()
            )),
        }
    }

    pub fn divide(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (_, Self::Int(0) | Self::Float(OrderedFloat(0.0))) => {
                Err("Cannot divide by zero".to_string())
            }
            (Self::Int(i), Self::Int(j)) => Ok(Self::Int(i / j)),
            (Self::Float(i), Self::Float(j)) => Ok(Self::Float(i / *j)),
            (i, j) => Err(format!(
                "Cannot divide {} by {}",
                i.get_datatype(),
                j.get_datatype()
            )),
        }
    }

    pub fn modulo(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Int(i), Self::Int(j)) if *j != 0 => Ok(Self::Int(i % j)),
            (Self::Float(i), Self::Float(j)) if *j != 0.0 => Ok(Self::Float(i % *j)),
            (i, j) => Err(format!(
                "No modulo between {} and {}",
                i.get_datatype(),
                j.get_datatype()
            )),
        }
    }

    pub fn equals(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Null, Self::Null) => Ok(Self::Bool(true)),
            (Self::Int(i), Self::Int(j)) => Ok(Self::Bool(i == j)),
            (Self::Float(i), Self::Float(j)) => Ok(Self::Bool(i == j)),
            (Self::Bool(i), Self::Bool(j)) => Ok(Self::Bool(i == j)),
            (Self::String(i), Self::String(j)) => Ok(Self::Bool(i == j)),
            (Self::Tuple(i), Self::Tuple(j)) => Ok(Self::Bool(i == j)),
            (Self::List(_t1, i), Self::List(_t2, j)) => Ok(Self::Bool(i == j)),
            (i, j) => Err(format!(
                "Cannot compare {} and {}",
                i.get_datatype(),
                j.get_datatype()
            )),
        }
    }

    pub fn not_equals(&self, other: &Self) -> Result<Self, String> {
        Ok(Self::Bool(!self.equals(other)?.is_true()))
    }

    pub fn less_than(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Int(i), Self::Int(j)) => Ok(Self::Bool(i < j)),
            (Self::Float(i), Self::Float(j)) => Ok(Self::Bool(i < j)),
            (i, j) => Err(format!(
                "Cannot compare {} and {}",
                i.get_datatype(),
                j.get_datatype()
            )),
        }
    }

    pub fn less_than_or_equal(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Int(i), Self::Int(j)) => Ok(Self::Bool(i <= j)),
            (Self::Float(i), Self::Float(j)) => Ok(Self::Bool(i <= j)),
            (i, j) => Err(format!(
                "Cannot compare {} and {}",
                i.get_datatype(),
                j.get_datatype()
            )),
        }
    }

    pub fn greater_than(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Int(i), Self::Int(j)) => Ok(Self::Bool(i > j)),
            (Self::Float(i), Self::Float(j)) => Ok(Self::Bool(i > j)),
            (i, j) => Err(format!(
                "Cannot compare {} and {}",
                i.get_datatype(),
                j.get_datatype()
            )),
        }
    }

    pub fn greater_than_or_equal(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Int(i), Self::Int(j)) => Ok(Self::Bool(i >= j)),
            (Self::Float(i), Self::Float(j)) => Ok(Self::Bool(i >= j)),
            (i, j) => Err(format!(
                "Cannot compare {} and {}",
                i.get_datatype(),
                j.get_datatype()
            )),
        }
    }

    pub fn and(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Bool(i), Self::Bool(j)) => Ok(Self::Bool(*i && *j)),
            (i, j) => Err(format!(
                "Cannot perform AND operation between {} and {}",
                i.get_datatype(),
                j.get_datatype()
            )),
        }
    }

    pub fn or(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Bool(i), Self::Bool(j)) => Ok(Self::Bool(*i || *j)),
            (i, j) => Err(format!(
                "Cannot perform OR operation between {} and {}",
                i.get_datatype(),
                j.get_datatype()
            )),
        }
    }

    pub fn increment(&self) -> Result<Self, String> {
        match self {
            Self::Int(i) => Ok(Self::Int(i + 1)),
            Self::Float(f) => Ok(Self::Float(f + 1.0)),
            i => Err(format!("Cannot increment {}", i.get_datatype())),
        }
    }

    pub fn decrement(&self) -> Result<Self, String> {
        match self {
            Self::Int(i) => Ok(Self::Int(i - 1)),
            Self::Float(f) => Ok(Self::Float(f - 1.0)),
            i => Err(format!("Cannot decrement {}", i.get_datatype())),
        }
    }

    pub fn shift_left(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Int(i), Self::Int(j)) if *j >= 0 && *j < i64::from(i64::BITS) => i
                .checked_shl(*j as u32)
                .map(Self::Int)
                .ok_or("Cannot shift left".to_string()),
            (Self::Int(_), Self::Int(_)) => Err("Shift count out of range".to_string()),
            (a, b) => Err(format!(
                "Cannot shift {} by {}",
                a.get_datatype(),
                b.get_datatype()
            )),
        }
    }

    pub fn shift_right(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Int(i), Self::Int(j)) if *j >= 0 && *j < i64::from(i64::BITS) => i
                .checked_shr(*j as u32)
                .map(Self::Int)
                .ok_or("Cannot shift right".to_string()),
            (Self::Int(_), Self::Int(_)) => Err("Shift count out of range".to_string()),
            (a, b) => Err(format!(
                "Cannot shift {} by {}",
                a.get_datatype(),
                b.get_datatype()
            )),
        }
    }
    pub fn bit_and(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Int(i), Self::Int(j)) => Ok(Self::Int(i & j)),
            (a, b) => Err(format!(
                "Cannot perform bitwise AND between {} and {}",
                a.get_datatype(),
                b.get_datatype()
            )),
        }
    }
    pub fn bit_or(&self, other: &Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Int(i), Self::Int(j)) => Ok(Self::Int(i | j)),
            (a, b) => Err(format!(
                "Cannot perform bitwise OR between {} and {}",
                a.get_datatype(),
                b.get_datatype()
            )),
        }
    }
}

impl fmt::Display for Literal {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Null => write!(f, "null"),
            Self::Bool(value) => write!(f, "{}", value),
            Self::Int(value) => write!(f, "{}", value),
            Self::Float(value) => write!(f, "{}", value),
            Self::String(value) => write!(f, "{}", value),
            Self::Process(name, pid) => write!(f, "{}#{}", name, pid),
            Self::Tuple(values) => write!(
                f,
                "({})",
                values
                    .iter()
                    .map(std::string::ToString::to_string)
                    .collect::<Vec<String>>()
                    .join(", ")
            ),
            Self::List(_datatype, values) => write!(
                f,
                "list({})",
                values
                    .iter()
                    .map(std::string::ToString::to_string)
                    .collect::<Vec<String>>()
                    .join(", ")
            ),
        }
    }
}

impl AstDisplay for Literal {
    fn ast_fmt(&self, f: &mut Formatter, prefix: &Prefix) -> std::fmt::Result {
        match self {
            Self::Null => writeln!(f, "{prefix}null"),
            Self::Bool(value) => writeln!(f, "{prefix}bool: {value}"),
            Self::Int(value) => writeln!(f, "{prefix}int: {value}"),
            Self::Float(value) => writeln!(f, "{prefix}float: {value}"),
            Self::String(value) => writeln!(f, "{prefix}string: \"{value}\""),
            Self::Process(name, pid) => write!(f, "{prefix}pid {} instance of {}", pid, name),
            Self::Tuple(values) => {
                writeln!(f, "{prefix}tuple")?;
                for value in values {
                    value.ast_fmt(f, &prefix.add_leaf())?;
                }
                Ok(())
            }
            Self::List(datatype, values) => {
                writeln!(f, "{prefix}list({datatype})")?;
                for value in values.iter() {
                    value.ast_fmt(f, &prefix.add_leaf())?;
                }
                Ok(())
            }
        }
    }
}
