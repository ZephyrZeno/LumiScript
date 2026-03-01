//! LSC - LumiScript Compiler & Build Tool

mod lexer;
mod parser;
mod typechecker;
mod ir;
mod bytecode;

use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Default, serde::Deserialize)]
struct Manifest { project: Option<Meta> }
#[derive(Debug, Default, serde::Deserialize)]
struct Meta {
    name: Option<String>,
    package: Option<String>,
    version: Option<String>,
    author: Option<String>,
    description: Option<String>,
    #[serde(rename = "type")]
    project_type: Option<String>,
}

#[derive(Parser)]
#[command(name = "lsc", version = "0.1.0", about = "LumiScript Compiler")]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Compile and run the project
    Run {
        /// Source file (defaults to src/main.ls)
        input: Option<PathBuf>,
        /// Arguments to pass to the program
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    /// Build the project
    Build {
        /// Source file (defaults to src/main.ls)
        input: Option<PathBuf>,
        /// Output path
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Release mode (optimized)
        #[arg(long)]
        release: bool,
        /// Package as .lmpk
        #[arg(long)]
        pack: bool,
        /// Emit IR instead of binary
        #[arg(long)]
        emit_ir: bool,
    },
    /// Run project tests
    Test {
        /// Test filter pattern
        #[arg(default_value = "")]
        filter: String,
    },
    /// Type-check without compiling
    Check {
        /// Source file (defaults to src/main.ls)
        input: Option<PathBuf>,
    },
    /// Initialize a new LumiScript project
    Init {
        /// Project name
        name: String,
        /// Package identifier
        #[arg(long, default_value = "com.example.app")]
        package: String,
    },
    /// Format source code
    Fmt {
        /// Source file or directory
        input: Option<PathBuf>,
        /// Write changes in-place
        #[arg(short, long)]
        write: bool,
    },
}

fn main() {
    let cli = Cli::parse();
    let r = match cli.command {
        Cmd::Run { input, args } => cmd_run(input.as_deref(), &args),
        Cmd::Build { input, output, release, pack, emit_ir } =>
            cmd_build(input.as_deref(), output.as_deref(), release, pack, emit_ir),
        Cmd::Test { filter } => cmd_test(&filter),
        Cmd::Check { input } => cmd_check(input.as_deref()),
        Cmd::Init { name, package } => cmd_init(&name, &package),
        Cmd::Fmt { input, write } => cmd_fmt(input.as_deref(), write),
    };
    if let Err(e) = r {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

// ── Helpers ──

fn manifest() -> Manifest {
    std::fs::read_to_string("project.toml").ok()
        .and_then(|c| toml::from_str(&c).ok())
        .unwrap_or_default()
}

fn resolve(input: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = input {
        if p.exists() { return Ok(p.into()); }
        return Err(format!("not found: {}", p.display()));
    }
    for c in ["src/main.ls", "main.ls", "src/app.ls"] {
        let p = PathBuf::from(c);
        if p.exists() { return Ok(p); }
    }
    Err("no entry file found (expected src/main.ls)".into())
}

fn pname(m: &Manifest, e: &Path) -> String {
    m.project.as_ref().and_then(|p| p.name.clone())
        .unwrap_or_else(|| e.file_stem().unwrap_or_default().to_string_lossy().into())
}

fn find_ls(dir: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.filter_map(|e| e.ok()) {
            let p = e.path();
            if p.is_dir() { v.extend(find_ls(&p)); }
            else if p.extension().map_or(false, |x| x == "ls") { v.push(p); }
        }
    }
    v
}

fn find_files_recursive(dir: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.filter_map(|e| e.ok()) {
            let p = e.path();
            if p.is_dir() { v.extend(find_files_recursive(&p)); }
            else { v.push(p); }
        }
    }
    v
}


// ── Commands ──

fn cmd_build(
    input: Option<&Path>, output: Option<&Path>,
    release: bool, _pack: bool, emit_ir: bool,
) -> Result<(), String> {
    let entry = resolve(input)?;
    let m = manifest();
    let name = pname(&m, &entry);
    let mode = if release { "release" } else { "debug" };
    let opt = if release { 2 } else { 0 };

    eprintln!("Building {name} ({mode})");
    let t0 = Instant::now();

    let sd = entry.parent().unwrap_or(Path::new("."));
    let sources = find_ls(sd);
    eprintln!("  {} source(s)", sources.len().max(1));

    // Compile pipeline (lex → parse → check → IR)
    let src = std::fs::read_to_string(&entry)
        .map_err(|e| format!("read '{}': {e}", entry.display()))?;

    eprintln!("  Lexing {}", entry.display());
    let toks = lexer::tokenize(&src).map_err(|e| format!("lex: {e}"))?;
    eprintln!("    {} tokens", toks.len());

    eprintln!("  Parsing");
    let ast = parser::parse(&toks).map_err(|e| format!("parse: {e}"))?;
    eprintln!("    {} imports, {} decls", ast.imports.len(), ast.decls.len());

    eprintln!("  Checking");
    let typed = typechecker::check(&ast).map_err(|e| format!("type: {e}"))?;

    if emit_ir {
        eprintln!("  Lowering IR");
        let ir = ir::lower(&typed).map_err(|e| format!("IR: {e}"))?;
        println!("{}", ir.dump());
        return Ok(());
    }

    // Compile to bytecode
    eprintln!("  Compiling bytecode");
    let bc_module = bytecode::compile(&typed).map_err(|e| format!("bytecode: {e}"))?;
    let bc_bytes = bc_module.serialize();
    eprintln!("    {} function(s), {} class(es), {} constant(s)",
        bc_module.functions.len(), bc_module.classes.len(), bc_module.constants.len());
    eprintln!("    {} bytes bytecode", bc_bytes.len());

    // Disassemble in debug mode
    if !release {
        for func in &bc_module.functions {
            eprint!("{}", lumi_bytecode::chunk::disassemble(func, &bc_module.constants));
        }
    }

    // Package as .lmpk (LumiOS application package)
    let ver = m.project.as_ref()
        .and_then(|p| p.version.clone()).unwrap_or("0.1.0".into());
    let pkg_name = m.project.as_ref()
        .and_then(|p| p.package.clone()).unwrap_or(format!("com.app.{}", name.to_lowercase()));

    let od = PathBuf::from(format!("build/{mode}"));
    let _ = std::fs::create_dir_all(&od);

    let pkg_path = output.map(|p| p.into()).unwrap_or_else(|| {
        od.join(format!("{name}-{ver}.lmpk"))
    });

    eprintln!("  Packaging {}", pkg_path.display());

    // Collect package contents
    let mut items: Vec<(String, Vec<u8>)> = vec![];

    // 1. manifest
    if Path::new("project.toml").exists() {
        items.push(("project.toml".into(),
            std::fs::read("project.toml").unwrap_or_default()));
    }

    // 2. Compiled bytecode
    items.push(("code.lsbc".into(), bc_bytes));

    // 3. Resources directory
    if Path::new("resources").exists() {
        for f in find_files_recursive(Path::new("resources")) {
            if let Ok(d) = std::fs::read(&f) {
                items.push((f.display().to_string(), d));
            }
        }
    }

    // Write LMPK v3 format (with bytecode)
    let mut buf: Vec<u8> = vec![];
    buf.extend(b"LMPK");
    buf.push(0x03); // format version 3 (bytecode)
    // Package metadata header (JSON)
    let meta = format!(
        r#"{{"name":"{name}","package":"{pkg_name}","version":"{ver}","type":"app","entries":{count},"runtime":"lumi-vm"}}"#,
        count = items.len()
    );
    let meta_bytes = meta.as_bytes();
    buf.extend(&(meta_bytes.len() as u32).to_le_bytes());
    buf.extend(meta_bytes);
    // File entries
    for (n, d) in &items {
        let nb = n.as_bytes();
        buf.extend(&(nb.len() as u32).to_le_bytes());
        buf.extend(nb);
        buf.extend(&(d.len() as u64).to_le_bytes());
        buf.extend(d);
    }
    std::fs::write(&pkg_path, &buf).map_err(|e| format!("pack: {e}"))?;

    eprintln!("  Output: {}", pkg_path.display());
    eprintln!("  Package: {pkg_name}");
    eprintln!("  {} file(s), {} bytes total", items.len(), buf.len());
    eprintln!("  Finished {mode} {:.2}s", t0.elapsed().as_secs_f64());
    Ok(())
}

fn cmd_run(input: Option<&Path>, _args: &[String]) -> Result<(), String> {
    let entry = resolve(input)?;
    let m = manifest();
    let name = pname(&m, &entry);

    eprintln!("Compiling {name}");
    let t0 = Instant::now();

    // Compile pipeline (lex → parse → check → IR) — no native binary
    let src = std::fs::read_to_string(&entry)
        .map_err(|e| format!("read '{}': {e}", entry.display()))?;

    eprintln!("  Lexing {}", entry.display());
    let toks = lexer::tokenize(&src).map_err(|e| format!("lex: {e}"))?;
    eprintln!("    {} tokens", toks.len());

    eprintln!("  Parsing");
    let ast = parser::parse(&toks).map_err(|e| format!("parse: {e}"))?;
    eprintln!("    {} imports, {} decls", ast.imports.len(), ast.decls.len());

    eprintln!("  Checking");
    let _typed = typechecker::check(&ast).map_err(|e| format!("type: {e}"))?;

    eprintln!("  Compiled {:.2}s", t0.elapsed().as_secs_f64());
    eprintln!("");
    eprintln!("Running {name} (dev preview)");
    eprintln!("---");

    // Dev preview: interpret / simulate the app
    // Walk top-level declarations and print app structure
    for decl in &ast.decls {
        match decl {
            parser::Stmt::ClassDecl { name: cn, fields, methods, .. } => {
                eprintln!("  App class: {cn}");
                for f in fields {
                    if let parser::Stmt::VarDecl { name: vn, ty, .. } = f {
                        let ts = ty.as_ref().map(|t| format!("{:?}", t)).unwrap_or("auto".into());
                        eprintln!("    state: {vn}: {ts}");
                    }
                }
                let view_count = methods.iter().filter(|m| matches!(m, parser::Stmt::ViewBlock(_))).count();
                let fun_count = methods.iter().filter(|m| matches!(m, parser::Stmt::FunDecl{..})).count();
                eprintln!("    {} view(s), {} method(s)", view_count, fun_count);
            }
            _ => {}
        }
    }

    eprintln!("---");
    eprintln!("  App ready (LumiOS runtime required for full execution)");
    eprintln!("  Use 'lsc build' to create .lmpk package");
    Ok(())
}

fn cmd_test(filter: &str) -> Result<(), String> {
    eprintln!("Testing");
    let t0 = Instant::now();

    let mut tfs = vec![];
    for d in ["src", "tests", "test"] {
        let dp = Path::new(d);
        if !dp.exists() { continue; }
        for f in find_ls(dp) {
            let n = f.file_stem().unwrap_or_default().to_string_lossy();
            let in_test_dir = f.parent().map_or(false, |p| {
                let s = p.file_name().unwrap_or_default().to_string_lossy();
                s == "tests" || s == "test"
            });
            if n.ends_with("_test") || n.starts_with("test_") || in_test_dir {
                if filter.is_empty() || n.contains(filter) { tfs.push(f); }
            }
        }
    }

    if tfs.is_empty() {
        eprintln!("  No test files found");
        eprintln!("  (expected: src/*_test.ls or tests/*.ls)");
        return Ok(());
    }

    let (mut pass, mut fail) = (0usize, 0usize);
    for tf in &tfs {
        eprint!("  test {} ... ", tf.display());
        let s = std::fs::read_to_string(tf).map_err(|e| e.to_string())?;
        match lexer::tokenize(&s)
            .and_then(|t| parser::parse(&t))
            .and_then(|a| typechecker::check(&a).map_err(|e| e.to_string()))
        {
            Ok(_) => { eprintln!("ok"); pass += 1; }
            Err(e) => { eprintln!("FAIL {e}"); fail += 1; }
        }
    }

    eprintln!("\n  {pass} passed, {fail} failed ({:.2}s)",
        t0.elapsed().as_secs_f64());
    if fail > 0 { Err(format!("{fail} test(s) failed")) } else { Ok(()) }
}

fn cmd_check(input: Option<&Path>) -> Result<(), String> {
    let entry = resolve(input)?;
    let m = manifest();
    let name = pname(&m, &entry);

    eprintln!("Checking {name}");
    let sd = entry.parent().unwrap_or(Path::new("."));
    let files = find_ls(sd);
    let total = files.len().max(1);
    let mut errors = 0usize;

    for f in if files.is_empty() { vec![entry.clone()] } else { files } {
        let s = std::fs::read_to_string(&f).map_err(|e| e.to_string())?;
        match lexer::tokenize(&s)
            .and_then(|t| parser::parse(&t))
            .and_then(|a| typechecker::check(&a).map_err(|e| e.to_string()))
        {
            Ok(_) => eprintln!("  OK {}", f.display()),
            Err(e) => { eprintln!("  FAIL {} - {e}", f.display()); errors += 1; }
        }
    }

    if errors > 0 {
        Err(format!("{errors}/{total} file(s) have errors"))
    } else {
        eprintln!("  All {total} file(s) OK");
        Ok(())
    }
}

fn cmd_init(name: &str, package: &str) -> Result<(), String> {
    let dir = Path::new(name);
    if dir.exists() { return Err(format!("'{}' already exists", name)); }

    std::fs::create_dir_all(dir.join("src")).map_err(|e| e.to_string())?;

    let toml = format!(
        "[project]\nname = \"{name}\"\npackage = \"{package}\"\n\
         version = \"0.1.0\"\nauthor = \"\"\n\
         description = \"A LumiScript application\"\ntype = \"app\"\n\n\
         [dependencies]\n");
    std::fs::write(dir.join("project.toml"), toml).map_err(|e| e.to_string())?;

    let main = format!(
        "// {name} — LumiScript\n\nimport lumi.app\nimport lumi.ui\n\n\
         @App(package = \"{package}\", version = \"1.0.0\")\n\
         class MainApp {{\n    view {{\n        Column(spacing: 16) {{\n\
         \x20           Text(\"Hello, {name}!\")\n\
         \x20               .fontSize(24)\n        }}\n        .padding(24)\n    }}\n}}\n");
    std::fs::write(dir.join("src/main.ls"), main).map_err(|e| e.to_string())?;

    eprintln!("Created {name}/");
    eprintln!("  project.toml");
    eprintln!("  src/main.ls");
    eprintln!("\nRun: cd {name} && lsc run");
    Ok(())
}

fn cmd_fmt(input: Option<&Path>, _write: bool) -> Result<(), String> {
    let _ = input;
    eprintln!("fmt: not yet implemented");
    Ok(())
}
