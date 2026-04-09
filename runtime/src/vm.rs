//! LumiScript Virtual Machine — stack-based bytecode interpreter
//!
//! Execution model:
//! - Value stack for operands
//! - Call frames for function invocation
//! - GC heap for objects
//! - Native FFI for Rust interop

use crate::gc::Heap;
use crate::native::NativeRegistry;
use lumi_bytecode::chunk::{Constant, Module};
use lumi_bytecode::op::Op;
use lumi_bytecode::value::{HeapObject, Value};
use std::collections::HashMap;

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

#[derive(Debug, Clone)]
enum CallableTarget {
    Closure(u16, Vec<Value>),
    BoundMethod(Value, Box<str>),
    None,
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
        self.frames.push(CallFrame {
            func_idx: entry,
            ip: 0,
            base: 0,
        });
        self.execute()
    }

    /// Call a specific function by name (for event handlers etc.)
    pub fn call_function(&mut self, name: &str, args: &[Value]) -> VmResult {
        // Find function by name
        let func_idx = self.module.functions.iter().position(|f| {
            if let Some(Constant::Str(n)) = self.module.constants.get(f.name_idx as usize) {
                &**n == name
            } else {
                false
            }
        });
        match func_idx {
            Some(idx) => {
                let base = self.stack.len();
                for arg in args {
                    self.stack.push(arg.clone());
                }
                self.frames.push(CallFrame {
                    func_idx: idx as u16,
                    ip: 0,
                    base,
                });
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
            if target_class.is_some() {
                break;
            }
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
            let method_pairs: Vec<(Box<str>, u16)> = cls
                .methods
                .iter()
                .filter_map(|&(name_idx, func_idx)| {
                    if let Some(Constant::Str(s)) = self.module.constants.get(name_idx as usize) {
                        Some((s.clone(), func_idx))
                    } else {
                        None
                    }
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
            let cls_name = self
                .module
                .classes
                .get(class_idx as usize)
                .and_then(|c| self.module.constants.get(c.name_idx as usize))
                .map(|c| match c {
                    Constant::Str(s) => s.to_string(),
                    _ => "?".into(),
                })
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
                None => {
                    return VmResult::RuntimeError(format!(
                        "unknown opcode 0x{:02X} at {}",
                        byte, ip
                    ))
                }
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
                        (Value::ObjRef(left), Value::ObjRef(right))
                            if matches!(self.heap.get(*left), Some(HeapObject::List(_)))
                                && matches!(self.heap.get(*right), Some(HeapObject::List(_))) =>
                        {
                            let mut merged = match self.heap.get(*left) {
                                Some(HeapObject::List(items)) => items.clone(),
                                _ => Vec::new(),
                            };
                            if let Some(HeapObject::List(items)) = self.heap.get(*right) {
                                merged.extend(items.iter().cloned());
                            }
                            Value::ObjRef(self.heap.alloc(HeapObject::List(merged)))
                        }
                        (Value::Str(x), other) => Value::Str(format!("{x}{other}").into()),
                        (other, Value::Str(y)) => Value::Str(format!("{other}{y}").into()),
                        (Value::Null, _) | (_, Value::Null) => Value::Null,
                        _ => {
                            return self.err(
                                fi,
                                ip,
                                &format!("cannot add {} + {}", a.type_name(), b.type_name()),
                            )
                        }
                    };
                    self.push(r);
                }
                Op::Sub => {
                    if let Some(e) = self.binary_num(fi, ip, |a, b| a - b, |a, b| a - b) {
                        return e;
                    }
                }
                Op::Mul => {
                    if let Some(e) = self.binary_num(fi, ip, |a, b| a * b, |a, b| a * b) {
                        return e;
                    }
                }
                Op::Div => {
                    let b = self.pop();
                    let a = self.pop();
                    match (&a, &b) {
                        (Value::Int(_), Value::Int(0)) => {
                            return self.err(fi, ip, "division by zero")
                        }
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
                            if *y == 0 {
                                return self.err(fi, ip, "modulo by zero");
                            }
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
                Op::Eq => {
                    let b = self.pop();
                    let a = self.pop();
                    self.push(Value::Bool(a == b));
                }
                Op::NotEq => {
                    let b = self.pop();
                    let a = self.pop();
                    self.push(Value::Bool(a != b));
                }
                Op::Lt => {
                    if let Some(e) = self.binary_cmp(fi, ip, |a, b| a < b, |a, b| a < b) {
                        return e;
                    }
                }
                Op::Gt => {
                    if let Some(e) = self.binary_cmp(fi, ip, |a, b| a > b, |a, b| a > b) {
                        return e;
                    }
                }
                Op::LtEq => {
                    if let Some(e) = self.binary_cmp(fi, ip, |a, b| a <= b, |a, b| a <= b) {
                        return e;
                    }
                }
                Op::GtEq => {
                    if let Some(e) = self.binary_cmp(fi, ip, |a, b| a >= b, |a, b| a >= b) {
                        return e;
                    }
                }

                // ── Logic ──
                Op::And => {
                    let b = self.pop();
                    let a = self.pop();
                    self.push(Value::Bool(a.is_truthy() && b.is_truthy()));
                }
                Op::Or => {
                    let b = self.pop();
                    let a = self.pop();
                    self.push(Value::Bool(a.is_truthy() || b.is_truthy()));
                }
                Op::Not => {
                    let a = self.pop();
                    self.push(Value::Bool(!a.is_truthy()));
                }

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
                    let val = self
                        .globals
                        .get(name.as_ref())
                        .cloned()
                        .or_else(|| self.resolve_builtin_global(name.as_ref()))
                        .unwrap_or(Value::Null);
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
                    let val = self.resolve_field_value(obj, name.as_ref());
                    self.push(val);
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
                            if i < items.len() {
                                items[i] = val;
                            }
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
                    let argc = code[next_ip];
                    next_ip += 1;
                    let func_val = self.stack[self.stack.len() - 1 - argc as usize].clone();
                    match func_val {
                        Value::FuncRef(fidx) => {
                            let new_base = self.stack.len() - argc as usize;
                            // Remove the function ref from the stack
                            self.stack.remove(new_base - 1);
                            let new_base = new_base - 1;
                            self.frames.last_mut().unwrap().ip = next_ip;
                            self.frames.push(CallFrame {
                                func_idx: fidx,
                                ip: 0,
                                base: new_base,
                            });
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
                                None => {
                                    return self.err(fi, ip, &format!("native #{} not found", nidx))
                                }
                            }
                        }
                        Value::ObjRef(id) => match self.resolve_callable_object(id) {
                            CallableTarget::Closure(fidx, upvalues) => {
                                let args_start = self.stack.len() - argc as usize;
                                let closure_slot = args_start - 1;
                                self.stack.remove(closure_slot);
                                for (offset, upvalue) in upvalues.iter().cloned().enumerate() {
                                    self.stack.insert(closure_slot + offset, upvalue);
                                }
                                self.frames.last_mut().unwrap().ip = next_ip;
                                self.frames.push(CallFrame {
                                    func_idx: fidx,
                                    ip: 0,
                                    base: closure_slot,
                                });
                                continue;
                            }
                            CallableTarget::BoundMethod(receiver, method) => {
                                // Non-callable object → return Null
                                let args_start = self.stack.len() - argc as usize;
                                let args: Vec<Value> = self.stack[args_start..].to_vec();
                                self.stack.truncate(args_start);
                                self.stack.pop();
                                match self.call_bound_method(&receiver, method.as_ref(), &args) {
                                    Ok(value) => self.push(value),
                                    Err(error) => return self.err(fi, ip, &error),
                                }
                            }
                            CallableTarget::None => {
                                let args_start = self.stack.len() - argc as usize;
                                self.stack.truncate(args_start);
                                self.stack.pop();
                                self.push(Value::Null);
                            }
                        },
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
                    let argc = code[next_ip];
                    next_ip += 1;
                    let _name = self.const_str(name_idx);
                    // TODO: method dispatch via class vtable
                    // For now: pop args + receiver, push null
                    for _ in 0..=argc {
                        self.pop();
                    }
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
                    let up_count = code[next_ip] as usize;
                    next_ip += 1;
                    // Pop captured values from stack (pushed before Closure opcode)
                    let start = if self.stack.len() >= up_count {
                        self.stack.len() - up_count
                    } else {
                        0
                    };
                    let upvalues: Vec<Value> = self.stack.drain(start..).collect();
                    let obj = HeapObject::Closure {
                        func_id: fidx,
                        upvalues,
                    };
                    let id = self.heap.alloc(obj);
                    self.push(Value::ObjRef(id));
                }

                // ── Native FFI ──
                Op::CallNative => {
                    let native_idx = self.read_u16(fi, &mut next_ip);
                    let argc = code[next_ip];
                    next_ip += 1;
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
                        None => {
                            return self.err(fi, ip, &format!("native #{} not found", native_idx))
                        }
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
                Op::Pop => {
                    self.pop();
                }
                Op::Dup => {
                    let v = self.peek().clone();
                    self.push(v);
                }
                Op::Swap => {
                    let len = self.stack.len();
                    if len >= 2 {
                        self.stack.swap(len - 1, len - 2);
                    }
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
                        if let Some(HeapObject::UiNode { children, .. }) =
                            self.heap.get_mut(parent_id)
                        {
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
                        if let Some(HeapObject::UiNode { event_handlers, .. }) =
                            self.heap.get_mut(node_id)
                        {
                            event_handlers.insert(event_name, handler);
                        }
                    }
                }
                Op::UiModifier => {
                    let _mod_idx = self.read_u16(fi, &mut next_ip);
                    let _argc = code[next_ip];
                    next_ip += 1;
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
    fn binary_num<FI, FF>(
        &mut self,
        fi: usize,
        ip: usize,
        int_op: FI,
        float_op: FF,
    ) -> Option<VmResult>
    where
        FI: Fn(i64, i64) -> i64,
        FF: Fn(f64, f64) -> f64,
    {
        let b = self.pop();
        let a = self.pop();
        match (&a, &b) {
            (Value::Int(x), Value::Int(y)) => {
                self.push(Value::Int(int_op(*x, *y)));
                None
            }
            (Value::Float(x), Value::Float(y)) => {
                self.push(Value::Float(float_op(*x, *y)));
                None
            }
            (Value::Int(x), Value::Float(y)) => {
                self.push(Value::Float(float_op(*x as f64, *y)));
                None
            }
            (Value::Float(x), Value::Int(y)) => {
                self.push(Value::Float(float_op(*x, *y as f64)));
                None
            }
            // Tolerate Null in arithmetic → Null
            (Value::Null, _) | (_, Value::Null) => {
                self.push(Value::Null);
                None
            }
            _ => Some(self.err(
                fi,
                ip,
                &format!(
                    "expected numbers, got {} and {}",
                    a.type_name(),
                    b.type_name()
                ),
            )),
        }
    }

    /// Returns Some(VmResult) on error, None on success
    fn binary_cmp<FI, FF>(
        &mut self,
        fi: usize,
        ip: usize,
        int_op: FI,
        float_op: FF,
    ) -> Option<VmResult>
    where
        FI: Fn(i64, i64) -> bool,
        FF: Fn(f64, f64) -> bool,
    {
        let b = self.pop();
        let a = self.pop();
        match (&a, &b) {
            (Value::Int(x), Value::Int(y)) => {
                self.push(Value::Bool(int_op(*x, *y)));
                None
            }
            (Value::Float(x), Value::Float(y)) => {
                self.push(Value::Bool(float_op(*x, *y)));
                None
            }
            (Value::Int(x), Value::Float(y)) => {
                self.push(Value::Bool(float_op(*x as f64, *y)));
                None
            }
            (Value::Float(x), Value::Int(y)) => {
                self.push(Value::Bool(float_op(*x, *y as f64)));
                None
            }
            // Tolerate Null in comparisons → always false
            (Value::Null, _) | (_, Value::Null) => {
                self.push(Value::Bool(false));
                None
            }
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

    fn resolve_builtin_global(&mut self, name: &str) -> Option<Value> {
        if let Some(native_idx) = self.natives.find_global(name) {
            return Some(Value::NativeRef(native_idx));
        }

        let module = match name {
            "Math" => Some("math"),
            "System" => Some("system"),
            "Log" => Some("log"),
            _ => None,
        }?;

        let namespace_id = self.heap.alloc(HeapObject::NativeNamespace {
            module: module.into(),
        });
        Some(Value::ObjRef(namespace_id))
    }

    fn resolve_field_value(&mut self, obj: Value, name: &str) -> Value {
        match obj {
            Value::Str(_) => {
                if Self::is_string_method(name) {
                    self.bind_method(obj, name)
                } else {
                    Value::Null
                }
            }
            Value::ObjRef(id) => {
                if let Some(value) = match self.heap.get(id) {
                    Some(HeapObject::Instance { fields, .. }) => fields.get(name).cloned(),
                    Some(HeapObject::UiNode { props, .. }) => props.get(name).cloned(),
                    _ => None,
                } {
                    return value;
                }

                if let Some(module) = match self.heap.get(id) {
                    Some(HeapObject::NativeNamespace { module }) => Some(module.clone()),
                    _ => None,
                } {
                    return self
                        .natives
                        .find(module.as_ref(), name)
                        .map(Value::NativeRef)
                        .unwrap_or(Value::Null);
                }

                if matches!(self.heap.get(id), Some(HeapObject::List(_))) && Self::is_list_method(name)
                {
                    return self.bind_method(Value::ObjRef(id), name);
                }

                if matches!(self.heap.get(id), Some(HeapObject::Map(_))) && Self::is_map_method(name)
                {
                    return self.bind_method(Value::ObjRef(id), name);
                }

                Value::Null
            }
            _ => Value::Null,
        }
    }

    fn bind_method(&mut self, receiver: Value, method: &str) -> Value {
        let id = self.heap.alloc(HeapObject::BoundMethod {
            receiver,
            method: method.into(),
        });
        Value::ObjRef(id)
    }

    fn resolve_callable_object(&self, id: u32) -> CallableTarget {
        match self.heap.get(id) {
            Some(HeapObject::Closure { func_id, upvalues }) => {
                CallableTarget::Closure(*func_id, upvalues.clone())
            }
            Some(HeapObject::BoundMethod { receiver, method }) => {
                CallableTarget::BoundMethod(receiver.clone(), method.clone())
            }
            _ => CallableTarget::None,
        }
    }

    fn call_bound_method(
        &mut self,
        receiver: &Value,
        method: &str,
        args: &[Value],
    ) -> Result<Value, String> {
        if let Some(text) = receiver.as_str() {
            return self.call_string_method(text, method, args);
        }

        if let Value::ObjRef(id) = receiver {
            if matches!(self.heap.get(*id), Some(HeapObject::List(_))) {
                return self.call_list_method(*id, method, args);
            }
            if matches!(self.heap.get(*id), Some(HeapObject::Map(_))) {
                return self.call_map_method(*id, method, args);
            }
        }

        Err(format!("method '{method}' is not available on {}", receiver.type_name()))
    }

    fn call_string_method(
        &mut self,
        text: &str,
        method: &str,
        args: &[Value],
    ) -> Result<Value, String> {
        match method {
            "length" => {
                Self::expect_arg_count(method, args, 0)?;
                Ok(Value::Int(text.chars().count() as i64))
            }
            "trim" => {
                Self::expect_arg_count(method, args, 0)?;
                Ok(Value::Str(text.trim().into()))
            }
            "contains" => {
                Self::expect_arg_count(method, args, 1)?;
                Ok(Value::Bool(text.contains(Self::expect_string_arg(method, args, 0)?)))
            }
            "startsWith" => {
                Self::expect_arg_count(method, args, 1)?;
                Ok(Value::Bool(text.starts_with(Self::expect_string_arg(method, args, 0)?)))
            }
            "endsWith" => {
                Self::expect_arg_count(method, args, 1)?;
                Ok(Value::Bool(text.ends_with(Self::expect_string_arg(method, args, 0)?)))
            }
            "replace" => {
                Self::expect_arg_count(method, args, 2)?;
                Ok(Value::Str(
                    text.replace(
                        Self::expect_string_arg(method, args, 0)?,
                        Self::expect_string_arg(method, args, 1)?,
                    )
                    .into(),
                ))
            }
            "split" => {
                Self::expect_arg_count(method, args, 1)?;
                let delimiter = Self::expect_string_arg(method, args, 0)?;
                let parts: Vec<Value> = if delimiter.is_empty() {
                    text.chars()
                        .map(|part| Value::Str(part.to_string().into()))
                        .collect()
                } else {
                    text.split(delimiter)
                        .map(|part| Value::Str(part.into()))
                        .collect()
                };
                Ok(Value::ObjRef(self.heap.alloc(HeapObject::List(parts))))
            }
            "toUpperCase" => {
                Self::expect_arg_count(method, args, 0)?;
                Ok(Value::Str(text.to_uppercase().into()))
            }
            "toLowerCase" => {
                Self::expect_arg_count(method, args, 0)?;
                Ok(Value::Str(text.to_lowercase().into()))
            }
            "reversed" => {
                Self::expect_arg_count(method, args, 0)?;
                Ok(Value::Str(text.chars().rev().collect::<String>().into()))
            }
            "isEmpty" => {
                Self::expect_arg_count(method, args, 0)?;
                Ok(Value::Bool(text.is_empty()))
            }
            "isNotEmpty" => {
                Self::expect_arg_count(method, args, 0)?;
                Ok(Value::Bool(!text.is_empty()))
            }
            "substring" => {
                if args.is_empty() || args.len() > 2 {
                    return Err("substring: expected start and optional end".into());
                }
                let start = Self::expect_int_arg(method, args, 0)?.max(0) as usize;
                let end = if args.len() == 2 {
                    Self::expect_int_arg(method, args, 1)?.max(0) as usize
                } else {
                    text.chars().count()
                };
                if end <= start {
                    return Ok(Value::Str("".into()));
                }
                let result: String = text
                    .chars()
                    .skip(start)
                    .take(end.saturating_sub(start))
                    .collect();
                Ok(Value::Str(result.into()))
            }
            _ => Err(format!("unknown String method '{method}'")),
        }
    }

    fn call_list_method(&mut self, id: u32, method: &str, args: &[Value]) -> Result<Value, String> {
        let items = match self.heap.get(id) {
            Some(HeapObject::List(items)) => items.clone(),
            _ => return Err("list receiver missing".into()),
        };

        match method {
            "length" => {
                Self::expect_arg_count(method, args, 0)?;
                Ok(Value::Int(items.len() as i64))
            }
            "get" => {
                Self::expect_arg_count(method, args, 1)?;
                let index = Self::expect_int_arg(method, args, 0)?;
                if index < 0 {
                    return Ok(Value::Null);
                }
                Ok(items.get(index as usize).cloned().unwrap_or(Value::Null))
            }
            "contains" => {
                Self::expect_arg_count(method, args, 1)?;
                Ok(Value::Bool(items.iter().any(|item| item == &args[0])))
            }
            "drop" => {
                Self::expect_arg_count(method, args, 1)?;
                let count = Self::expect_int_arg(method, args, 0)?.max(0) as usize;
                let remaining = items.into_iter().skip(count).collect();
                Ok(Value::ObjRef(self.heap.alloc(HeapObject::List(remaining))))
            }
            "dropLast" => {
                Self::expect_arg_count(method, args, 1)?;
                let count = Self::expect_int_arg(method, args, 0)?.max(0) as usize;
                let keep = items.len().saturating_sub(count);
                let remaining = items.into_iter().take(keep).collect();
                Ok(Value::ObjRef(self.heap.alloc(HeapObject::List(remaining))))
            }
            "join" => {
                Self::expect_arg_count(method, args, 1)?;
                let separator = Self::expect_string_arg(method, args, 0)?;
                let joined = items
                    .iter()
                    .map(|item| format!("{item}"))
                    .collect::<Vec<_>>()
                    .join(separator);
                Ok(Value::Str(joined.into()))
            }
            "first" => {
                Self::expect_arg_count(method, args, 0)?;
                Ok(items.first().cloned().unwrap_or(Value::Null))
            }
            "last" => {
                Self::expect_arg_count(method, args, 0)?;
                Ok(items.last().cloned().unwrap_or(Value::Null))
            }
            "isEmpty" => {
                Self::expect_arg_count(method, args, 0)?;
                Ok(Value::Bool(items.is_empty()))
            }
            "isNotEmpty" => {
                Self::expect_arg_count(method, args, 0)?;
                Ok(Value::Bool(!items.is_empty()))
            }
            _ => Err(format!("unknown List method '{method}'")),
        }
    }

    fn call_map_method(&self, id: u32, method: &str, args: &[Value]) -> Result<Value, String> {
        let pairs = match self.heap.get(id) {
            Some(HeapObject::Map(pairs)) => pairs,
            _ => return Err("map receiver missing".into()),
        };

        match method {
            "length" => {
                Self::expect_arg_count(method, args, 0)?;
                Ok(Value::Int(pairs.len() as i64))
            }
            "containsKey" => {
                Self::expect_arg_count(method, args, 1)?;
                Ok(Value::Bool(pairs.iter().any(|(key, _)| key == &args[0])))
            }
            "get" => {
                Self::expect_arg_count(method, args, 1)?;
                Ok(pairs
                    .iter()
                    .find(|(key, _)| key == &args[0])
                    .map(|(_, value)| value.clone())
                    .unwrap_or(Value::Null))
            }
            _ => Err(format!("unknown Map method '{method}'")),
        }
    }

    fn is_string_method(name: &str) -> bool {
        matches!(
            name,
            "length"
                | "trim"
                | "contains"
                | "startsWith"
                | "endsWith"
                | "replace"
                | "split"
                | "toUpperCase"
                | "toLowerCase"
                | "substring"
                | "reversed"
                | "isEmpty"
                | "isNotEmpty"
        )
    }

    fn is_list_method(name: &str) -> bool {
        matches!(
            name,
            "length"
                | "get"
                | "contains"
                | "drop"
                | "dropLast"
                | "join"
                | "first"
                | "last"
                | "isEmpty"
                | "isNotEmpty"
        )
    }

    fn is_map_method(name: &str) -> bool {
        matches!(name, "length" | "get" | "containsKey")
    }

    fn expect_arg_count(method: &str, args: &[Value], expected: usize) -> Result<(), String> {
        if args.len() == expected {
            Ok(())
        } else {
            Err(format!(
                "{method}: expected {expected} argument(s), got {}",
                args.len()
            ))
        }
    }

    fn expect_string_arg<'a>(
        method: &str,
        args: &'a [Value],
        index: usize,
    ) -> Result<&'a str, String> {
        match args.get(index) {
            Some(Value::Str(text)) => Ok(text),
            _ => Err(format!("{method}: expected string argument {}", index + 1)),
        }
    }

    fn expect_int_arg(method: &str, args: &[Value], index: usize) -> Result<i64, String> {
        match args.get(index) {
            Some(Value::Int(value)) => Ok(*value),
            _ => Err(format!("{method}: expected integer argument {}", index + 1)),
        }
    }

    fn run_gc(&mut self) {
        // Mark roots: stack values + globals
        let stack_refs: Vec<u32> = self
            .stack
            .iter()
            .filter_map(|v| {
                if let Value::ObjRef(id) = v {
                    Some(*id)
                } else {
                    None
                }
            })
            .collect();
        let global_refs: Vec<u32> = self
            .globals
            .values()
            .filter_map(|v| {
                if let Value::ObjRef(id) = v {
                    Some(*id)
                } else {
                    None
                }
            })
            .collect();

        for id in stack_refs {
            self.heap.mark(id);
        }
        for id in global_refs {
            self.heap.mark(id);
        }
        if let Some(ui) = self.ui_root {
            self.heap.mark(ui);
        }

        self.heap.sweep();
    }

    /// Fire an event handler on a UI node by name.
    /// Returns Ok if handler found and executed, RuntimeError otherwise.
    pub fn fire_event(&mut self, node_id: u32, event_name: &str) -> VmResult {
        self.fire_event_with_args(node_id, event_name, &[])
    }

    /// Fire an event handler with payload arguments on a UI node by name.
    pub fn fire_event_with_args(
        &mut self,
        node_id: u32,
        event_name: &str,
        args: &[Value],
    ) -> VmResult {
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
                for arg in args {
                    self.stack.push(arg.clone());
                }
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
                    Some(HeapObject::Closure {
                        func_id, upvalues, ..
                    }) => Some((*func_id, upvalues.clone())),
                    _ => None,
                };
                if let Some((fi, upvalues)) = closure_info {
                    let base = self.stack.len();
                    // Push upvalues as locals (captured variables)
                    for uv in &upvalues {
                        self.stack.push(uv.clone());
                    }
                    for arg in args {
                        self.stack.push(arg.clone());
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
            if view_func_idx.is_some() {
                break;
            }
        }

        let func_idx = match view_func_idx {
            Some(fi) => fi,
            None => return VmResult::Ok(Value::Null),
        };

        let base = self.stack.len();
        self.stack.push(Value::Null); // self placeholder
        self.frames.push(CallFrame {
            func_idx,
            ip: 0,
            base,
        });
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
            Some(HeapObject::UiNode {
                component_id,
                props,
                children,
                ..
            }) => {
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

#[cfg(test)]
mod tests {
    use super::*;
    use lumi_bytecode::chunk::{Constant, FuncChunk, Module};

    fn run_script(builder: impl FnOnce(&mut Module, &mut FuncChunk)) -> VmResult {
        let mut module = Module::new();
        let name_idx = module.add_string("<script>");
        let mut func = FuncChunk::new(name_idx, 0);
        builder(&mut module, &mut func);
        let entry = module.add_function(func);
        module.entry = entry;
        let mut vm = Vm::new(module);
        vm.run()
    }

    #[test]
    fn resolves_global_native_function() {
        let result = run_script(|module, func| {
            let to_string = module.add_string("toString");
            let value = module.add_constant(Constant::Int(42));
            func.emit_op_u16(Op::LoadGlobal, to_string);
            func.emit_op_u16(Op::Const, value);
            func.emit_op_u8(Op::Call, 1);
            func.emit_op(Op::Return);
        });

        match result {
            VmResult::Ok(Value::Str(text)) => assert_eq!(&*text, "42"),
            other => panic!("expected string result, got {other:?}"),
        }
    }

    #[test]
    fn calls_bound_string_method() {
        let result = run_script(|module, func| {
            let source = module.add_string("  LumiOS  ");
            let trim = module.add_string("trim");
            func.emit_op_u16(Op::Const, source);
            func.emit_op_u16(Op::GetField, trim);
            func.emit_op_u8(Op::Call, 0);
            func.emit_op(Op::Return);
        });

        match result {
            VmResult::Ok(Value::Str(text)) => assert_eq!(&*text, "LumiOS"),
            other => panic!("expected trimmed string, got {other:?}"),
        }
    }

    #[test]
    fn calls_bound_list_method() {
        let result = run_script(|module, func| {
            let ten = module.add_constant(Constant::Int(10));
            let twenty = module.add_constant(Constant::Int(20));
            let get = module.add_string("get");
            let index = module.add_constant(Constant::Int(1));
            func.emit_op_u16(Op::Const, ten);
            func.emit_op_u16(Op::Const, twenty);
            func.emit_op_u16(Op::NewList, 2);
            func.emit_op_u16(Op::GetField, get);
            func.emit_op_u16(Op::Const, index);
            func.emit_op_u8(Op::Call, 1);
            func.emit_op(Op::Return);
        });

        match result {
            VmResult::Ok(Value::Int(value)) => assert_eq!(value, 20),
            other => panic!("expected list item, got {other:?}"),
        }
    }

    #[test]
    fn resolves_math_namespace_method() {
        let result = run_script(|module, func| {
            let math = module.add_string("Math");
            let sqrt = module.add_string("sqrt");
            let arg = module.add_constant(Constant::Int(9));
            func.emit_op_u16(Op::LoadGlobal, math);
            func.emit_op_u16(Op::GetField, sqrt);
            func.emit_op_u16(Op::Const, arg);
            func.emit_op_u8(Op::Call, 1);
            func.emit_op(Op::Return);
        });

        match result {
            VmResult::Ok(Value::Float(value)) => assert!((value - 3.0).abs() < f64::EPSILON),
            other => panic!("expected sqrt result, got {other:?}"),
        }
    }

    #[test]
    fn resolves_system_namespace_method() {
        let result = run_script(|module, func| {
            let system = module.add_string("System");
            let default_socket_path = module.add_string("defaultSocketPath");
            func.emit_op_u16(Op::LoadGlobal, system);
            func.emit_op_u16(Op::GetField, default_socket_path);
            func.emit_op_u8(Op::Call, 0);
            func.emit_op(Op::Return);
        });

        match result {
            VmResult::Ok(Value::Str(text)) => assert_eq!(&*text, "/run/lumid.sock"),
            other => panic!("expected socket path, got {other:?}"),
        }
    }

    #[test]
    fn splits_string_into_list_items() {
        let result = run_script(|module, func| {
            let source = module.add_string("home/user/docs");
            let split = module.add_string("split");
            let get = module.add_string("get");
            let separator = module.add_string("/");
            let index = module.add_constant(Constant::Int(1));
            func.emit_op_u16(Op::Const, source);
            func.emit_op_u16(Op::GetField, split);
            func.emit_op_u16(Op::Const, separator);
            func.emit_op_u8(Op::Call, 1);
            func.emit_op_u16(Op::GetField, get);
            func.emit_op_u16(Op::Const, index);
            func.emit_op_u8(Op::Call, 1);
            func.emit_op(Op::Return);
        });

        match result {
            VmResult::Ok(Value::Str(text)) => assert_eq!(&*text, "user"),
            other => panic!("expected split result, got {other:?}"),
        }
    }

    #[test]
    fn concatenates_lists_via_add() {
        let result = run_script(|module, func| {
            let one = module.add_constant(Constant::Int(1));
            let two = module.add_constant(Constant::Int(2));
            let three = module.add_constant(Constant::Int(3));
            let length = module.add_string("length");
            func.emit_op_u16(Op::Const, one);
            func.emit_op_u16(Op::Const, two);
            func.emit_op_u16(Op::NewList, 2);
            func.emit_op_u16(Op::Const, three);
            func.emit_op_u16(Op::NewList, 1);
            func.emit_op(Op::Add);
            func.emit_op_u16(Op::GetField, length);
            func.emit_op_u8(Op::Call, 0);
            func.emit_op(Op::Return);
        });

        match result {
            VmResult::Ok(Value::Int(value)) => assert_eq!(value, 3),
            other => panic!("expected concatenated list length, got {other:?}"),
        }
    }

    #[test]
    fn drops_tail_and_joins_list() {
        let result = run_script(|module, func| {
            let home = module.add_string("home");
            let user = module.add_string("user");
            let docs = module.add_string("docs");
            let drop_last = module.add_string("dropLast");
            let join = module.add_string("join");
            let slash = module.add_string("/");
            let count = module.add_constant(Constant::Int(1));
            func.emit_op_u16(Op::Const, home);
            func.emit_op_u16(Op::Const, user);
            func.emit_op_u16(Op::Const, docs);
            func.emit_op_u16(Op::NewList, 3);
            func.emit_op_u16(Op::GetField, drop_last);
            func.emit_op_u16(Op::Const, count);
            func.emit_op_u8(Op::Call, 1);
            func.emit_op_u16(Op::GetField, join);
            func.emit_op_u16(Op::Const, slash);
            func.emit_op_u8(Op::Call, 1);
            func.emit_op(Op::Return);
        });

        match result {
            VmResult::Ok(Value::Str(text)) => assert_eq!(&*text, "home/user"),
            other => panic!("expected joined path, got {other:?}"),
        }
    }

    #[test]
    fn closure_call_preserves_upvalues_and_args() {
        let mut module = Module::new();

        let lambda_name = module.add_string("<lambda>");
        let prefix = module.add_string("Lumi:");
        let suffix = module.add_string("Browser");
        let mut lambda = FuncChunk::new(lambda_name, 1);
        lambda.emit_op_u16(Op::LoadLocal, 0);
        lambda.emit_op_u16(Op::LoadLocal, 1);
        lambda.emit_op(Op::Add);
        lambda.emit_op(Op::Return);
        let lambda_idx = module.add_function(lambda);

        let script_name = module.add_string("<script>");
        let mut script = FuncChunk::new(script_name, 0);
        script.emit_op_u16(Op::Const, prefix);
        script.emit_op_u16(Op::Closure, lambda_idx);
        script.emit(1);
        script.emit_op_u16(Op::Const, suffix);
        script.emit_op_u8(Op::Call, 1);
        script.emit_op(Op::Return);
        let entry = module.add_function(script);
        module.entry = entry;

        let mut vm = Vm::new(module);
        match vm.run() {
            VmResult::Ok(Value::Str(text)) => assert_eq!(&*text, "Lumi:Browser"),
            other => panic!("expected closure result, got {other:?}"),
        }
    }

    #[test]
    fn fire_event_with_args_passes_payload_to_handler() {
        let mut module = Module::new();

        let script_name = module.add_string("<script>");
        let script = FuncChunk::new(script_name, 0);
        let entry = module.add_function(script);
        module.entry = entry;

        let lambda_name = module.add_string("<lambda>");
        let mut handler = FuncChunk::new(lambda_name, 1);
        handler.emit_op_u16(Op::LoadLocal, 0);
        handler.emit_op(Op::Return);
        let handler_idx = module.add_function(handler);

        let mut vm = Vm::new(module);
        let closure_id = vm.heap.alloc(HeapObject::Closure {
            func_id: handler_idx,
            upvalues: Vec::new(),
        });
        let node_id = vm.heap.alloc(HeapObject::UiNode {
            component_id: script_name,
            props: HashMap::new(),
            children: Vec::new(),
            event_handlers: HashMap::from([("onChanged".into(), Value::ObjRef(closure_id))]),
        });

        match vm.fire_event_with_args(node_id, "onChanged", &[Value::Str("search".into())]) {
            VmResult::Ok(Value::Str(text)) => assert_eq!(&*text, "search"),
            other => panic!("expected event payload, got {other:?}"),
        }
    }
}
