use std::fmt;

use ordered_float::OrderedFloat;
use serde::{Deserialize, Serialize};

use super::literal::Literal;

#[derive(Debug, PartialEq, Eq, Clone, Hash, Serialize, Deserialize)]
pub enum DataType {
    Void,
    Boolean,
    Integer,
    Float,
    String,
    Process(String),
    Tuple(Vec<DataType>),
    List(Box<DataType>),
}

impl DataType {
    pub fn default(&self) -> Literal {
        match self {
            DataType::Void => Literal::Null,
            DataType::Boolean => Literal::Bool(false),
            DataType::Integer => Literal::Int(0),
            DataType::Float => Literal::Float(OrderedFloat(0.0)),
            DataType::String => Literal::String(String::new()),
            DataType::Process(_) => Literal::Null,
            DataType::Tuple(v) => Literal::Tuple(v.iter().map(DataType::default).collect()),
            DataType::List(t) => Literal::list(t.as_ref().clone(), vec![]),
        }
    }

    /*     pub fn from_value(val: &Value) -> Self {
        match val {
            Value::Null => Self::Void,
            Value::Bool(_) => Self::Bool,
            Value::Int(_) => Self::Int,
            Value::Float(_) => Self::Float,
            Value::String(_) => Self::String,
        }
    } */

    pub fn is_a_number(&self) -> bool {
        matches!(self, Self::Integer | Self::Float)
    }
    pub fn is_integer(&self) -> bool {
        matches!(self, Self::Integer)
    }
    pub fn is_boolean(&self) -> bool {
        matches!(self, Self::Boolean)
    }
    pub fn is_process_of(&self, name: &str) -> bool {
        match self {
            Self::Process(n) => n == name,
            _ => false,
        }
    }

    pub fn is_process(&self) -> (bool, String) {
        match self {
            Self::List(datatype) => datatype.is_process(),
            Self::Process(name) => (true, name.clone()),
            _ => (false, String::new()),
        }
    }

    pub fn tuple_unwrap(&self) -> Vec<DataType> {
        match self {
            Self::Tuple(v) => v.clone(),
            _ => panic!("Call tuple_unwrap on a type that is not a tuple"),
        }
    }
}

impl fmt::Display for DataType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DataType::Void => write!(f, "void"),
            DataType::Boolean => write!(f, "bool"),
            DataType::Integer => write!(f, "int"),
            DataType::Float => write!(f, "float"),
            DataType::String => write!(f, "string"),
            DataType::Process(name) => write!(f, "proc({})", name),
            DataType::Tuple(types) => {
                let types: Vec<String> = types.iter().map(ToString::to_string).collect();
                write!(f, "({})", types.join(", "))
            }
            DataType::List(element_type) => write!(f, "list({})", element_type),
        }
    }
}
