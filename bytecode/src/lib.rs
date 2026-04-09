//! LumiScript Bytecode Format
//!
//! Shared between compiler (lsc) and runtime (lumi-vm).
//! Defines opcodes, chunk format, and serialization.

pub mod chunk;
pub mod op;
pub mod value;
