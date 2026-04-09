# LumiScript

**A modern programming language for LumiOS — concise syntax + declarative UI + bytecode compilation**

[中文](README.md) | English

LumiScript is a statically-typed language designed for building LumiOS native applications. It compiles to LSBC bytecode executed by a stack-based VM with Mark-Sweep GC, featuring declarative UI with Builder pattern, event-driven trailing lambda syntax, and closure variable capture.

## Features

- **Declarative UI** — Builder pattern + modifier chains, UI and logic unified
- **Event-driven** — `.onTap { }` trailing lambda syntax with automatic closure capture
- **Null safety** — Nullable types (`T?`) with compile-time checks
- **Bytecode VM** — Compiles to LSBC bytecode, stack-based VM, Mark-Sweep GC
- **C FFI** — lumi-vm-ffi shared library, seamless LumiShell integration

## Architecture

```
┌─────────────────────────────────────────────────────┐
│  .ls source → Lexer → Parser → TypeChecker → LSBC   │
│                                                      │
│  LSC Compiler (Rust)                                 │
│  Output: .lmpk package (containing code.lsbc)        │
├─────────────────────────────────────────────────────┤
│  lumi-vm Runtime (Rust)                              │
│  Stack VM │ 60+ opcodes │ Mark-Sweep GC │ UI tree    │
├─────────────────────────────────────────────────────┤
│  lumi-vm-ffi (C FFI shared library)                  │
│  LumiShell loads VM via FFI for UI rendering & events│
└─────────────────────────────────────────────────────┘
```

## Project Structure

```
LumiScript/
├── Cargo.toml             Rust workspace root
├── compiler/              LSC compiler
│   ├── src/
│   │   ├── main.rs        CLI entry (build/run/check)
│   │   ├── lexer/         Tokenizer
│   │   ├── parser/        AST parser (Builder pattern support)
│   │   ├── typechecker/   Type system + null safety
│   │   ├── ir/            Intermediate representation
│   │   └── bytecode/      Bytecode compiler (TypedAST → LSBC)
│   └── Cargo.toml
├── bytecode/              lumi-bytecode shared crate
│   └── src/               60+ opcodes, LSBC serialization, disassembler
├── runtime/               lumi-vm runtime
│   └── src/               Stack VM, GC, UI tree, closures, events
├── ffi/                   lumi-vm-ffi (C FFI interface)
│   └── src/               VM create/exec/UI/event FFI exports
├── stdlib/                Standard library (planned)
├── docs/
│   └── spec.md            Language specification
└── examples/              Sample apps
```

## Requirements

| Dependency | Min Version | Notes |
|-----------|-------------|-------|
| Rust | 1.75+ | Compiler toolchain |
| Cargo | — | Build system (bundled with Rust) |

## Setup

### Windows

```powershell
# Install Rust via https://rustup.rs
rustup default stable-x86_64-pc-windows-msvc
```

### Ubuntu / Debian

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

## Build

```bash
# Build the entire workspace (compiler + VM + FFI)
cargo build --release

# Build only the compiler
cargo build -p lsc --release
```

## Usage

```bash
# Compile a LumiScript app → .lsbc bytecode
cd MyApp/
lsc build

# Package the app → .lmpk package
lsc build --pack

# Development preview
lsc run

# Type check only
lsc check
```

## Modules

`lsc` now supports static module linking for project-local imports.

```lumiscript
import helpers
import lumi.app
import lumi.ui
```

- `import helpers` resolves to `src/helpers.ls` or `src/helpers/mod.ls`
- linked modules are compiled into the final bytecode together with `src/main.ls`
- circular local imports fail at compile time with an explicit cycle error
- runtime SDK namespaces such as `lumi.system` and `lumi.log` remain external bridges

## Quick Example

```lumiscript
var count: Int = 0

enum Page { Main, Detail }

fun greet(name: String): String {
    return "Hello, ${name}!"
}

fun view() {
    Column(spacing: 16) {
        Text("Count: ${count}")
            .fontSize(24)
            .color(Color(0x333333))

        Row(spacing: 12) {
            Button("−").onTap { count -= 1 }
            Button("+").onTap { count += 1 }
        }
    }
}
```

## Built-in Apps (LumiApps)

All 7 system apps rewritten from C to LumiScript and compiled successfully:

| App | .ls Lines | Functions | Bytecode | .lmpk |
|-----|----------|-----------|----------|-------|
| Settings | 188 | 13 | 1918B | 2253B |
| Terminal | 105 | 5 | 878B | 1219B |
| Files | 104 | 6 | 673B | 993B |
| Camera | 132 | 5 | 548B | 883B |
| Browser | 126 | 9 | 938B | 1269B |
| Phone | 162 | 6 | 439B | 773B |
| Messages | 132 | 6 | 346B | 683B |

## Related Projects

| Project | Description |
|---------|------------|
| [LumiOS](https://github.com/ZephyrZeno/LumiOS) | Operating system core |
| [LumiSDK](https://github.com/ZephyrZeno/LumiSDK) | Application SDK (liblumiapp) |
| [LumiPkg](https://github.com/ZephyrZeno/LumiPkg) | Package manager |

## License

Apache 2.0
