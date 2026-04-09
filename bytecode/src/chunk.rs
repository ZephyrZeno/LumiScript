//! Bytecode chunk — a compiled unit of code (function/method/script)
//!
//! Binary format:
//!   - magic: b"LSBC" (4 bytes)
//!   - version: u8
//!   - constant_count: u16
//!   - constants: [Constant...]
//!   - function_count: u16
//!   - functions: [FuncChunk...]
//!   - class_count: u16
//!   - classes: [ClassDef...]

/// A constant in the constant pool
#[derive(Debug, Clone)]
pub enum Constant {
    Int(i64),
    Float(f64),
    Str(Box<str>),
}

/// A compiled function
#[derive(Debug, Clone)]
pub struct FuncChunk {
    /// Function name (index into constant pool)
    pub name_idx: u16,
    /// Number of parameters
    pub arity: u8,
    /// Number of local variable slots
    pub locals: u16,
    /// Number of upvalue captures
    pub upvalue_count: u8,
    /// Bytecode instructions
    pub code: Vec<u8>,
    /// Source line mapping: (bytecode_offset, source_line)
    pub line_map: Vec<(u32, u32)>,
}

impl FuncChunk {
    pub fn new(name_idx: u16, arity: u8) -> Self {
        Self {
            name_idx,
            arity,
            locals: 0,
            upvalue_count: 0,
            code: Vec::new(),
            line_map: Vec::new(),
        }
    }

    /// Emit a single byte
    pub fn emit(&mut self, byte: u8) {
        self.code.push(byte);
    }

    /// Emit an opcode
    pub fn emit_op(&mut self, op: crate::op::Op) {
        self.code.push(op as u8);
    }

    /// Emit opcode + u16 operand
    pub fn emit_op_u16(&mut self, op: crate::op::Op, operand: u16) {
        self.code.push(op as u8);
        self.code.extend(&operand.to_le_bytes());
    }

    /// Emit opcode + u8 operand
    pub fn emit_op_u8(&mut self, op: crate::op::Op, operand: u8) {
        self.code.push(op as u8);
        self.code.push(operand);
    }

    /// Emit opcode + i16 operand (for jumps)
    pub fn emit_op_i16(&mut self, op: crate::op::Op, offset: i16) {
        self.code.push(op as u8);
        self.code.extend(&offset.to_le_bytes());
    }

    /// Current code offset (for patching jumps)
    pub fn offset(&self) -> usize {
        self.code.len()
    }

    /// Emit a placeholder jump, return the offset to patch later
    pub fn emit_jump(&mut self, op: crate::op::Op) -> usize {
        self.code.push(op as u8);
        let patch = self.code.len();
        self.code.extend(&0i16.to_le_bytes()); // placeholder
        patch
    }

    /// Patch a previously emitted jump to point to current offset
    pub fn patch_jump(&mut self, patch_offset: usize) {
        let target = self.code.len() as i16 - (patch_offset as i16 + 2);
        let bytes = target.to_le_bytes();
        self.code[patch_offset] = bytes[0];
        self.code[patch_offset + 1] = bytes[1];
    }

    /// Record source line mapping
    pub fn mark_line(&mut self, line: u32) {
        let off = self.code.len() as u32;
        if self.line_map.last().map_or(true, |&(_, l)| l != line) {
            self.line_map.push((off, line));
        }
    }

    /// Look up source line for a bytecode offset
    pub fn line_at(&self, offset: u32) -> u32 {
        let mut line = 0;
        for &(off, l) in &self.line_map {
            if off > offset {
                break;
            }
            line = l;
        }
        line
    }
}

/// A class definition
#[derive(Debug, Clone)]
pub struct ClassDef {
    /// Class name (index into constant pool)
    pub name_idx: u16,
    /// Parent class index (0xFFFF = no parent)
    pub parent_idx: u16,
    /// Field names (indices into constant pool)
    pub fields: Vec<u16>,
    /// Method function indices
    pub methods: Vec<(u16, u16)>, // (name_idx, func_idx)
    /// Annotations (for @App, @State, etc.)
    pub annotations: Vec<u16>,
}

/// Top-level compiled module
#[derive(Debug, Clone)]
pub struct Module {
    /// Constant pool
    pub constants: Vec<Constant>,
    /// Compiled functions
    pub functions: Vec<FuncChunk>,
    /// Class definitions
    pub classes: Vec<ClassDef>,
    /// Entry function index (typically 0 = <script>)
    pub entry: u16,
    /// Import list (constant pool indices for module names)
    pub imports: Vec<u16>,
}

impl Module {
    pub fn new() -> Self {
        Self {
            constants: Vec::new(),
            functions: Vec::new(),
            classes: Vec::new(),
            entry: 0,
            imports: Vec::new(),
        }
    }

    /// Add a constant, return its index
    pub fn add_constant(&mut self, c: Constant) -> u16 {
        // Dedup strings
        if let Constant::Str(ref s) = c {
            for (i, existing) in self.constants.iter().enumerate() {
                if let Constant::Str(ref es) = existing {
                    if es == s {
                        return i as u16;
                    }
                }
            }
        }
        let idx = self.constants.len() as u16;
        self.constants.push(c);
        idx
    }

    /// Add a string constant, return its index
    pub fn add_string(&mut self, s: &str) -> u16 {
        self.add_constant(Constant::Str(s.into()))
    }

    /// Add a function, return its index
    pub fn add_function(&mut self, f: FuncChunk) -> u16 {
        let idx = self.functions.len() as u16;
        self.functions.push(f);
        idx
    }

    // ── Serialization ──

    /// Serialize module to bytes (LSBC format)
    pub fn serialize(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        // Magic + version
        buf.extend(b"LSBC");
        buf.push(0x01);

        // Entry point
        buf.extend(&self.entry.to_le_bytes());

        // Imports
        buf.extend(&(self.imports.len() as u16).to_le_bytes());
        for &imp in &self.imports {
            buf.extend(&imp.to_le_bytes());
        }

        // Constants
        buf.extend(&(self.constants.len() as u16).to_le_bytes());
        for c in &self.constants {
            match c {
                Constant::Int(n) => {
                    buf.push(0x01);
                    buf.extend(&n.to_le_bytes());
                }
                Constant::Float(f) => {
                    buf.push(0x02);
                    buf.extend(&f.to_le_bytes());
                }
                Constant::Str(s) => {
                    buf.push(0x03);
                    let bytes = s.as_bytes();
                    buf.extend(&(bytes.len() as u32).to_le_bytes());
                    buf.extend(bytes);
                }
            }
        }

        // Functions
        buf.extend(&(self.functions.len() as u16).to_le_bytes());
        for f in &self.functions {
            buf.extend(&f.name_idx.to_le_bytes());
            buf.push(f.arity);
            buf.extend(&f.locals.to_le_bytes());
            buf.push(f.upvalue_count);
            buf.extend(&(f.code.len() as u32).to_le_bytes());
            buf.extend(&f.code);
            // Line map
            buf.extend(&(f.line_map.len() as u16).to_le_bytes());
            for &(off, line) in &f.line_map {
                buf.extend(&off.to_le_bytes());
                buf.extend(&line.to_le_bytes());
            }
        }

        // Classes
        buf.extend(&(self.classes.len() as u16).to_le_bytes());
        for cls in &self.classes {
            buf.extend(&cls.name_idx.to_le_bytes());
            buf.extend(&cls.parent_idx.to_le_bytes());
            buf.extend(&(cls.fields.len() as u16).to_le_bytes());
            for &f in &cls.fields {
                buf.extend(&f.to_le_bytes());
            }
            buf.extend(&(cls.methods.len() as u16).to_le_bytes());
            for &(n, f) in &cls.methods {
                buf.extend(&n.to_le_bytes());
                buf.extend(&f.to_le_bytes());
            }
            buf.extend(&(cls.annotations.len() as u16).to_le_bytes());
            for &a in &cls.annotations {
                buf.extend(&a.to_le_bytes());
            }
        }

        buf
    }

    /// Deserialize module from bytes
    pub fn deserialize(data: &[u8]) -> Result<Self, String> {
        let mut pos = 4;
        let read_u8 = |p: &mut usize| -> Result<u8, String> {
            if *p >= data.len() {
                return Err("unexpected EOF".into());
            }
            let v = data[*p];
            *p += 1;
            Ok(v)
        };
        let read_u16 = |p: &mut usize| -> Result<u16, String> {
            if *p + 2 > data.len() {
                return Err("unexpected EOF".into());
            }
            let v = u16::from_le_bytes([data[*p], data[*p + 1]]);
            *p += 2;
            Ok(v)
        };
        let read_u32 = |p: &mut usize| -> Result<u32, String> {
            if *p + 4 > data.len() {
                return Err("unexpected EOF".into());
            }
            let v = u32::from_le_bytes([data[*p], data[*p + 1], data[*p + 2], data[*p + 3]]);
            *p += 4;
            Ok(v)
        };
        let read_i64 = |p: &mut usize| -> Result<i64, String> {
            if *p + 8 > data.len() {
                return Err("unexpected EOF".into());
            }
            let mut b = [0u8; 8];
            b.copy_from_slice(&data[*p..*p + 8]);
            *p += 8;
            Ok(i64::from_le_bytes(b))
        };
        let read_f64 = |p: &mut usize| -> Result<f64, String> {
            if *p + 8 > data.len() {
                return Err("unexpected EOF".into());
            }
            let mut b = [0u8; 8];
            b.copy_from_slice(&data[*p..*p + 8]);
            *p += 8;
            Ok(f64::from_le_bytes(b))
        };

        // Magic
        if data.len() < 5 || &data[0..4] != b"LSBC" {
            return Err("invalid LSBC magic".into());
        }
        let version = read_u8(&mut pos)?;
        if version != 0x01 {
            return Err(format!("unsupported LSBC version {version}"));
        }

        let entry = read_u16(&mut pos)?;

        // Imports
        let import_count = read_u16(&mut pos)?;
        let mut imports = Vec::new();
        for _ in 0..import_count {
            imports.push(read_u16(&mut pos)?);
        }

        // Constants
        let const_count = read_u16(&mut pos)?;
        let mut constants = Vec::new();
        for _ in 0..const_count {
            let tag = read_u8(&mut pos)?;
            match tag {
                0x01 => constants.push(Constant::Int(read_i64(&mut pos)?)),
                0x02 => constants.push(Constant::Float(read_f64(&mut pos)?)),
                0x03 => {
                    let len = read_u32(&mut pos)? as usize;
                    if pos + len > data.len() {
                        return Err("string overflow".into());
                    }
                    let s = std::str::from_utf8(&data[pos..pos + len])
                        .map_err(|e| format!("invalid utf8: {e}"))?;
                    constants.push(Constant::Str(s.into()));
                    pos += len;
                }
                _ => return Err(format!("unknown constant tag {tag}")),
            }
        }

        // Functions
        let func_count = read_u16(&mut pos)?;
        let mut functions = Vec::new();
        for _ in 0..func_count {
            let name_idx = read_u16(&mut pos)?;
            let arity = read_u8(&mut pos)?;
            let locals = read_u16(&mut pos)?;
            let upvalue_count = read_u8(&mut pos)?;
            let code_len = read_u32(&mut pos)? as usize;
            if pos + code_len > data.len() {
                return Err("code overflow".into());
            }
            let code = data[pos..pos + code_len].to_vec();
            pos += code_len;
            let lm_count = read_u16(&mut pos)?;
            let mut line_map = Vec::new();
            for _ in 0..lm_count {
                let off = read_u32(&mut pos)?;
                let line = read_u32(&mut pos)?;
                line_map.push((off, line));
            }
            functions.push(FuncChunk {
                name_idx,
                arity,
                locals,
                upvalue_count,
                code,
                line_map,
            });
        }

        // Classes
        let class_count = read_u16(&mut pos)?;
        let mut classes = Vec::new();
        for _ in 0..class_count {
            let name_idx = read_u16(&mut pos)?;
            let parent_idx = read_u16(&mut pos)?;
            let field_count = read_u16(&mut pos)?;
            let mut fields = Vec::new();
            for _ in 0..field_count {
                fields.push(read_u16(&mut pos)?);
            }
            let method_count = read_u16(&mut pos)?;
            let mut methods = Vec::new();
            for _ in 0..method_count {
                let n = read_u16(&mut pos)?;
                let f = read_u16(&mut pos)?;
                methods.push((n, f));
            }
            let ann_count = read_u16(&mut pos)?;
            let mut annotations = Vec::new();
            for _ in 0..ann_count {
                annotations.push(read_u16(&mut pos)?);
            }
            classes.push(ClassDef {
                name_idx,
                parent_idx,
                fields,
                methods,
                annotations,
            });
        }

        Ok(Module {
            constants,
            functions,
            classes,
            entry,
            imports,
        })
    }
}

/// Disassemble a function chunk for debugging
pub fn disassemble(func: &FuncChunk, constants: &[Constant]) -> String {
    use crate::op::Op;
    let mut s = String::new();
    let name = if let Some(Constant::Str(n)) = constants.get(func.name_idx as usize) {
        n.to_string()
    } else {
        format!("<func#{}>", func.name_idx)
    };
    s.push_str(&format!(
        "== {} (arity={}, locals={}) ==\n",
        name, func.arity, func.locals
    ));

    let code = &func.code;
    let mut i = 0;
    while i < code.len() {
        let off = i;
        let byte = code[i];
        i += 1;
        let op = Op::from_byte(byte);
        let op_name = if let Some(ref o) = op {
            format!("{:?}", o)
        } else {
            format!("UNKNOWN(0x{:02X})", byte)
        };

        let operand_str = match op {
            Some(
                Op::Const
                | Op::LoadLocal
                | Op::StoreLocal
                | Op::LoadGlobal
                | Op::StoreGlobal
                | Op::LoadUpvalue
                | Op::StoreUpvalue
                | Op::GetField
                | Op::SetField
                | Op::NewInstance
                | Op::NewList
                | Op::NewMap
                | Op::UiBegin
                | Op::UiProp
                | Op::UiEvent,
            ) => {
                if i + 2 <= code.len() {
                    let idx = u16::from_le_bytes([code[i], code[i + 1]]);
                    i += 2;
                    let detail = if let Some(Constant::Str(s)) = constants.get(idx as usize) {
                        format!(" (\"{}\")", s)
                    } else {
                        String::new()
                    };
                    format!(" {idx}{detail}")
                } else {
                    " ???".into()
                }
            }
            Some(Op::Call) => {
                if i < code.len() {
                    let n = code[i];
                    i += 1;
                    format!(" argc={n}")
                } else {
                    " ???".into()
                }
            }
            Some(Op::CallMethod | Op::UiModifier) => {
                if i + 3 <= code.len() {
                    let idx = u16::from_le_bytes([code[i], code[i + 1]]);
                    i += 2;
                    let argc = code[i];
                    i += 1;
                    format!(" #{idx} argc={argc}")
                } else {
                    " ???".into()
                }
            }
            Some(Op::CallNative) => {
                if i + 3 <= code.len() {
                    let idx = u16::from_le_bytes([code[i], code[i + 1]]);
                    i += 2;
                    let argc = code[i];
                    i += 1;
                    format!(" native#{idx} argc={argc}")
                } else {
                    " ???".into()
                }
            }
            Some(Op::Jump | Op::JumpIfFalse | Op::JumpIfTrue) => {
                if i + 2 <= code.len() {
                    let off = i16::from_le_bytes([code[i], code[i + 1]]);
                    i += 2;
                    let target = (i as i16 + off) as usize;
                    format!(" {off:+} -> {target}")
                } else {
                    " ???".into()
                }
            }
            Some(Op::Loop) => {
                if i + 2 <= code.len() {
                    let back = u16::from_le_bytes([code[i], code[i + 1]]);
                    i += 2;
                    let target = i.wrapping_sub(back as usize);
                    format!(" -{back} -> {target}")
                } else {
                    " ???".into()
                }
            }
            Some(Op::Closure) => {
                if i + 3 <= code.len() {
                    let fidx = u16::from_le_bytes([code[i], code[i + 1]]);
                    i += 2;
                    let up = code[i];
                    i += 1;
                    format!(" func#{fidx} upvalues={up}")
                } else {
                    " ???".into()
                }
            }
            Some(Op::IntLit) => {
                if i + 8 <= code.len() {
                    let mut b = [0u8; 8];
                    b.copy_from_slice(&code[i..i + 8]);
                    i += 8;
                    format!(" {}", i64::from_le_bytes(b))
                } else {
                    " ???".into()
                }
            }
            Some(Op::FloatLit) => {
                if i + 8 <= code.len() {
                    let mut b = [0u8; 8];
                    b.copy_from_slice(&code[i..i + 8]);
                    i += 8;
                    format!(" {}", f64::from_le_bytes(b))
                } else {
                    " ???".into()
                }
            }
            _ => String::new(),
        };

        s.push_str(&format!("  {:04X}  {}{}\n", off, op_name, operand_str));
    }
    s
}
