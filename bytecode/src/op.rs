//! Bytecode opcodes for the LumiScript VM
//!
//! Stack-based VM instruction set. All instructions operate on a value stack.
//! Operands are encoded inline after the opcode byte.

/// Opcode definitions (1 byte each)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Op {
    // ── Constants & Literals ──
    /// Push constant from constant pool: [idx:u16]
    Const = 0x01,
    /// Push integer literal (i64): [value:i64]
    IntLit = 0x02,
    /// Push float literal (f64): [value:f64]
    FloatLit = 0x03,
    /// Push boolean true
    True = 0x04,
    /// Push boolean false
    False = 0x05,
    /// Push null
    Null = 0x06,

    // ── Arithmetic ──
    /// Pop 2, push a + b
    Add = 0x10,
    /// Pop 2, push a - b
    Sub = 0x11,
    /// Pop 2, push a * b
    Mul = 0x12,
    /// Pop 2, push a / b
    Div = 0x13,
    /// Pop 2, push a % b
    Mod = 0x14,
    /// Pop 1, push -a
    Neg = 0x15,

    // ── Comparison ──
    /// Pop 2, push a == b
    Eq = 0x20,
    /// Pop 2, push a != b
    NotEq = 0x21,
    /// Pop 2, push a < b
    Lt = 0x22,
    /// Pop 2, push a > b
    Gt = 0x23,
    /// Pop 2, push a <= b
    LtEq = 0x24,
    /// Pop 2, push a >= b
    GtEq = 0x25,

    // ── Logic ──
    /// Pop 2, push a && b
    And = 0x30,
    /// Pop 2, push a || b
    Or = 0x31,
    /// Pop 1, push !a
    Not = 0x32,

    // ── Variables ──
    /// Load local variable: [slot:u16]
    LoadLocal = 0x40,
    /// Store top of stack into local: [slot:u16]
    StoreLocal = 0x41,
    /// Load global variable: [name_idx:u16] (index into constant pool)
    LoadGlobal = 0x42,
    /// Store top of stack into global: [name_idx:u16]
    StoreGlobal = 0x43,
    /// Load upvalue (closure capture): [idx:u16]
    LoadUpvalue = 0x44,
    /// Store into upvalue: [idx:u16]
    StoreUpvalue = 0x45,

    // ── Object / Field access ──
    /// Get field from object on stack: [name_idx:u16]
    GetField = 0x50,
    /// Set field on object on stack: [name_idx:u16]  (stack: obj, value → ...)
    SetField = 0x51,
    /// Get element by index (stack: obj, index → value)
    GetIndex = 0x52,
    /// Set element by index (stack: obj, index, value → ...)
    SetIndex = 0x53,

    // ── Control flow ──
    /// Unconditional jump: [offset:i16] (relative)
    Jump = 0x60,
    /// Jump if top of stack is false: [offset:i16], pops condition
    JumpIfFalse = 0x61,
    /// Jump if top of stack is true: [offset:i16], pops condition
    JumpIfTrue = 0x62,
    /// Loop back: [offset:u16] (jump backwards)
    Loop = 0x63,

    // ── Functions & Calls ──
    /// Call function: [arg_count:u8]  (stack: func, arg0..argN → result)
    Call = 0x70,
    /// Call method on object: [name_idx:u16, arg_count:u8]
    CallMethod = 0x71,
    /// Return from function (pops return value if any)
    Return = 0x72,
    /// Create closure: [func_idx:u16, upvalue_count:u8]
    Closure = 0x73,

    // ── Native FFI ──
    /// Call native function: [native_idx:u16, arg_count:u8]
    CallNative = 0x80,

    // ── Object creation ──
    /// Create new instance of class: [class_idx:u16]
    NewInstance = 0x90,
    /// Create list from N elements on stack: [count:u16]
    NewList = 0x91,
    /// Create map from N key-value pairs on stack: [count:u16]
    NewMap = 0x92,

    // ── Stack manipulation ──
    /// Pop and discard top of stack
    Pop = 0xA0,
    /// Duplicate top of stack
    Dup = 0xA1,
    /// Swap top two values
    Swap = 0xA2,

    // ── UI (LumiOS specific) ──
    /// Begin UI node: [component_idx:u16]
    UiBegin = 0xC0,
    /// End UI node (pops current node, attaches to parent)
    UiEnd = 0xC1,
    /// Set UI property: [prop_idx:u16]  (stack: value → ...)
    UiProp = 0xC2,
    /// Set UI event handler: [event_idx:u16]  (stack: closure → ...)
    UiEvent = 0xC3,
    /// Apply modifier chain: [modifier_idx:u16, arg_count:u8]
    UiModifier = 0xC4,

    // ── Debug ──
    /// Print top of stack (dev mode)
    DebugPrint = 0xF0,
    /// Breakpoint
    Breakpoint = 0xF1,

    // ── Halt ──
    /// Stop execution
    Halt = 0xFF,
}

impl Op {
    /// Decode a byte into an opcode
    pub fn from_byte(b: u8) -> Option<Op> {
        // Safety: we validate the byte
        match b {
            0x01 => Some(Op::Const),
            0x02 => Some(Op::IntLit),
            0x03 => Some(Op::FloatLit),
            0x04 => Some(Op::True),
            0x05 => Some(Op::False),
            0x06 => Some(Op::Null),
            0x10 => Some(Op::Add),
            0x11 => Some(Op::Sub),
            0x12 => Some(Op::Mul),
            0x13 => Some(Op::Div),
            0x14 => Some(Op::Mod),
            0x15 => Some(Op::Neg),
            0x20 => Some(Op::Eq),
            0x21 => Some(Op::NotEq),
            0x22 => Some(Op::Lt),
            0x23 => Some(Op::Gt),
            0x24 => Some(Op::LtEq),
            0x25 => Some(Op::GtEq),
            0x30 => Some(Op::And),
            0x31 => Some(Op::Or),
            0x32 => Some(Op::Not),
            0x40 => Some(Op::LoadLocal),
            0x41 => Some(Op::StoreLocal),
            0x42 => Some(Op::LoadGlobal),
            0x43 => Some(Op::StoreGlobal),
            0x44 => Some(Op::LoadUpvalue),
            0x45 => Some(Op::StoreUpvalue),
            0x50 => Some(Op::GetField),
            0x51 => Some(Op::SetField),
            0x52 => Some(Op::GetIndex),
            0x53 => Some(Op::SetIndex),
            0x60 => Some(Op::Jump),
            0x61 => Some(Op::JumpIfFalse),
            0x62 => Some(Op::JumpIfTrue),
            0x63 => Some(Op::Loop),
            0x70 => Some(Op::Call),
            0x71 => Some(Op::CallMethod),
            0x72 => Some(Op::Return),
            0x73 => Some(Op::Closure),
            0x80 => Some(Op::CallNative),
            0x90 => Some(Op::NewInstance),
            0x91 => Some(Op::NewList),
            0x92 => Some(Op::NewMap),
            0xA0 => Some(Op::Pop),
            0xA1 => Some(Op::Dup),
            0xA2 => Some(Op::Swap),
            0xC0 => Some(Op::UiBegin),
            0xC1 => Some(Op::UiEnd),
            0xC2 => Some(Op::UiProp),
            0xC3 => Some(Op::UiEvent),
            0xC4 => Some(Op::UiModifier),
            0xF0 => Some(Op::DebugPrint),
            0xF1 => Some(Op::Breakpoint),
            0xFF => Some(Op::Halt),
            _ => None,
        }
    }
}
