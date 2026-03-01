//! LumiScript Virtual Machine — stack-based bytecode interpreter
//!
//! Execution model:
//! - Value stack for operands
//! - Call frames for function invocation
//! - GC heap for objects
//! - Native FFI for Rust interop

use lumi_bytecode::chunk::{Module, Constant, FuncChunk};
use lumi_bytecode::op::Op;
use lumi_bytecode::value::{Value, HeapObject};
use crate::gc::Heap;
use crate::native::NativeRegistry;
use std::collections::HashMap;

const STACK_MAX: usize = 65536;
const FRAMES_MAX: usize = 256;

/// A call frame on the call stack
#[derive(Debug)]
struct CallFrame {
    /// Index into module.functions
    func_idx: u16,
    /// Instruction pointer (byte offset in func.code)
    ip: usize,
    /// Stack base (where this frame's locals start)
    base: usize,
}

/// VM execution result
#[derive(Debug)]
pub enum VmResult {
    Ok(Value),
    RuntimeError(String),
    Halt,
}

/// The LumiScript VM
pub struct Vm {
    /// Loaded bytecode module
    pub module: Module,
    /// Value stack
    stack: Vec<Value>,
    /// Call frame stack
    frames: Vec<CallFrame>,
    /// Global variables
    globals: HashMap<Box<str>, Value>,
    /// GC heap
    pub heap: Heap,
    /// Native function registry
    pub natives: NativeRegistry,
    /// UI tree root (ObjRef to root UiNode, if any)
    pub ui_root: Option<u32>,
    /// UI node stack for tracking parent-child hierarchy across function calls
    ui_stack: Vec<u32>,
}

impl Vm {
    /// Create a new VM with a loaded module
    pub fn new(module: Module) -> Self {
        Self {
            module,
            stack: Vec::with_capacity(256),
            frames: Vec::new(),
            globals: HashMap::new(),
            heap: Heap::new(),
            natives: NativeRegistry::new(),
            ui_root: None,
            ui_stack: Vec::new(),
        }
    }

    /// Run the module's entry function
    pub fn run(&mut self) -> VmResult {
        let entry = self.module.entry;
        if entry as usize >= self.module.functions.len() {
            return VmResult::RuntimeError("invalid entry point".into());
        }
        self.frames.push(CallFrame { func_idx: entry, ip: 0, base: 0 });
        self.execute()
    }

    /// Call a specific function by name (for event handlers etc.)
    pub fn call_function(&mut self, name: &str, args: &[Value]) -> VmResult {
        // Find function by name
        let func_idx = self.module.functions.iter().position(|f| {
            if let Some(Constant::Str(n)) = self.module.constants.get(f.name_idx as usize) {
                &**n == name
            } else { false }
        });
        match func_idx {
            Some(idx) => {
                let base = self.stack.len();
                for arg in args { self.stack.push(arg.clone()); }
                self.frames.push(CallFrame { func_idx: idx as u16, ip: 0, base });
                self.execute()
            }
            None => VmResult::RuntimeError(format!("function '{}' not found", name)),
        }
    }

    /// Run the module as a LumiOS app:
    /// 1. Execute entry function (defines classes)
    /// 2. Find first class, instantiate it
    /// 3. Call its "view" method to build UI tree
    pub fn run_app(&mut self) -> VmResult {
        // Step 1: run entry to define classes
        let r = self.run();
        match &r {
            VmResult::Ok(_) | VmResult::Halt => {}
            VmResult::RuntimeError(e) => {
                eprintln!("[vm] entry error: {}", e);
                return r;
            }
        }

        // If UI tree already built by entry function, we're done
        if self.ui_root.is_some() {
            return VmResult::Ok(Value::Null);
        }

        // Step 2: find first class with a "view" method
        if self.module.classes.is_empty() {
            eprintln!("[vm] no classes defined, no UI to build");
            return VmResult::Ok(Value::Null);
        }

        let mut target_class: Option<(u16, u16)> = None; // (class_idx, view_func_idx)
        for (ci, cls) in self.module.classes.iter().enumerate() {
            for &(name_idx, func_idx) in &cls.methods {
                if let Some(Constant::Str(s)) = self.module.constants.get(name_idx as usize) {
                    if &**s == "view" || &**s == "build" {
                        target_class = Some((ci as u16, func_idx));
                        break;
                    }
                }
            }
            if target_class.is_some() { break; }
        }

        let (class_idx, view_func_idx) = match target_class {
            Some(t) => t,
            None => {
                eprintln!("[vm] no class with view/build method found");
                return VmResult::Ok(Value::Null);
            }
        };

        // Step 3: register class methods and fields as globals
        {
            let cls = &self.module.classes[class_idx as usize];
            // Register methods as globals so view() can call them via LoadGlobal
            let method_pairs: Vec<(Box<str>, u16)> = cls.methods.iter()
                .filter_map(|&(name_idx, func_idx)| {
                    if let Some(Constant::Str(s)) = self.module.constants.get(name_idx as usize) {
                        Some((s.clone(), func_idx))
                    } else { None }
                })
                .collect();
            for (name, func_idx) in method_pairs {
                self.globals.insert(name, Value::FuncRef(func_idx));
            }
        }

        // Step 4: create instance
        let instance = HeapObject::Instance {
            class_id: class_idx,
            fields: std::collections::HashMap::new(),
        };
        let instance_id = self.heap.alloc(instance);
        let instance_val = Value::ObjRef(instance_id);

        // Step 5: call view(self)
        let base = self.stack.len();
        self.stack.push(instance_val);
        self.frames.push(CallFrame {
            func_idx: view_func_idx,
            ip: 0,
            base,
        });

        let result = self.execute();

        if self.ui_root.is_some() {
            let cls_name = self.module.classes.get(class_idx as usize)
                .and_then(|c| self.module.constants.get(c.name_idx as usize))
                .map(|c| match c { Constant::Str(s) => s.to_string(), _ => "?".into() })
                .unwrap_or("?".into());
            eprintln!("[vm] UI tree built from {}.view()", cls_name);
        }

        result
    }

    /// Main execution loop
    fn execute(&mut self) -> VmResult {
        loop {
            // GC check
            if self.heap.should_gc() {
                self.run_gc();
            }

            let frame = match self.frames.last() {
                Some(f) => f,
                None => return VmResult::Ok(self.stack.pop().unwrap_or(Value::Null)),
            };
            let fi = frame.func_idx as usize;
            let ip = frame.ip;
            let base = frame.base;

            let code = &self.module.functions[fi].code;
            if ip >= code.len() {
                self.frames.pop();
                continue;
            }

            let byte = code[ip];
            let op = match Op::from_byte(byte) {
                Some(op) => op,
                None => return VmResult::RuntimeError(format!("unknown opcode 0x{:02X} at {}", byte, ip)),
            };

            // Advance IP before executing (so jumps can override)
            let mut next_ip = ip + 1;

            match op {
                // ── Constants ──
                Op::Const => {
                    let idx = self.read_u16(fi, &mut next_ip);
                    let val = match self.module.constants.get(idx as usize) {
                        Some(Constant::Int(n)) => Value::Int(*n),
                        Some(Constant::Float(f)) => Value::Float(*f),
                        Some(Constant::Str(s)) => Value::Str(s.clone()),
                        None => return self.err(fi, ip, "const index out of bounds"),
                    };
                    self.push(val);
                }
                Op::IntLit => {
                    let n = self.read_i64(fi, &mut next_ip);
                    self.push(Value::Int(n));
                }
                Op::FloatLit => {
                    let f = self.read_f64(fi, &mut next_ip);
                    self.push(Value::Float(f));
                }
                Op::True => self.push(Value::Bool(true)),
                Op::False => self.push(Value::Bool(false)),
                Op::Null => self.push(Value::Null),

                // ── Arithmetic ──
                Op::Add => {
                    let b = self.pop();
                    let a = self.pop();
                    let r = match (&a, &b) {
                        (Value::Int(x), Value::Int(y)) => Value::Int(x.wrapping_add(*y)),
                        (Value::Float(x), Value::Float(y)) => Value::Float(x + y),
                        (Value::Int(x), Value::Float(y)) => Value::Float(*x as f64 + y),
                        (Value::Float(x), Value::Int(y)) => Value::Float(x + *y as f64),
                        (Value::Str(x), Value::Str(y)) => {
                            let mut s = x.to_string();
                            s.push_str(y);
                            Value::Str(s.into())
                        }
                        (Value::Str(x), other) => {
                            Value::Str(format!("{x}{other}").into())
                        }
                        (other, Value::Str(y)) => {
                            Value::Str(format!("{other}{y}").into())
                        }
                        (Value::Null, _) | (_, Value::Null) => Value::Null,
                        _ => return self.err(fi, ip, &format!("cannot add {} + {}", a.type_name(), b.type_name())),
                    };
                    self.push(r);
                }
                Op::Sub => { if let Some(e) = self.binary_num(fi, ip, |a, b| a - b, |a, b| a - b) { return e; } }
                Op::Mul => { if let Some(e) = self.binary_num(fi, ip, |a, b| a * b, |a, b| a * b) { return e; } }
                Op::Div => {
                    let b = self.pop();
                    let a = self.pop();
                    match (&a, &b) {
                        (Value::Int(_), Value::Int(0)) => return self.err(fi, ip, "division by zero"),
                        (Value::Int(x), Value::Int(y)) => self.push(Value::Int(x / y)),
                        (Value::Float(x), Value::Float(y)) => self.push(Value::Float(x / y)),
                        (Value::Int(x), Value::Float(y)) => self.push(Value::Float(*x as f64 / y)),
                        (Value::Float(x), Value::Int(y)) => self.push(Value::Float(x / *y as f64)),
                        (Value::Null, _) | (_, Value::Null) => self.push(Value::Null),
                        _ => return self.err(fi, ip, "div: expected numbers"),
                    }
                }
                Op::Mod => {
                    let b = self.pop();
                    let a = self.pop();
                    match (&a, &b) {
                        (Value::Int(x), Value::Int(y)) => {
                            if *y == 0 { return self.err(fi, ip, "modulo by zero"); }
                            self.push(Value::Int(x % y));
                        }
                        _ => return self.err(fi, ip, "mod: expected integers"),
                    }
                }
                Op::Neg => {
                    let a = self.pop();
                    match a {
                        Value::Int(n) => self.push(Value::Int(-n)),
                        Value::Float(n) => self.push(Value::Float(-n)),
                        Value::Null => self.push(Value::Null),
                        _ => return self.err(fi, ip, "neg: expected number"),
                    }
                }

                // ── Comparison ──
                Op::Eq => { let b = self.pop(); let a = self.pop(); self.push(Value::Bool(a == b)); }
                Op::NotEq => { let b = self.pop(); let a = self.pop(); self.push(Value::Bool(a != b)); }
                Op::Lt => { if let Some(e) = self.binary_cmp(fi, ip, |a, b| a < b, |a, b| a < b) { return e; } }
                Op::Gt => { if let Some(e) = self.binary_cmp(fi, ip, |a, b| a > b, |a, b| a > b) { return e; } }
                Op::LtEq => { if let Some(e) = self.binary_cmp(fi, ip, |a, b| a <= b, |a, b| a <= b) { return e; } }
                Op::GtEq => { if let Some(e) = self.binary_cmp(fi, ip, |a, b| a >= b, |a, b| a >= b) { return e; } }

                // ── Logic ──
                Op::And => { let b = self.pop(); let a = self.pop(); self.push(Value::Bool(a.is_truthy() && b.is_truthy())); }
                Op::Or => { let b = self.pop(); let a = self.pop(); self.push(Value::Bool(a.is_truthy() || b.is_truthy())); }
                Op::Not => { let a = self.pop(); self.push(Value::Bool(!a.is_truthy())); }

                // ── Variables ──
                Op::LoadLocal => {
                    let slot = self.read_u16(fi, &mut next_ip) as usize;
                    let idx = base + slot;
                    let val = self.stack.get(idx).cloned().unwrap_or(Value::Null);
                    self.push(val);
                }
                Op::StoreLocal => {
                    let slot = self.read_u16(fi, &mut next_ip) as usize;
                    let val = self.peek().clone();
                    let idx = base + slot;
                    if idx < self.stack.len() {
                        self.stack[idx] = val;
                    }
                }
                Op::LoadGlobal => {
                    let name_idx = self.read_u16(fi, &mut next_ip);
                    let name = self.const_str(name_idx);
                    let val = self.globals.get(name.as_ref()).cloned().unwrap_or(Value::Null);
                    self.push(val);
                }
                Op::StoreGlobal => {
                    let name_idx = self.read_u16(fi, &mut next_ip);
                    let name = self.const_str(name_idx);
                    let val = self.peek().clone();
                    self.globals.insert(name, val);
                }
                Op::LoadUpvalue => {
                    let _idx = self.read_u16(fi, &mut next_ip);
                    // TODO: closure upvalue loading
                    self.push(Value::Null);
                }
                Op::StoreUpvalue => {
                    let _idx = self.read_u16(fi, &mut next_ip);
                    // TODO: closure upvalue storing
                }

                // ── Fields ──
                Op::GetField => {
                    let name_idx = self.read_u16(fi, &mut next_ip);
                    let name = self.const_str(name_idx);
                    let obj = self.pop();
                    match obj {
                        Value::ObjRef(id) => {
                            let val = match self.heap.get(id) {
                                Some(HeapObject::Instance { fields, .. }) => {
                                    fields.get(name.as_ref()).cloned().unwrap_or(Value::Null)
                                }
                                Some(HeapObject::UiNode { props, .. }) => {
                                    props.get(name.as_ref()).cloned().unwrap_or(Value::Null)
                                }
                                _ => Value::Null,
                            };
                            self.push(val);
                        }
                        _ => { self.push(Value::Null); }
                    }
                }
                Op::SetField => {
                    let name_idx = self.read_u16(fi, &mut next_ip);
                    let name = self.const_str(name_idx);
                    let val = self.pop();
                    let obj = self.pop();
                    if let Value::ObjRef(id) = obj {
                        if let Some(HeapObject::Instance { fields, .. }) = self.heap.get_mut(id) {
                            fields.insert(name, val);
                        }
                    }
                }
                Op::GetIndex => {
                    let idx = self.pop();
                    let obj = self.pop();
                    match (&obj, &idx) {
                        (Value::ObjRef(id), Value::Int(i)) => {
                            let val = match self.heap.get(*id) {
                                Some(HeapObject::List(items)) => {
                                    items.get(*i as usize).cloned().unwrap_or(Value::Null)
                                }
                                _ => Value::Null,
                            };
                            self.push(val);
                        }
                        _ => self.push(Value::Null),
                    }
                }
                Op::SetIndex => {
                    let val = self.pop();
                    let idx = self.pop();
                    let obj = self.pop();
                    if let (Value::ObjRef(id), Value::Int(i)) = (&obj, &idx) {
                        if let Some(HeapObject::List(items)) = self.heap.get_mut(*id) {
                            let i = *i as usize;
                            if i < items.len() { items[i] = val; }
                        }
                    }
                }

                // ── Control flow ──
                Op::Jump => {
                    let offset = self.read_i16(fi, &mut next_ip);
                    next_ip = (next_ip as isize + offset as isize) as usize;
                }
                Op::JumpIfFalse => {
                    let offset = self.read_i16(fi, &mut next_ip);
                    let cond = self.pop();
                    if !cond.is_truthy() {
                        next_ip = (next_ip as isize + offset as isize) as usize;
                    }
                }
                Op::JumpIfTrue => {
                    let offset = self.read_i16(fi, &mut next_ip);
                    let cond = self.pop();
                    if cond.is_truthy() {
                        next_ip = (next_ip as isize + offset as isize) as usize;
                    }
                }
                Op::Loop => {
                    let back = self.read_u16(fi, &mut next_ip);
                    next_ip = next_ip.wrapping_sub(back as usize);
                }

                // ── Functions ──
                Op::Call => {
                    let argc = code[next_ip]; next_ip += 1;
                    let func_val = self.stack[self.stack.len() - 1 - argc as usize].clone();
                    match func_val {
                        Value::FuncRef(fidx) => {
                            let new_base = self.stack.len() - argc as usize;
                            // Remove the function ref from the stack
                            self.stack.remove(new_base - 1);
                            let new_base = new_base - 1;
                            self.frames.last_mut().unwrap().ip = next_ip;
                            self.frames.push(CallFrame { func_idx: fidx, ip: 0, base: new_base });
                            continue; // skip ip update at end
                        }
                        Value::NativeRef(nidx) => {
                            let args_start = self.stack.len() - argc as usize;
                            let args: Vec<Value> = self.stack[args_start..].to_vec();
                            self.stack.truncate(args_start);
                            self.stack.pop(); // remove function ref
                            match self.natives.get(nidx) {
                                Some(nf) => {
                                    let func = nf.func;
                                    match func(&args) {
                                        Ok(v) => self.push(v),
                                        Err(e) => return self.err(fi, ip, &e),
                                    }
                                }
                                None => return self.err(fi, ip, &format!("native #{} not found", nidx)),
                            }
                        }
                        Value::ObjRef(id) => {
                            // Check if it's a Closure
                            let maybe_fidx = match self.heap.get(id) {
                                Some(HeapObject::Closure { func_id, .. }) => Some(*func_id),
                                _ => None,
                            };
                            if let Some(fidx) = maybe_fidx {
                                let new_base = self.stack.len() - argc as usize;
                                self.stack.remove(new_base - 1);
                                let new_base = new_base - 1;
                                self.frames.last_mut().unwrap().ip = next_ip;
                                self.frames.push(CallFrame { func_idx: fidx, ip: 0, base: new_base });
                                continue;
                            } else {
                                // Non-callable object → return Null
                                let args_start = self.stack.len() - argc as usize;
                                self.stack.truncate(args_start);
                                self.stack.pop();
                                self.push(Value::Null);
                            }
                        }
                        _ => {
                            // Tolerate calling Null/undefined (e.g. UI component stubs)
                            let args_start = self.stack.len() - argc as usize;
                            self.stack.truncate(args_start);
                            self.stack.pop(); // remove the non-callable ref
                            self.push(Value::Null);
                        }
                    }
                }
                Op::CallMethod => {
                    let name_idx = self.read_u16(fi, &mut next_ip);
                    let argc = code[next_ip]; next_ip += 1;
                    let _name = self.const_str(name_idx);
                    // TODO: method dispatch via class vtable
                    // For now: pop args + receiver, push null
                    for _ in 0..=argc { self.pop(); }
                    self.push(Value::Null);
                }
                Op::Return => {
                    let result = self.pop();
                    let frame = self.frames.pop().unwrap();
                    self.stack.truncate(frame.base);
                    if self.frames.is_empty() {
                        self.push(result);
                        return VmResult::Ok(self.stack.pop().unwrap_or(Value::Null));
                    }
                    self.push(result);
                    continue; // ip already set in parent frame
                }
                Op::Closure => {
                    let fidx = self.read_u16(fi, &mut next_ip);
                    let up_count = code[next_ip] as usize; next_ip += 1;
                    // Pop captured values from stack (pushed before Closure opcode)
                    let start = if self.stack.len() >= up_count {
                        self.stack.len() - up_count
                    } else { 0 };
                    let upvalues: Vec<Value> = self.stack.drain(start..).collect();
                    let obj = HeapObject::Closure { func_id: fidx, upvalues };
                    let id = self.heap.alloc(obj);
                    self.push(Value::ObjRef(id));
                }

                // ── Native FFI ──
                Op::CallNative => {
                    let native_idx = self.read_u16(fi, &mut next_ip);
                    let argc = code[next_ip]; next_ip += 1;
                    let args_start = self.stack.len() - argc as usize;
                    let args: Vec<Value> = self.stack[args_start..].to_vec();
                    self.stack.truncate(args_start);
                    match self.natives.get(native_idx) {
                        Some(nf) => {
                            let func = nf.func;
                            match func(&args) {
                                Ok(v) => self.push(v),
                                Err(e) => return self.err(fi, ip, &e),
                            }
                        }
                        None => return self.err(fi, ip, &format!("native #{} not found", native_idx)),
                    }
                }

                // ── Object creation ──
                Op::NewInstance => {
                    let class_idx = self.read_u16(fi, &mut next_ip);
                    let obj = HeapObject::Instance {
                        class_id: class_idx,
                        fields: HashMap::new(),
                    };
                    let id = self.heap.alloc(obj);
                    self.push(Value::ObjRef(id));
                }
                Op::NewList => {
                    let count = self.read_u16(fi, &mut next_ip) as usize;
                    let start = self.stack.len() - count;
                    let items: Vec<Value> = self.stack[start..].to_vec();
                    self.stack.truncate(start);
                    let id = self.heap.alloc(HeapObject::List(items));
                    self.push(Value::ObjRef(id));
                }
                Op::NewMap => {
                    let count = self.read_u16(fi, &mut next_ip) as usize;
                    let start = self.stack.len() - count * 2;
                    let mut pairs = Vec::new();
                    for i in 0..count {
                        let k = self.stack[start + i * 2].clone();
                        let v = self.stack[start + i * 2 + 1].clone();
                        pairs.push((k, v));
                    }
                    self.stack.truncate(start);
                    let id = self.heap.alloc(HeapObject::Map(pairs));
                    self.push(Value::ObjRef(id));
                }

                // ── Stack ──
                Op::Pop => { self.pop(); }
                Op::Dup => { let v = self.peek().clone(); self.push(v); }
                Op::Swap => {
                    let len = self.stack.len();
                    if len >= 2 { self.stack.swap(len - 1, len - 2); }
                }

                // ── UI ──
                Op::UiBegin => {
                    let comp_idx = self.read_u16(fi, &mut next_ip);
                    let node = HeapObject::UiNode {
                        component_id: comp_idx,
                        props: HashMap::new(),
                        children: Vec::new(),
                        event_handlers: HashMap::new(),
                    };
                    let id = self.heap.alloc(node);
                    // Attach to parent in ui_stack immediately
                    if let Some(&parent_id) = self.ui_stack.last() {
                        if let Some(HeapObject::UiNode { children, .. }) = self.heap.get_mut(parent_id) {
                            children.push(id);
                        }
                    }
                    self.ui_stack.push(id);
                }
                Op::UiEnd => {
                    // Pop current node from ui_stack
                    if let Some(child_id) = self.ui_stack.pop() {
                        if self.ui_stack.is_empty() {
                            // This was the root node
                            self.ui_root = Some(child_id);
                        }
                    }
                    // Push Null so the following Pop doesn't eat a real value
                    self.push(Value::Null);
                }
                Op::UiProp => {
                    let prop_idx = self.read_u16(fi, &mut next_ip);
                    let prop_name = self.const_str(prop_idx);
                    let val = self.pop();
                    // Set prop on the current node (top of ui_stack)
                    if let Some(&node_id) = self.ui_stack.last() {
                        if let Some(HeapObject::UiNode { props, .. }) = self.heap.get_mut(node_id) {
                            props.insert(prop_name, val);
                        }
                    }
                }
                Op::UiEvent => {
                    let event_idx = self.read_u16(fi, &mut next_ip);
                    let event_name = self.const_str(event_idx);
                    let handler = self.pop();
                    if let Some(&node_id) = self.ui_stack.last() {
                        if let Some(HeapObject::UiNode { event_handlers, .. }) = self.heap.get_mut(node_id) {
                            event_handlers.insert(event_name, handler);
                        }
                    }
                }
                Op::UiModifier => {
                    let _mod_idx = self.read_u16(fi, &mut next_ip);
                    let _argc = code[next_ip]; next_ip += 1;
                    // TODO: apply modifier to current UI node
                }

                // ── Debug ──
                Op::DebugPrint => {
                    let v = self.peek();
                    eprintln!("[debug] {}", v);
                }
                Op::Breakpoint => {
                    eprintln!("[breakpoint] ip={} stack_depth={}", ip, self.stack.len());
                }

                Op::Halt => return VmResult::Halt,
            }

            // Update IP
            if let Some(frame) = self.frames.last_mut() {
                frame.ip = next_ip;
            }
        }
    }

    // ── Helpers ──

    fn push(&mut self, val: Value) {
        self.stack.push(val);
    }

    fn pop(&mut self) -> Value {
        self.stack.pop().unwrap_or(Value::Null)
    }

    fn peek(&self) -> &Value {
        self.stack.last().unwrap_or(&Value::Null)
    }

    fn read_u16(&self, fi: usize, ip: &mut usize) -> u16 {
        let code = &self.module.functions[fi].code;
        let v = u16::from_le_bytes([code[*ip], code[*ip + 1]]);
        *ip += 2;
        v
    }

    fn read_i16(&self, fi: usize, ip: &mut usize) -> i16 {
        let code = &self.module.functions[fi].code;
        let v = i16::from_le_bytes([code[*ip], code[*ip + 1]]);
        *ip += 2;
        v
    }

    fn read_i64(&self, fi: usize, ip: &mut usize) -> i64 {
        let code = &self.module.functions[fi].code;
        let mut b = [0u8; 8];
        b.copy_from_slice(&code[*ip..*ip + 8]);
        *ip += 8;
        i64::from_le_bytes(b)
    }

    fn read_f64(&self, fi: usize, ip: &mut usize) -> f64 {
        let code = &self.module.functions[fi].code;
        let mut b = [0u8; 8];
        b.copy_from_slice(&code[*ip..*ip + 8]);
        *ip += 8;
        f64::from_le_bytes(b)
    }

    fn const_str(&self, idx: u16) -> Box<str> {
        match self.module.constants.get(idx as usize) {
            Some(Constant::Str(s)) => s.clone(),
            _ => format!("<const#{}>", idx).into(),
        }
    }

    /// Returns Some(VmResult) on error, None on success
    fn binary_num<FI, FF>(&mut self, fi: usize, ip: usize, int_op: FI, float_op: FF) -> Option<VmResult>
    where FI: Fn(i64, i64) -> i64, FF: Fn(f64, f64) -> f64
    {
        let b = self.pop();
        let a = self.pop();
        match (&a, &b) {
            (Value::Int(x), Value::Int(y)) => { self.push(Value::Int(int_op(*x, *y))); None }
            (Value::Float(x), Value::Float(y)) => { self.push(Value::Float(float_op(*x, *y))); None }
            (Value::Int(x), Value::Float(y)) => { self.push(Value::Float(float_op(*x as f64, *y))); None }
            (Value::Float(x), Value::Int(y)) => { self.push(Value::Float(float_op(*x, *y as f64))); None }
            // Tolerate Null in arithmetic → Null
            (Value::Null, _) | (_, Value::Null) => { self.push(Value::Null); None }
            _ => Some(self.err(fi, ip, &format!("expected numbers, got {} and {}", a.type_name(), b.type_name()))),
        }
    }

    /// Returns Some(VmResult) on error, None on success
    fn binary_cmp<FI, FF>(&mut self, fi: usize, ip: usize, int_op: FI, float_op: FF) -> Option<VmResult>
    where FI: Fn(i64, i64) -> bool, FF: Fn(f64, f64) -> bool
    {
        let b = self.pop();
        let a = self.pop();
        match (&a, &b) {
            (Value::Int(x), Value::Int(y)) => { self.push(Value::Bool(int_op(*x, *y))); None }
            (Value::Float(x), Value::Float(y)) => { self.push(Value::Bool(float_op(*x, *y))); None }
            (Value::Int(x), Value::Float(y)) => { self.push(Value::Bool(float_op(*x as f64, *y))); None }
            (Value::Float(x), Value::Int(y)) => { self.push(Value::Bool(float_op(*x, *y as f64))); None }
            // Tolerate Null in comparisons → always false
            (Value::Null, _) | (_, Value::Null) => { self.push(Value::Bool(false)); None }
            _ => Some(self.err(fi, ip, "comparison requires numbers")),
        }
    }

    fn err(&self, fi: usize, ip: usize, msg: &str) -> VmResult {
        let func = &self.module.functions[fi];
        let line = func.line_at(ip as u32);
        let fname = match self.module.constants.get(func.name_idx as usize) {
            Some(Constant::Str(s)) => s.to_string(),
            _ => format!("<func#{}>", fi),
        };
        VmResult::RuntimeError(format!("[line {}] in {}: {}", line, fname, msg))
    }

    fn run_gc(&mut self) {
        // Mark roots: stack values + globals
        let stack_refs: Vec<u32> = self.stack.iter().filter_map(|v| {
            if let Value::ObjRef(id) = v { Some(*id) } else { None }
        }).collect();
        let global_refs: Vec<u32> = self.globals.values().filter_map(|v| {
            if let Value::ObjRef(id) = v { Some(*id) } else { None }
        }).collect();

        for id in stack_refs { self.heap.mark(id); }
        for id in global_refs { self.heap.mark(id); }
        if let Some(ui) = self.ui_root { self.heap.mark(ui); }

        self.heap.sweep();
    }

    /// Fire an event handler on a UI node by name.
    /// Returns Ok if handler found and executed, RuntimeError otherwise.
    pub fn fire_event(&mut self, node_id: u32, event_name: &str) -> VmResult {
        // Look up the event handler on the node
        let handler = match self.heap.get(node_id) {
            Some(HeapObject::UiNode { event_handlers, .. }) => {
                event_handlers.get(event_name).cloned()
            }
            _ => None,
        };

        match handler {
            Some(Value::FuncRef(func_idx)) => {
                let base = self.stack.len();
                self.frames.push(CallFrame {
                    func_idx,
                    ip: 0,
                    base,
                });
                self.execute()
            }
            Some(Value::ObjRef(closure_id)) => {
                // Closure stored as ObjRef - extract func_idx and upvalues
                let closure_info = match self.heap.get(closure_id) {
                    Some(HeapObject::Closure { func_id, upvalues, .. }) =>
                        Some((*func_id, upvalues.clone())),
                    _ => None,
                };
                if let Some((fi, upvalues)) = closure_info {
                    let base = self.stack.len();
                    // Push upvalues as locals (captured variables)
                    for uv in &upvalues {
                        self.stack.push(uv.clone());
                    }
                    self.frames.push(CallFrame {
                        func_idx: fi,
                        ip: 0,
                        base,
                    });
                    self.execute()
                } else {
                    VmResult::RuntimeError(format!(
                        "event '{}' handler is not callable on node {}",
                        event_name, node_id
                    ))
                }
            }
            Some(_) => VmResult::RuntimeError(format!(
                "event '{}' handler is not a function on node {}",
                event_name, node_id
            )),
            None => VmResult::Ok(Value::Null), // No handler, silently ignore
        }
    }

    /// Check if a UI node has a specific event handler
    pub fn has_event_handler(&self, node_id: u32, event_name: &str) -> bool {
        match self.heap.get(node_id) {
            Some(HeapObject::UiNode { event_handlers, .. }) => {
                event_handlers.contains_key(event_name)
            }
            _ => false,
        }
    }

    /// Rebuild the UI tree by re-calling the view() method.
    /// Used after event handlers modify state.
    pub fn rebuild_ui(&mut self) -> VmResult {
        // Clear old UI tree
        self.ui_root = None;
        self.ui_stack.clear();

        // Find the view/build method again
        let mut view_func_idx: Option<u16> = None;
        for cls in &self.module.classes {
            for &(name_idx, func_idx) in &cls.methods {
                if let Some(Constant::Str(s)) = self.module.constants.get(name_idx as usize) {
                    if &**s == "view" || &**s == "build" {
                        view_func_idx = Some(func_idx);
                        break;
                    }
                }
            }
            if view_func_idx.is_some() { break; }
        }

        let func_idx = match view_func_idx {
            Some(fi) => fi,
            None => return VmResult::Ok(Value::Null),
        };

        let base = self.stack.len();
        self.stack.push(Value::Null); // self placeholder
        self.frames.push(CallFrame { func_idx, ip: 0, base });
        self.execute()
    }

    /// Get the current UI tree as a debug string
    pub fn dump_ui_tree(&self) -> String {
        match self.ui_root {
            Some(id) => self.dump_ui_node(id, 0),
            None => "(no UI tree)".into(),
        }
    }

    fn dump_ui_node(&self, id: u32, indent: usize) -> String {
        let pad = "  ".repeat(indent);
        match self.heap.get(id) {
            Some(HeapObject::UiNode { component_id, props, children, .. }) => {
                let comp_name = self.const_str(*component_id);
                let mut s = format!("{pad}<{comp_name}");
                for (k, v) in props {
                    s.push_str(&format!(" {k}={v}"));
                }
                if children.is_empty() {
                    s.push_str(" />\n");
                } else {
                    s.push_str(">\n");
                    for &child in children {
                        s.push_str(&self.dump_ui_node(child, indent + 1));
                    }
                    s.push_str(&format!("{pad}</{comp_name}>\n"));
                }
                s
            }
            _ => format!("{pad}<unknown@{id} />\n"),
        }
    }
}
