//! LumiScript Virtual Machine
//!
//! Stack-based bytecode interpreter with:
//! - Mark-sweep garbage collector
//! - Native FFI bridge for performance-critical operations
//! - UI tree management for LumiOS rendering

pub mod vm;
pub mod gc;
pub mod native;
