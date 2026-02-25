# LumiScript

**LumiOS 原生编程语言 — 类 Java 语法 + 响应式 UI + 编译为原生代码**

[English](README_EN.md) | 中文

## 设计理念

| Java 痛点 | LumiScript 方案 |
|-----------|----------------|
| 冗长样板代码 | data class、类型推断、自动属性 |
| 空指针异常 | 可选类型 `T?`，编译期空安全 |
| UI/逻辑分离 | 声明式 UI 内嵌代码 |
| 无响应式状态 | `@State` 自动触发 UI 更新 |
| 复杂异步模型 | `async/await` 一等公民 |
| JVM 重量级运行时 | 编译为原生 ELF，运行时 <3MB |

## 项目结构

```
LumiScript/
├── compiler/              LSC 编译器 (Rust)
│   ├── src/
│   │   ├── main.rs        入口
│   │   ├── lexer/         词法分析器
│   │   ├── parser/        语法分析器（AST）
│   │   ├── typechecker/   类型检查 + 空安全
│   │   ├── ir/            中间表示 (LumiIR)
│   │   ├── codegen/       代码生成 (LLVM / Cranelift)
│   │   └── driver/        编译驱动
│   ├── Cargo.toml
│   └── tests/
├── stdlib/                标准库
│   ├── core/              核心类型 (Int, String, List, Map)
│   ├── io/                IO 操作
│   ├── net/               网络
│   ├── ui/                UI 组件绑定
│   └── async/             异步运行时
├── runtime/               轻量运行时 (GC, 反射)
├── docs/                  语言文档
│   ├── spec.md            语言规范
│   ├── getting-started.md 入门指南
│   └── examples.md        示例代码
├── examples/              示例应用
└── tools/                 辅助工具
    ├── lsfmt/             代码格式化
    └── lslint/            代码检查
```

## 快速开始

```bash
# 编译编译器
cd compiler && cargo build --release

# 编译 .ls 文件
lsc build hello.ls -o hello

# 直接运行
lsc run hello.ls

# 格式化代码
lsfmt hello.ls
```

## 语法速览

```lumiscript
@App(package = "com.example.counter", version = "1.0.0")
class CounterApp extends LumiApp {
    @State var count: Int = 0

    override fun body(): View {
        Column(spacing: 16) {
            Text("Count: ${count}").style(.headline)
            Row(spacing: 12) {
                Button("-") { count -= 1 }
                Button("+") { count += 1 }
            }
        }
    }
}
```

## License

Apache 2.0
