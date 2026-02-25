//! Code Generator / 代码生成器
//!
//! Translates LumiIR into native machine code via Cranelift.

use crate::ir::*;
use std::path::Path;

pub fn emit_binary(module: &IrModule, output: &Path, opt_level: u8) -> Result<(), String> {
    // TODO: Full Cranelift integration
    // Current: emit a stub ELF that prints function signatures
    eprintln!("[codegen] target: {} (opt=O{})", std::env::consts::ARCH, opt_level);
    eprintln!("[codegen] functions: {}", module.functions.len());

    for func in &module.functions {
        eprintln!("[codegen]   fn {} ({} blocks, {} params)",
            func.name, func.blocks.len(), func.params.len());
    }

    // Write stub output
    let stub = format!(
        "#!/bin/sh\necho 'LumiScript compiled binary (stub)'\necho 'Functions: {}'\n",
        module.functions.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", ")
    );

    std::fs::write(output, stub)
        .map_err(|e| format!("failed to write output: {e}"))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(output, std::fs::Permissions::from_mode(0o755));
    }

    Ok(())
}
