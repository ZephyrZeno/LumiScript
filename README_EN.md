# LumiScript

**A modern programming language for LumiOS application development**

[中文](README.md) | English

LumiScript is a statically-typed, compiled language designed for building LumiOS native applications. It features reactive UI declarations, async/await concurrency, null safety, and compiles to native code via LLVM.

## Features

- **Reactive UI** — Declarative component syntax, automatic re-rendering on state change
- **Null safety** — Nullable types (`String?`) with compile-time checks
- **Async/Await** — First-class coroutine support for non-blocking I/O
- **Native compilation** — Compiles to ARM64/x86_64 machine code via LLVM
- **Zero-cost interop** — Direct C FFI, seamless integration with liblumiapp

## Quick Example

```lumiscript
import lumi.app
import lumi.ui

app CounterApp {
    state count: Int = 0

    view {
        Column {
            Text("Count: ${count}")
                .fontSize(24)

            Button("Increment") {
                count += 1
            }
        }
    }
}
```

## Project Structure

```
LumiScript/
├── compiler/               Compiler (LSC)
│   ├── src/
│   │   ├── lexer/          Tokenizer
│   │   ├── parser/         AST parser
│   │   ├── typechecker/    Type system + null safety
│   │   ├── codegen/        LLVM IR generation
│   │   └── main.c          CLI entry
│   └── Makefile
├── stdlib/                 Standard library
├── runtime/                Runtime support
├── tests/                  Test suite
└── docs/                   Language specification
```

## Requirements

| Dependency | Min Version | Notes |
|-----------|-------------|-------|
| GCC / Clang | GCC 11+ / Clang 14+ | C11 compiler (for bootstrapping) |
| LLVM | 15+ | Backend code generation |
| GNU Make | 4.0+ | Build tool |

## Setup

### Windows

1. Download [MinGW-w64 GCC 13.2.0 (WinLibs)](https://github.com/brechtsanders/winlibs_mingw/releases/download/13.2.0posix-18.1.5-11.0.1-ucrt-r5/winlibs-x86_64-posix-seh-gcc-13.2.0-mingw-w64ucrt-11.0.1-r5.7z)
2. Extract to `C:\mingw64`, add `C:\mingw64\bin` to PATH
3. Download [LLVM 17](https://github.com/llvm/llvm-project/releases) and add to PATH

### Ubuntu / Debian

```bash
sudo apt update
sudo apt install -y build-essential llvm-17-dev
```

## Build

```bash
cd compiler
make              # Build the LSC compiler
make test         # Run test suite
make install      # Install to /usr/local/bin
```

## Usage

```bash
# Compile a LumiScript file
lsc hello.ls -o hello

# Compile and run
lsc run hello.ls

# Type check only
lsc check hello.ls
```

## Related Projects

| Project | Description |
|---------|------------|
| [LumiOS](https://github.com/ZephyrZeno/LumiOS) | Operating system core |
| [LumiSDK](https://github.com/ZephyrZeno/LumiSDK) | Application SDK (liblumiapp — LumiScript auto-links) |
| [LumiPkg](https://github.com/ZephyrZeno/LumiPkg) | Package manager |

## License

Apache 2.0
