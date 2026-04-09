//! Runtime value types for the LumiScript VM

use std::collections::HashMap;
use std::fmt;

/// A runtime value on the VM stack
#[derive(Clone, Debug)]
pub enum Value {
    /// 64-bit signed integer
    Int(i64),
    /// 64-bit floating point
    Float(f64),
    /// Boolean
    Bool(bool),
    /// Null value
    Null,
    /// Heap-allocated string
    Str(Box<str>),
    /// Reference to a heap object (index into GC heap)
    ObjRef(u32),
    /// Function reference (index into function table)
    FuncRef(u16),
    /// Native function reference (index into native table)
    NativeRef(u16),
}

impl Value {
    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Null => false,
            Value::Int(0) => false,
            Value::Str(s) => !s.is_empty(),
            _ => true,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_float(&self) -> Option<f64> {
        match self {
            Value::Float(f) => Some(*f),
            Value::Int(n) => Some(*n as f64),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Int(_) => "Int",
            Value::Float(_) => "Float",
            Value::Bool(_) => "Bool",
            Value::Null => "Null",
            Value::Str(_) => "String",
            Value::ObjRef(_) => "Object",
            Value::FuncRef(_) => "Function",
            Value::NativeRef(_) => "NativeFunction",
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{n}"),
            Value::Float(n) => write!(f, "{n}"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Null => write!(f, "null"),
            Value::Str(s) => write!(f, "{s}"),
            Value::ObjRef(id) => write!(f, "<obj@{id}>"),
            Value::FuncRef(id) => write!(f, "<func@{id}>"),
            Value::NativeRef(id) => write!(f, "<native@{id}>"),
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Null, Value::Null) => true,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::ObjRef(a), Value::ObjRef(b)) => a == b,
            _ => false,
        }
    }
}

/// Heap-allocated object types managed by GC
#[derive(Debug, Clone)]
pub enum HeapObject {
    /// Class instance: class_id + field map
    Instance {
        class_id: u16,
        fields: HashMap<Box<str>, Value>,
    },
    /// List (dynamic array)
    List(Vec<Value>),
    /// Map (key-value store)
    Map(Vec<(Value, Value)>),
    /// Closure (captured upvalues)
    Closure { func_id: u16, upvalues: Vec<Value> },
    /// Bound method awaiting invocation
    BoundMethod { receiver: Value, method: Box<str> },
    /// Native namespace object such as Math/System/Log
    NativeNamespace { module: Box<str> },
    /// UI Node (component tree node)
    UiNode {
        component_id: u16,
        props: HashMap<Box<str>, Value>,
        children: Vec<u32>,                       // ObjRef indices
        event_handlers: HashMap<Box<str>, Value>, // event name → closure
    },
}
