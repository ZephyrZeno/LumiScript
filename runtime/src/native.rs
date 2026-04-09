//! Native FFI Bridge
//!
//! Allows the VM to call into Rust/C functions for performance-critical operations.
//! Native modules register functions here; the VM invokes them via CallNative opcode.

use lumi_bytecode::value::Value;

#[cfg(unix)]
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;

const DEFAULT_LUMID_SOCKET: &str = "/run/lumid.sock";

#[cfg(unix)]
const LUMID_CMD_EVENT_PUBLISH: i32 = 9;
#[cfg(unix)]
const LUMID_MAX_NAME_LEN: usize = 64;
#[cfg(unix)]
const LUMID_MAX_IPC_TYPE_LEN: usize = 64;
#[cfg(unix)]
const LUMID_MAX_IPC_PAYLOAD: usize = 256;
#[cfg(unix)]
const LUMID_MAX_PATH_LEN: usize = 256;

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
        let mut reg = Self {
            functions: Vec::new(),
        };
        reg.register_builtins();
        reg
    }

    /// Register a native function, return its index
    pub fn register(
        &mut self,
        module: &'static str,
        name: &'static str,
        arity: u8,
        func: NativeFn,
    ) -> u16 {
        let idx = self.functions.len() as u16;
        self.functions.push(NativeFunc {
            module,
            name,
            arity,
            func,
        });
        idx
    }

    /// Look up by index
    pub fn get(&self, idx: u16) -> Option<&NativeFunc> {
        self.functions.get(idx as usize)
    }

    /// Look up by module + name
    pub fn find(&self, module: &str, name: &str) -> Option<u16> {
        self.functions
            .iter()
            .position(|f| f.module == module && f.name == name)
            .map(|i| i as u16)
    }

    /// Resolve unqualified builtins such as print, toString, abs.
    pub fn find_global(&self, name: &str) -> Option<u16> {
        for module in ["core", "math"] {
            if let Some(idx) = self.find(module, name) {
                return Some(idx);
            }
        }
        None
    }

    /// List all registered functions
    pub fn list(&self) -> &[NativeFunc] {
        &self.functions
    }

    /// Register built-in native functions
    fn register_builtins(&mut self) {
        self.register("core", "print", 255, native_print);
        self.register("core", "println", 255, native_println);
        self.register("core", "toString", 1, native_to_string);
        self.register("core", "typeOf", 1, native_type_of);

        self.register("math", "abs", 1, native_abs);
        self.register("math", "min", 2, native_min);
        self.register("math", "max", 2, native_max);
        self.register("math", "floor", 1, native_floor);
        self.register("math", "ceil", 1, native_ceil);
        self.register("math", "sqrt", 1, native_sqrt);

        self.register("log", "debug", 1, native_log_debug);
        self.register("log", "info", 1, native_log_info);
        self.register("log", "warn", 1, native_log_warn);
        self.register("log", "error", 1, native_log_error);

        self.register("system", "defaultSocketPath", 0, native_system_default_socket_path);
        self.register("system", "publishEvent", 255, native_system_publish_event);

        self.register("string", "length", 1, native_str_len);
        self.register("string", "contains", 2, native_str_contains);
        self.register("string", "trim", 1, native_str_trim);
        self.register("string", "toUpperCase", 1, native_str_upper);
        self.register("string", "toLowerCase", 1, native_str_lower);
        self.register("string", "split", 2, native_str_split);
    }
}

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
    let s = format!("{}", args.first().unwrap_or(&Value::Null));
    Ok(Value::Str(s.into()))
}

fn native_type_of(args: &[Value]) -> Result<Value, String> {
    let t = args.first().unwrap_or(&Value::Null).type_name();
    Ok(Value::Str(t.into()))
}

fn native_abs(args: &[Value]) -> Result<Value, String> {
    match args.first() {
        Some(Value::Int(n)) => Ok(Value::Int(n.abs())),
        Some(Value::Float(n)) => Ok(Value::Float(n.abs())),
        _ => Err("abs: expected number".into()),
    }
}

fn native_min(args: &[Value]) -> Result<Value, String> {
    match (args.first(), args.get(1)) {
        (Some(Value::Int(a)), Some(Value::Int(b))) => Ok(Value::Int(*a.min(b))),
        (Some(Value::Float(a)), Some(Value::Float(b))) => Ok(Value::Float(a.min(*b))),
        _ => Err("min: expected two numbers".into()),
    }
}

fn native_max(args: &[Value]) -> Result<Value, String> {
    match (args.first(), args.get(1)) {
        (Some(Value::Int(a)), Some(Value::Int(b))) => Ok(Value::Int(*a.max(b))),
        (Some(Value::Float(a)), Some(Value::Float(b))) => Ok(Value::Float(a.max(*b))),
        _ => Err("max: expected two numbers".into()),
    }
}

fn native_floor(args: &[Value]) -> Result<Value, String> {
    match args.first() {
        Some(Value::Float(n)) => Ok(Value::Int(n.floor() as i64)),
        Some(Value::Int(n)) => Ok(Value::Int(*n)),
        _ => Err("floor: expected number".into()),
    }
}

fn native_ceil(args: &[Value]) -> Result<Value, String> {
    match args.first() {
        Some(Value::Float(n)) => Ok(Value::Int(n.ceil() as i64)),
        Some(Value::Int(n)) => Ok(Value::Int(*n)),
        _ => Err("ceil: expected number".into()),
    }
}

fn native_sqrt(args: &[Value]) -> Result<Value, String> {
    match args.first() {
        Some(Value::Float(n)) => Ok(Value::Float(n.sqrt())),
        Some(Value::Int(n)) => Ok(Value::Float((*n as f64).sqrt())),
        _ => Err("sqrt: expected number".into()),
    }
}

fn native_log_debug(args: &[Value]) -> Result<Value, String> {
    native_log("DEBUG", args)
}

fn native_log_info(args: &[Value]) -> Result<Value, String> {
    native_log("INFO", args)
}

fn native_log_warn(args: &[Value]) -> Result<Value, String> {
    native_log("WARN", args)
}

fn native_log_error(args: &[Value]) -> Result<Value, String> {
    native_log("ERROR", args)
}

fn native_log(level: &str, args: &[Value]) -> Result<Value, String> {
    let text = args
        .first()
        .map(|value| format!("{value}"))
        .unwrap_or_default();
    eprintln!("[{level}] {text}");
    Ok(Value::Null)
}

fn native_system_default_socket_path(args: &[Value]) -> Result<Value, String> {
    if !args.is_empty() {
        return Err("defaultSocketPath: expected no arguments".into());
    }
    Ok(Value::Str(DEFAULT_LUMID_SOCKET.into()))
}

fn native_system_publish_event(args: &[Value]) -> Result<Value, String> {
    if args.len() < 4 {
        return Err("publishEvent: expected channel, type, source, payload".into());
    }

    let channel = expect_string(args.first(), "publishEvent channel")?;
    let event_type = expect_string(args.get(1), "publishEvent type")?;
    let source = expect_string(args.get(2), "publishEvent source")?;
    let payload = expect_string(args.get(3), "publishEvent payload")?;
    let socket_path = args
        .get(4)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or_else(|| std::env::var("LUMI_LUMID_SOCKET").ok())
        .unwrap_or_else(|| DEFAULT_LUMID_SOCKET.to_string());

    #[cfg(unix)]
    {
        return Ok(Value::Bool(publish_event(
            &socket_path,
            channel,
            event_type,
            source,
            payload,
        )));
    }

    #[cfg(not(unix))]
    {
        let _ = socket_path;
        let _ = (channel, event_type, source, payload);
        Ok(Value::Bool(false))
    }
}

fn native_str_len(args: &[Value]) -> Result<Value, String> {
    match args.first() {
        Some(Value::Str(s)) => Ok(Value::Int(s.chars().count() as i64)),
        _ => Err("length: expected string".into()),
    }
}

fn native_str_contains(args: &[Value]) -> Result<Value, String> {
    match (args.first(), args.get(1)) {
        (Some(Value::Str(s)), Some(Value::Str(p))) => Ok(Value::Bool(s.contains(&**p))),
        _ => Err("contains: expected two strings".into()),
    }
}

fn native_str_trim(args: &[Value]) -> Result<Value, String> {
    match args.first() {
        Some(Value::Str(s)) => Ok(Value::Str(s.trim().into())),
        _ => Err("trim: expected string".into()),
    }
}

fn native_str_upper(args: &[Value]) -> Result<Value, String> {
    match args.first() {
        Some(Value::Str(s)) => Ok(Value::Str(s.to_uppercase().into())),
        _ => Err("toUpperCase: expected string".into()),
    }
}

fn native_str_lower(args: &[Value]) -> Result<Value, String> {
    match args.first() {
        Some(Value::Str(s)) => Ok(Value::Str(s.to_lowercase().into())),
        _ => Err("toLowerCase: expected string".into()),
    }
}

fn native_str_split(args: &[Value]) -> Result<Value, String> {
    match (args.first(), args.get(1)) {
        (Some(Value::Str(_)), Some(Value::Str(_))) => Ok(Value::Null),
        _ => Err("split: expected two strings".into()),
    }
}

fn expect_string<'a>(value: Option<&'a Value>, label: &str) -> Result<&'a str, String> {
    match value {
        Some(Value::Str(text)) => Ok(text),
        _ => Err(format!("{label}: expected string")),
    }
}

#[cfg(unix)]
#[repr(C)]
#[derive(Clone, Copy)]
struct LumidIpcRequest {
    cmd: i32,
    service_name: [u8; LUMID_MAX_NAME_LEN],
    channel: [u8; LUMID_MAX_NAME_LEN],
    event_type: [u8; LUMID_MAX_IPC_TYPE_LEN],
    source: [u8; LUMID_MAX_NAME_LEN],
    payload: [u8; LUMID_MAX_IPC_PAYLOAD],
    flags: i32,
}

#[cfg(unix)]
#[repr(C)]
#[derive(Clone, Copy)]
struct LumidIpcResponse {
    code: i32,
    message: [u8; LUMID_MAX_PATH_LEN],
    channel: [u8; LUMID_MAX_NAME_LEN],
    event_type: [u8; LUMID_MAX_IPC_TYPE_LEN],
    source: [u8; LUMID_MAX_NAME_LEN],
    payload: [u8; LUMID_MAX_IPC_PAYLOAD],
    state: i32,
    pid: i32,
    exit_code: i32,
    uptime: u64,
    event_id: u64,
}

#[cfg(unix)]
fn publish_event(
    socket_path: &str,
    channel: &str,
    event_type: &str,
    source: &str,
    payload: &str,
) -> bool {
    let mut request = LumidIpcRequest {
        cmd: LUMID_CMD_EVENT_PUBLISH,
        service_name: [0; LUMID_MAX_NAME_LEN],
        channel: [0; LUMID_MAX_NAME_LEN],
        event_type: [0; LUMID_MAX_IPC_TYPE_LEN],
        source: [0; LUMID_MAX_NAME_LEN],
        payload: [0; LUMID_MAX_IPC_PAYLOAD],
        flags: 0,
    };
    let mut response = LumidIpcResponse {
        code: -1,
        message: [0; LUMID_MAX_PATH_LEN],
        channel: [0; LUMID_MAX_NAME_LEN],
        event_type: [0; LUMID_MAX_IPC_TYPE_LEN],
        source: [0; LUMID_MAX_NAME_LEN],
        payload: [0; LUMID_MAX_IPC_PAYLOAD],
        state: 0,
        pid: 0,
        exit_code: 0,
        uptime: 0,
        event_id: 0,
    };

    copy_bytes(&mut request.channel, channel);
    copy_bytes(&mut request.event_type, event_type);
    copy_bytes(&mut request.source, source);
    copy_bytes(&mut request.payload, payload);

    let mut stream = match UnixStream::connect(socket_path) {
        Ok(stream) => stream,
        Err(_) => return false,
    };

    if stream.write_all(as_bytes(&request)).is_err() {
        return false;
    }
    if stream.read_exact(as_bytes_mut(&mut response)).is_err() {
        return false;
    }

    response.code == 0
}

#[cfg(unix)]
fn copy_bytes(dst: &mut [u8], src: &str) {
    if dst.is_empty() {
        return;
    }

    let bytes = src.as_bytes();
    let len = bytes.len().min(dst.len() - 1);
    dst[..len].copy_from_slice(&bytes[..len]);
    dst[len] = 0;
}

#[cfg(unix)]
fn as_bytes<T>(value: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts((value as *const T).cast::<u8>(), std::mem::size_of::<T>()) }
}

#[cfg(unix)]
fn as_bytes_mut<T>(value: &mut T) -> &mut [u8] {
    unsafe {
        std::slice::from_raw_parts_mut((value as *mut T).cast::<u8>(), std::mem::size_of::<T>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_resolves_global_core_builtin() {
        let registry = NativeRegistry::new();
        assert!(registry.find_global("println").is_some());
        assert!(registry.find("system", "publishEvent").is_some());
    }

    #[test]
    fn default_socket_path_is_stable() {
        let value = native_system_default_socket_path(&[]).expect("default socket path");
        match value {
            Value::Str(text) => assert_eq!(&*text, DEFAULT_LUMID_SOCKET),
            other => panic!("expected string, got {other:?}"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn publish_event_talks_to_lumid_socket() {
        use std::fs;
        use std::os::unix::net::UnixListener;
        use std::thread;
        use std::time::{SystemTime, UNIX_EPOCH};

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let socket_path = std::env::temp_dir().join(format!("lumiscript-native-{unique}.sock"));
        let socket_path_string = socket_path.to_string_lossy().to_string();

        let listener = UnixListener::bind(&socket_path).expect("bind fake lumid socket");

        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept client");
            let mut request = LumidIpcRequest {
                cmd: 0,
                service_name: [0; LUMID_MAX_NAME_LEN],
                channel: [0; LUMID_MAX_NAME_LEN],
                event_type: [0; LUMID_MAX_IPC_TYPE_LEN],
                source: [0; LUMID_MAX_NAME_LEN],
                payload: [0; LUMID_MAX_IPC_PAYLOAD],
                flags: 0,
            };
            stream
                .read_exact(as_bytes_mut(&mut request))
                .expect("read request");

            assert_eq!(request.cmd, LUMID_CMD_EVENT_PUBLISH);
            assert_eq!(c_string(&request.channel), "system");
            assert_eq!(c_string(&request.event_type), "system.state.updated");
            assert_eq!(c_string(&request.source), "com.lumios.settings");
            assert_eq!(c_string(&request.payload), "Settings synced");

            let response = LumidIpcResponse {
                code: 0,
                message: [0; LUMID_MAX_PATH_LEN],
                channel: [0; LUMID_MAX_NAME_LEN],
                event_type: [0; LUMID_MAX_IPC_TYPE_LEN],
                source: [0; LUMID_MAX_NAME_LEN],
                payload: [0; LUMID_MAX_IPC_PAYLOAD],
                state: 0,
                pid: 0,
                exit_code: 0,
                uptime: 0,
                event_id: 42,
            };
            stream
                .write_all(as_bytes(&response))
                .expect("write response");
        });

        let result = native_system_publish_event(&[
            Value::Str("system".into()),
            Value::Str("system.state.updated".into()),
            Value::Str("com.lumios.settings".into()),
            Value::Str("Settings synced".into()),
            Value::Str(socket_path_string.into()),
        ])
        .expect("publish event");

        match result {
            Value::Bool(value) => assert!(value),
            other => panic!("expected bool, got {other:?}"),
        }

        handle.join().expect("fake lumid server");
        let _ = fs::remove_file(socket_path);
    }

    #[cfg(unix)]
    fn c_string(bytes: &[u8]) -> String {
        let len = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..len]).into_owned()
    }
}
