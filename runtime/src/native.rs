//! Native FFI Bridge
//!
//! Allows the VM to call into Rust/C functions for performance-critical operations.
//! Native modules register functions here; the VM invokes them via CallNative opcode.

use lumi_bytecode::value::Value;

/// Signature for a native function callable from LumiScript
pub type NativeFn = fn(args: &[Value]) -> Result<Value, String>;

/// A registered native function
#[derive(Clone)]
pub struct NativeFunc {
    /// Module path (e.g. "lumi.ui")
    pub module: &'static str,
    /// Function name
    pub name: &'static str,
    /// Expected argument count (255 = variadic)
    pub arity: u8,
    /// The native implementation
    pub func: NativeFn,
}

/// Registry of all native functions
pub struct NativeRegistry {
    functions: Vec<NativeFunc>,
}

impl NativeRegistry {
    pub fn new() -> Self {
        let mut reg = Self { functions: Vec::new() };
        reg.register_builtins();
        reg
    }

    /// Register a native function, return its index
    pub fn register(&mut self, module: &'static str, name: &'static str, arity: u8, func: NativeFn) -> u16 {
        let idx = self.functions.len() as u16;
        self.functions.push(NativeFunc { module, name, arity, func });
        idx
    }

    /// Look up by index
    pub fn get(&self, idx: u16) -> Option<&NativeFunc> {
        self.functions.get(idx as usize)
    }

    /// Look up by module + name
    pub fn find(&self, module: &str, name: &str) -> Option<u16> {
        self.functions.iter().position(|f| f.module == module && f.name == name).map(|i| i as u16)
    }

    /// List all registered functions
    pub fn list(&self) -> &[NativeFunc] {
        &self.functions
    }

    /// Register built-in native functions
    fn register_builtins(&mut self) {
        // ── Core ──
        self.register("core", "print", 255, native_print);
        self.register("core", "println", 255, native_println);
        self.register("core", "toString", 1, native_to_string);
        self.register("core", "typeOf", 1, native_type_of);

        // ── Math ──
        self.register("math", "abs", 1, native_abs);
        self.register("math", "min", 2, native_min);
        self.register("math", "max", 2, native_max);
        self.register("math", "floor", 1, native_floor);
        self.register("math", "ceil", 1, native_ceil);
        self.register("math", "sqrt", 1, native_sqrt);

        // ── String ──
        self.register("string", "length", 1, native_str_len);
        self.register("string", "contains", 2, native_str_contains);
        self.register("string", "trim", 1, native_str_trim);
        self.register("string", "toUpperCase", 1, native_str_upper);
        self.register("string", "toLowerCase", 1, native_str_lower);
        self.register("string", "split", 2, native_str_split);
    }
}

// ── Built-in native implementations ──

fn native_print(args: &[Value]) -> Result<Value, String> {
    let s: Vec<String> = args.iter().map(|v| format!("{v}")).collect();
    print!("{}", s.join(" "));
    Ok(Value::Null)
}

fn native_println(args: &[Value]) -> Result<Value, String> {
    let s: Vec<String> = args.iter().map(|v| format!("{v}")).collect();
    println!("{}", s.join(" "));
    Ok(Value::Null)
}

fn native_to_string(args: &[Value]) -> Result<Value, String> {
    let s = format!("{}", args.get(0).unwrap_or(&Value::Null));
    Ok(Value::Str(s.into()))
}

fn native_type_of(args: &[Value]) -> Result<Value, String> {
    let t = args.get(0).unwrap_or(&Value::Null).type_name();
    Ok(Value::Str(t.into()))
}

fn native_abs(args: &[Value]) -> Result<Value, String> {
    match args.get(0) {
        Some(Value::Int(n)) => Ok(Value::Int(n.abs())),
        Some(Value::Float(n)) => Ok(Value::Float(n.abs())),
        _ => Err("abs: expected number".into()),
    }
}

fn native_min(args: &[Value]) -> Result<Value, String> {
    match (args.get(0), args.get(1)) {
        (Some(Value::Int(a)), Some(Value::Int(b))) => Ok(Value::Int(*a.min(b))),
        (Some(Value::Float(a)), Some(Value::Float(b))) => Ok(Value::Float(a.min(*b))),
        _ => Err("min: expected two numbers".into()),
    }
}

fn native_max(args: &[Value]) -> Result<Value, String> {
    match (args.get(0), args.get(1)) {
        (Some(Value::Int(a)), Some(Value::Int(b))) => Ok(Value::Int(*a.max(b))),
        (Some(Value::Float(a)), Some(Value::Float(b))) => Ok(Value::Float(a.max(*b))),
        _ => Err("max: expected two numbers".into()),
    }
}

fn native_floor(args: &[Value]) -> Result<Value, String> {
    match args.get(0) {
        Some(Value::Float(n)) => Ok(Value::Int(n.floor() as i64)),
        Some(Value::Int(n)) => Ok(Value::Int(*n)),
        _ => Err("floor: expected number".into()),
    }
}

fn native_ceil(args: &[Value]) -> Result<Value, String> {
    match args.get(0) {
        Some(Value::Float(n)) => Ok(Value::Int(n.ceil() as i64)),
        Some(Value::Int(n)) => Ok(Value::Int(*n)),
        _ => Err("ceil: expected number".into()),
    }
}

fn native_sqrt(args: &[Value]) -> Result<Value, String> {
    match args.get(0) {
        Some(Value::Float(n)) => Ok(Value::Float(n.sqrt())),
        Some(Value::Int(n)) => Ok(Value::Float((*n as f64).sqrt())),
        _ => Err("sqrt: expected number".into()),
    }
}

fn native_str_len(args: &[Value]) -> Result<Value, String> {
    match args.get(0) {
        Some(Value::Str(s)) => Ok(Value::Int(s.chars().count() as i64)),
        _ => Err("length: expected string".into()),
    }
}

fn native_str_contains(args: &[Value]) -> Result<Value, String> {
    match (args.get(0), args.get(1)) {
        (Some(Value::Str(s)), Some(Value::Str(p))) => Ok(Value::Bool(s.contains(&**p))),
        _ => Err("contains: expected two strings".into()),
    }
}

fn native_str_trim(args: &[Value]) -> Result<Value, String> {
    match args.get(0) {
        Some(Value::Str(s)) => Ok(Value::Str(s.trim().into())),
        _ => Err("trim: expected string".into()),
    }
}

fn native_str_upper(args: &[Value]) -> Result<Value, String> {
    match args.get(0) {
        Some(Value::Str(s)) => Ok(Value::Str(s.to_uppercase().into())),
        _ => Err("toUpperCase: expected string".into()),
    }
}

fn native_str_lower(args: &[Value]) -> Result<Value, String> {
    match args.get(0) {
        Some(Value::Str(s)) => Ok(Value::Str(s.to_lowercase().into())),
        _ => Err("toLowerCase: expected string".into()),
    }
}

fn native_str_split(args: &[Value]) -> Result<Value, String> {
    match (args.get(0), args.get(1)) {
        (Some(Value::Str(_s)), Some(Value::Str(_sep))) => {
            // Returns an ObjRef to a List — need heap access, handled by VM
            // For now return null; actual split creates list on heap via VM
            Ok(Value::Null)
        }
        _ => Err("split: expected two strings".into()),
    }
}
