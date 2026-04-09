# LumiScript

**LumiOS 原生编程语言 — 简洁语法 + 声明式 UI + 字节码编译**

[English](README_EN.md) | 中文

## 设计理念

| 特性 | 说明 |
|------|------|
| **简洁高效** | data class、类型推断、自动属性，减少样板代码 |
| **空安全** | 可选类型 `T?`，编译期空安全检查 |
| **声明式 UI** | Builder 模式 + 修饰符链，UI 与逻辑一体化 |
| **事件驱动** | `.onTap { }` trailing lambda 语法，闭包自动捕获变量 |
| **字节码 VM** | 编译为 LSBC 字节码，栈式 VM 执行，Mark-Sweep GC |
| **零成本互操作** | C FFI (lumi-vm-ffi)，与 LumiShell 无缝集成 |

## 架构

```
┌─────────────────────────────────────────────────────┐
│  .ls 源码 → Lexer → Parser → TypeChecker → Bytecode │
│                                                      │
│  LSC 编译器 (Rust)                                    │
│  输出: .lmpk 包 (内含 code.lsbc 字节码)               │
├─────────────────────────────────────────────────────┤
│  lumi-vm 运行时 (Rust)                                │
│  栈式 VM │ 60+ opcodes │ Mark-Sweep GC │ UI 树构建    │
├─────────────────────────────────────────────────────┤
│  lumi-vm-ffi (C FFI 共享库)                           │
│  LumiShell 通过 FFI 加载 VM，驱动 UI 渲染和事件       │
└─────────────────────────────────────────────────────┘
```

## 项目结构

```
LumiScript/
├── Cargo.toml             Rust workspace 根配置
├── compiler/              LSC 编译器
│   ├── src/
│   │   ├── main.rs        CLI 入口 (build/run/check)
│   │   ├── lexer/         词法分析器
│   │   ├── parser/        语法分析器 (AST + Builder 模式)
│   │   ├── typechecker/   类型检查 + 空安全
│   │   ├── ir/            中间表示 (LumiIR)
│   │   └── bytecode/      字节码编译器 (TypedAST → LSBC)
│   └── Cargo.toml
├── bytecode/              lumi-bytecode 共享库
│   └── src/               60+ opcodes, LSBC 序列化, 反汇编器
├── runtime/               lumi-vm 运行时
│   └── src/               栈式 VM, GC, UI 树, 闭包, 事件系统
├── ffi/                   lumi-vm-ffi (C FFI 接口)
│   └── src/               VM 创建/执行/UI/事件 FFI 导出
├── stdlib/                标准库 (持续完善中)
├── docs/
│   └── spec.md            语言规范
└── examples/              示例应用
```

## 快速开始

```bash
# 编译编译器 (Rust workspace)
cargo build --release

# 在应用目录中编译 → 生成 .lsbc 字节码
cd MyApp/
lsc build

# 打包应用 → 生成 .lmpk 包
lsc build --pack

# 开发预览
lsc run

# 仅类型检查
lsc check
```

## 语法速览

```lumiscript
// 全局变量
var count: Int = 0

// 枚举
enum Page { Main, Detail }

// 函数
fun greet(name: String): String {
    return "Hello, ${name}!"
}

// UI 组件 (Builder 模式)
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

## 字节码指令集 (部分)

| 类别 | 指令 |
|------|------|
| 栈操作 | `Const`, `IntLit`, `True`, `False`, `Null`, `Pop`, `Dup` |
| 算术 | `Add`, `Sub`, `Mul`, `Div`, `Mod`, `Neg` |
| 比较 | `Eq`, `NotEq`, `Lt`, `Gt`, `LtEq`, `GtEq` |
| 控制流 | `Jump`, `JumpIfFalse`, `Call`, `Return` |
| 变量 | `LoadLocal`, `StoreLocal`, `LoadGlobal`, `StoreGlobal` |
| 对象 | `GetField`, `SetField`, `Closure` |
| UI | `UiBegin`, `UiEnd`, `UiProp`, `UiEvent` |

## 内置应用 (LumiApps)

全部 7 个系统应用已从 C 重写为 LumiScript 并编译成功：

| 应用 | .ls 行数 | 函数数 | 字节码大小 | .lmpk 大小 |
|------|---------|--------|-----------|-----------|
| Settings | 188 | 13 | 1918B | 2253B |
| Terminal | 105 | 5 | 878B | 1219B |
| Files | 104 | 6 | 673B | 993B |
| Camera | 132 | 5 | 548B | 883B |
| Browser | 126 | 9 | 938B | 1269B |
| Phone | 162 | 6 | 439B | 773B |
| Messages | 132 | 6 | 346B | 683B |

## 开发状态

- [x] 编译器 (Lexer → Parser → TypeChecker → Bytecode)
- [x] 60+ 字节码指令 + LSBC 序列化格式
- [x] 栈式 VM + Mark-Sweep GC
- [x] Builder 模式 UI 声明语法
- [x] UiBegin/UiEnd/UiProp/UiEvent 指令
- [x] Lambda 表达式 + 闭包变量捕获 (Closure opcode)
- [x] 事件处理器 trailing lambda 语法 (`.onTap { }`)
- [x] C FFI 共享库 (lumi-vm-ffi)
- [x] `lsc build --pack` → .lmpk v3 包输出
- [x] 7 个系统应用重写为 LumiScript
- [~] 标准库骨架与部分运行时桥接 (collections / ui / system / log)
- [ ] async/await 异步运行时
- [ ] 模块/包导入系统
- [ ] LSP 语言服务器

## 相关项目

| 项目 | 说明 |
|------|------|
| [LumiOS](https://github.com/ZephyrZeno/LumiOS) | 操作系统核心 |
| [LumiSDK](https://github.com/ZephyrZeno/LumiSDK) | 应用开发 SDK (liblumiapp) |
| [LumiPkg](https://github.com/ZephyrZeno/LumiPkg) | 包管理器 |

## 模块

`lsc` 现在支持项目内本地模块的静态链接。

```lumiscript
import helpers
import lumi.app
import lumi.ui
```

- `import helpers` 会解析到 `src/helpers.ls` 或 `src/helpers/mod.ls`
- 链接模块会和 `src/main.ls` 一起编译进最终字节码
- 本地模块循环依赖会在编译期直接报错
- `lumi.system`、`lumi.log` 这类运行时 SDK 命名空间仍然保持外部桥接

## License

Apache 2.0
