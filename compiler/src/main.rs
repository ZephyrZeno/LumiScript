//! LSC - LumiScript Compiler / LumiScript 编译器
//!
//! Compiles .ls source files to native executables via Cranelift.
//! 通过 Cranelift 将 .ls 源文件编译为原生可执行文件。

mod lexer;
mod parser;
mod typechecker;
mod ir;
mod codegen;

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process;

#[derive(Parser)]
#[command(name = "lsc", version, about = "LumiScript Compiler")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Build a .ls file to native binary / 编译 .ls 文件为原生二进制
    Build {
        /// Source file path / 源文件路径
        input: PathBuf,
        /// Output binary path / 输出路径
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Optimization level (0-3) / 优化级别
        #[arg(short = 'O', long, default_value = "2")]
        opt_level: u8,
        /// Emit IR instead of binary / 输出中间表示
        #[arg(long)]
        emit_ir: bool,
    },
    /// Compile and run immediately / 编译并立即运行
    Run {
        /// Source file path / 源文件路径
        input: PathBuf,
        /// Arguments to pass / 传递的参数
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    /// Check source without compiling / 仅检查不编译
    Check {
        input: PathBuf,
    },
    /// Format source code / 格式化源代码
    Fmt {
        input: PathBuf,
        /// Write changes in-place / 就地修改
        #[arg(short, long)]
        write: bool,
    },
}

fn main() {
    let cli = Cli::parse();

    let result = match cli.command {
        Command::Build { input, output, opt_level, emit_ir } => {
            compile(&input, output.as_deref(), opt_level, emit_ir)
        }
        Command::Run { input, args } => {
            run(&input, &args)
        }
        Command::Check { input } => {
            check(&input)
        }
        Command::Fmt { input, write } => {
            fmt(&input, write)
        }
    };

    if let Err(e) = result {
        eprintln!("error: {e}");
        process::exit(1);
    }
}

fn compile(
    input: &std::path::Path,
    output: Option<&std::path::Path>,
    opt_level: u8,
    emit_ir: bool,
) -> Result<(), String> {
    let source = std::fs::read_to_string(input)
        .map_err(|e| format!("cannot read '{}': {e}", input.display()))?;

    // Phase 1: Lexing / 词法分析
    let tokens = lexer::tokenize(&source)
        .map_err(|e| format!("lexer error: {e}"))?;

    // Phase 2: Parsing / 语法分析
    let ast = parser::parse(&tokens)
        .map_err(|e| format!("parse error: {e}"))?;

    // Phase 3: Type checking / 类型检查
    let typed_ast = typechecker::check(&ast)
        .map_err(|e| format!("type error: {e}"))?;

    // Phase 4: IR generation / IR 生成
    let ir_module = ir::lower(&typed_ast)
        .map_err(|e| format!("IR error: {e}"))?;

    if emit_ir {
        println!("{}", ir_module.dump());
        return Ok(());
    }

    // Phase 5: Code generation / 代码生成
    let out_path = output.map(|p| p.to_path_buf()).unwrap_or_else(|| {
        let stem = input.file_stem().unwrap().to_str().unwrap();
        PathBuf::from(stem)
    });

    codegen::emit_binary(&ir_module, &out_path, opt_level)
        .map_err(|e| format!("codegen error: {e}"))?;

    eprintln!("compiled: {} -> {}", input.display(), out_path.display());
    Ok(())
}

fn run(input: &std::path::Path, args: &[String]) -> Result<(), String> {
    let tmp = std::env::temp_dir().join("lsc_run");
    compile(input, Some(&tmp), 1, false)?;

    let status = std::process::Command::new(&tmp)
        .args(args)
        .status()
        .map_err(|e| format!("exec error: {e}"))?;

    let _ = std::fs::remove_file(&tmp);
    if !status.success() {
        return Err(format!("program exited with {status}"));
    }
    Ok(())
}

fn check(input: &std::path::Path) -> Result<(), String> {
    let source = std::fs::read_to_string(input)
        .map_err(|e| format!("cannot read '{}': {e}", input.display()))?;

    let tokens = lexer::tokenize(&source)?;
    let ast = parser::parse(&tokens)?;
    let _ = typechecker::check(&ast)?;

    eprintln!("check: {} OK", input.display());
    Ok(())
}

fn fmt(input: &std::path::Path, _write: bool) -> Result<(), String> {
    eprintln!("fmt: not yet implemented");
    let _ = input;
    Ok(())
}
