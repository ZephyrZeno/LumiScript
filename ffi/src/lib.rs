//! C FFI bridge for the LumiScript VM
//!
//! Exposes the VM to C programs (lumi-shell) via extern "C" functions.
//! The shell loads .lmpk packages, extracts bytecode, and uses this FFI
//! to execute LumiScript apps and render their UI trees.

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_double, c_int};
use std::ptr;
use std::slice;

use lumi_bytecode::chunk::Module;
use lumi_bytecode::value::{HeapObject, Value};
use lumi_vm::vm::{Vm, VmResult};

/// Opaque handle to a VM instance
pub struct LumiVmHandle {
    vm: Vm,
}

// ── Lifecycle ──

/// Create a new VM from LSBC bytecode data.
/// Returns null on failure.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_new(data: *const u8, len: usize) -> *mut LumiVmHandle {
    if data.is_null() || len == 0 {
        return ptr::null_mut();
    }
    let bytes = slice::from_raw_parts(data, len);
    match Module::deserialize(bytes) {
        Ok(module) => {
            let vm = Vm::new(module);
            let handle = Box::new(LumiVmHandle { vm });
            Box::into_raw(handle)
        }
        Err(e) => {
            eprintln!("[lumi-vm-ffi] deserialize error: {}", e);
            ptr::null_mut()
        }
    }
}

/// Free a VM instance.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_free(handle: *mut LumiVmHandle) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

// ── Execution ──

/// Run the VM's entry function. Returns 0 on success, -1 on error.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_run(handle: *mut LumiVmHandle) -> c_int {
    if handle.is_null() {
        return -1;
    }
    let h = &mut *handle;
    match h.vm.run() {
        VmResult::Ok(_) | VmResult::Halt => 0,
        VmResult::RuntimeError(e) => {
            eprintln!("[lumi-vm-ffi] runtime error: {}", e);
            -1
        }
    }
}

/// Run as a LumiOS app: execute entry, instantiate @App class, call view().
/// Returns 0 on success, -1 on error.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_run_app(handle: *mut LumiVmHandle) -> c_int {
    if handle.is_null() {
        return -1;
    }
    let h = &mut *handle;
    match h.vm.run_app() {
        VmResult::Ok(_) | VmResult::Halt => 0,
        VmResult::RuntimeError(e) => {
            eprintln!("[lumi-vm-ffi] run_app error: {}", e);
            -1
        }
    }
}

/// Call a named function in the VM. Returns 0 on success, -1 on error.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_call(
    handle: *mut LumiVmHandle,
    func_name: *const c_char,
) -> c_int {
    if handle.is_null() || func_name.is_null() {
        return -1;
    }
    let h = &mut *handle;
    let name = match CStr::from_ptr(func_name).to_str() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    match h.vm.call_function(name, &[]) {
        VmResult::Ok(_) | VmResult::Halt => 0,
        VmResult::RuntimeError(e) => {
            eprintln!("[lumi-vm-ffi] call '{}' error: {}", name, e);
            -1
        }
    }
}

/// Call a named function with a single string argument.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_call_str(
    handle: *mut LumiVmHandle,
    func_name: *const c_char,
    arg: *const c_char,
) -> c_int {
    if handle.is_null() || func_name.is_null() {
        return -1;
    }
    let h = &mut *handle;
    let name = match CStr::from_ptr(func_name).to_str() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    let arg_val = if arg.is_null() {
        Value::Null
    } else {
        match CStr::from_ptr(arg).to_str() {
            Ok(s) => Value::Str(s.into()),
            Err(_) => Value::Null,
        }
    };
    match h.vm.call_function(name, &[arg_val]) {
        VmResult::Ok(_) | VmResult::Halt => 0,
        VmResult::RuntimeError(e) => {
            eprintln!("[lumi-vm-ffi] call '{}' error: {}", name, e);
            -1
        }
    }
}

/// Call a named function with two double arguments (for click events: x, y).
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_call_xy(
    handle: *mut LumiVmHandle,
    func_name: *const c_char,
    x: c_double,
    y: c_double,
) -> c_int {
    if handle.is_null() || func_name.is_null() {
        return -1;
    }
    let h = &mut *handle;
    let name = match CStr::from_ptr(func_name).to_str() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    match h
        .vm
        .call_function(name, &[Value::Float(x), Value::Float(y)])
    {
        VmResult::Ok(_) | VmResult::Halt => 0,
        VmResult::RuntimeError(e) => {
            eprintln!("[lumi-vm-ffi] call '{}' error: {}", name, e);
            -1
        }
    }
}

// ── UI Tree Access ──

/// Check if the VM has a UI tree root. Returns 1 if yes, 0 if no.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_has_ui(handle: *mut LumiVmHandle) -> c_int {
    if handle.is_null() {
        return 0;
    }
    let h = &*handle;
    if h.vm.ui_root.is_some() {
        1
    } else {
        0
    }
}

/// Get the UI tree root node ID. Returns -1 if no UI tree.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_ui_root(handle: *mut LumiVmHandle) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let h = &*handle;
    match h.vm.ui_root {
        Some(id) => id as i32,
        None => -1,
    }
}

/// Get the component type name of a UI node. Caller must free with lumi_str_free.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_ui_node_type(
    handle: *mut LumiVmHandle,
    node_id: u32,
) -> *mut c_char {
    if handle.is_null() {
        return ptr::null_mut();
    }
    let h = &*handle;
    match h.vm.heap.get(node_id) {
        Some(HeapObject::UiNode { component_id, .. }) => {
            let name = match h.vm.module.constants.get(*component_id as usize) {
                Some(lumi_bytecode::chunk::Constant::Str(s)) => s.to_string(),
                _ => format!("component#{}", component_id),
            };
            CString::new(name)
                .ok()
                .map(|c| c.into_raw())
                .unwrap_or(ptr::null_mut())
        }
        _ => ptr::null_mut(),
    }
}

/// UI node info returned to C
#[repr(C)]
pub struct LumiUiNodeInfo {
    /// Component name (owned, caller must free with lumi_str_free)
    pub component: *mut c_char,
    /// Number of children
    pub child_count: c_int,
    /// Number of properties
    pub prop_count: c_int,
}

/// Get info about a UI node. Returns zeroed struct on failure.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_ui_node_info(
    handle: *mut LumiVmHandle,
    node_id: u32,
) -> LumiUiNodeInfo {
    let empty = LumiUiNodeInfo {
        component: ptr::null_mut(),
        child_count: 0,
        prop_count: 0,
    };
    if handle.is_null() {
        return empty;
    }
    let h = &*handle;
    match h.vm.heap.get(node_id) {
        Some(HeapObject::UiNode {
            component_id,
            children,
            props,
            ..
        }) => {
            let comp_name = match h.vm.module.constants.get(*component_id as usize) {
                Some(lumi_bytecode::chunk::Constant::Str(s)) => s.to_string(),
                _ => format!("component#{}", component_id),
            };
            let c_str = CString::new(comp_name).unwrap_or_default();
            LumiUiNodeInfo {
                component: c_str.into_raw(),
                child_count: children.len() as c_int,
                prop_count: props.len() as c_int,
            }
        }
        _ => empty,
    }
}

/// Get the nth child node ID. Returns -1 if out of bounds.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_ui_child(
    handle: *mut LumiVmHandle,
    node_id: u32,
    index: c_int,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let h = &*handle;
    match h.vm.heap.get(node_id) {
        Some(HeapObject::UiNode { children, .. }) => children
            .get(index as usize)
            .map(|&c| c as i32)
            .unwrap_or(-1),
        _ => -1,
    }
}

/// Get a string property value from a UI node.
/// Returns null if not found or not a string. Caller must free with lumi_str_free.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_ui_prop_str(
    handle: *mut LumiVmHandle,
    node_id: u32,
    prop_name: *const c_char,
) -> *mut c_char {
    if handle.is_null() || prop_name.is_null() {
        return ptr::null_mut();
    }
    let h = &*handle;
    let name = match CStr::from_ptr(prop_name).to_str() {
        Ok(s) => s,
        Err(_) => return ptr::null_mut(),
    };
    match h.vm.heap.get(node_id) {
        Some(HeapObject::UiNode { props, .. }) => match props.get(name) {
            Some(Value::Str(s)) => CString::new(s.to_string())
                .ok()
                .map(|c| c.into_raw())
                .unwrap_or(ptr::null_mut()),
            Some(Value::Int(n)) => CString::new(n.to_string())
                .ok()
                .map(|c| c.into_raw())
                .unwrap_or(ptr::null_mut()),
            Some(Value::Float(f)) => CString::new(f.to_string())
                .ok()
                .map(|c| c.into_raw())
                .unwrap_or(ptr::null_mut()),
            Some(Value::Bool(b)) => CString::new(b.to_string())
                .ok()
                .map(|c| c.into_raw())
                .unwrap_or(ptr::null_mut()),
            _ => ptr::null_mut(),
        },
        _ => ptr::null_mut(),
    }
}

/// Get a numeric property value from a UI node.
/// Returns the default_val if not found.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_ui_prop_num(
    handle: *mut LumiVmHandle,
    node_id: u32,
    prop_name: *const c_char,
    default_val: c_double,
) -> c_double {
    if handle.is_null() || prop_name.is_null() {
        return default_val;
    }
    let h = &*handle;
    let name = match CStr::from_ptr(prop_name).to_str() {
        Ok(s) => s,
        Err(_) => return default_val,
    };
    match h.vm.heap.get(node_id) {
        Some(HeapObject::UiNode { props, .. }) => match props.get(name) {
            Some(Value::Int(n)) => *n as c_double,
            Some(Value::Float(f)) => *f,
            _ => default_val,
        },
        _ => default_val,
    }
}

/// Get a boolean property value from a UI node.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_ui_prop_bool(
    handle: *mut LumiVmHandle,
    node_id: u32,
    prop_name: *const c_char,
    default_val: c_int,
) -> c_int {
    if handle.is_null() || prop_name.is_null() {
        return default_val;
    }
    let h = &*handle;
    let name = match CStr::from_ptr(prop_name).to_str() {
        Ok(s) => s,
        Err(_) => return default_val,
    };
    match h.vm.heap.get(node_id) {
        Some(HeapObject::UiNode { props, .. }) => match props.get(name) {
            Some(Value::Bool(b)) => {
                if *b {
                    1
                } else {
                    0
                }
            }
            Some(Value::Int(n)) => {
                if *n != 0 {
                    1
                } else {
                    0
                }
            }
            _ => default_val,
        },
        _ => default_val,
    }
}

/// Get all property names from a UI node as a newline-separated string.
/// Caller must free with lumi_str_free.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_ui_prop_names(
    handle: *mut LumiVmHandle,
    node_id: u32,
) -> *mut c_char {
    if handle.is_null() {
        return ptr::null_mut();
    }
    let h = &*handle;
    match h.vm.heap.get(node_id) {
        Some(HeapObject::UiNode { props, .. }) => {
            let names: Vec<&str> = props.keys().map(|k| k.as_ref()).collect();
            let joined = names.join("\n");
            CString::new(joined)
                .ok()
                .map(|c| c.into_raw())
                .unwrap_or(ptr::null_mut())
        }
        _ => ptr::null_mut(),
    }
}

// ── Event Handling ──

/// Fire an event handler on a specific UI node.
/// event_name examples: "onTap", "onChanged", "onBack"
/// Returns 0 on success (or no handler), -1 on error.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_ui_fire_event(
    handle: *mut LumiVmHandle,
    node_id: u32,
    event_name: *const c_char,
) -> c_int {
    if handle.is_null() || event_name.is_null() {
        return -1;
    }
    let h = &mut *handle;
    let name = match CStr::from_ptr(event_name).to_str() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    match h.vm.fire_event(node_id, name) {
        VmResult::Ok(_) | VmResult::Halt => 0,
        VmResult::RuntimeError(e) => {
            eprintln!(
                "[lumi-vm-ffi] fire_event '{}' on node {}: {}",
                name, node_id, e
            );
            -1
        }
    }
}

/// Check if a UI node has a specific event handler.
/// Returns 1 if yes, 0 if no.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_ui_has_handler(
    handle: *mut LumiVmHandle,
    node_id: u32,
    event_name: *const c_char,
) -> c_int {
    if handle.is_null() || event_name.is_null() {
        return 0;
    }
    let h = &*handle;
    let name = match CStr::from_ptr(event_name).to_str() {
        Ok(s) => s,
        Err(_) => return 0,
    };
    if h.vm.has_event_handler(node_id, name) {
        1
    } else {
        0
    }
}

/// Rebuild the UI tree after state changes (re-runs view() method).
/// Returns 0 on success, -1 on error.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_rebuild_ui(handle: *mut LumiVmHandle) -> c_int {
    if handle.is_null() {
        return -1;
    }
    let h = &mut *handle;
    match h.vm.rebuild_ui() {
        VmResult::Ok(_) | VmResult::Halt => 0,
        VmResult::RuntimeError(e) => {
            eprintln!("[lumi-vm-ffi] rebuild_ui error: {}", e);
            -1
        }
    }
}

// ── Debug ──

/// Get a debug dump of the UI tree. Caller must free with lumi_str_free.
#[no_mangle]
pub unsafe extern "C" fn lumi_vm_dump_ui(handle: *mut LumiVmHandle) -> *mut c_char {
    if handle.is_null() {
        return ptr::null_mut();
    }
    let h = &*handle;
    let dump = h.vm.dump_ui_tree();
    CString::new(dump)
        .ok()
        .map(|c| c.into_raw())
        .unwrap_or(ptr::null_mut())
}

/// Get GC stats: (alive_objects, free_slots, bytes_allocated)
#[repr(C)]
pub struct LumiGcStats {
    pub alive: c_int,
    pub free_slots: c_int,
    pub bytes: c_int,
}

#[no_mangle]
pub unsafe extern "C" fn lumi_vm_gc_stats(handle: *mut LumiVmHandle) -> LumiGcStats {
    if handle.is_null() {
        return LumiGcStats {
            alive: 0,
            free_slots: 0,
            bytes: 0,
        };
    }
    let h = &*handle;
    let (a, f, b) = h.vm.heap.stats();
    LumiGcStats {
        alive: a as c_int,
        free_slots: f as c_int,
        bytes: b as c_int,
    }
}

// ── Utility ──

/// Free a string returned by lumi_vm_* functions.
#[no_mangle]
pub unsafe extern "C" fn lumi_str_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

/// Get the version string. Do NOT free the returned pointer.
#[no_mangle]
pub extern "C" fn lumi_vm_version() -> *const c_char {
    static VERSION: &[u8] = b"0.1.0\0";
    VERSION.as_ptr() as *const c_char
}
