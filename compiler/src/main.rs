//! LSC - LumiScript Compiler & Build Tool

mod bytecode;
mod ir;
mod lexer;
mod parser;
mod typechecker;

use clap::{Parser, Subcommand};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Default, Clone, serde::Deserialize)]
struct Manifest {
    project: Option<Meta>,
    #[serde(default)]
    dependencies: BTreeMap<String, String>,
}

#[derive(Debug, Default, Clone, serde::Deserialize)]
struct Meta {
    name: Option<String>,
    package: Option<String>,
    version: Option<String>,
    author: Option<String>,
    description: Option<String>,
    #[serde(rename = "type")]
    project_type: Option<String>,
}

#[derive(Debug, Default, Clone, serde::Deserialize)]
struct SdkRegistry {
    #[serde(default)]
    lib: Vec<SdkLibrary>,
}

#[derive(Debug, Default, Clone, serde::Deserialize)]
struct SdkLibrary {
    name: String,
}

#[derive(Debug)]
struct ProjectContext {
    root: PathBuf,
    entry: PathBuf,
    manifest_path: Option<PathBuf>,
    manifest: Manifest,
}

#[derive(Debug)]
struct FrontEndOutput {
    tokens: Vec<lexer::Token>,
    imports: Vec<String>,
    ast: parser::Program,
    typed: typechecker::TypedProgram,
    linked_modules: Vec<PathBuf>,
}

#[derive(Clone)]
struct ParsedModule {
    path: PathBuf,
    imports: Vec<String>,
    ast: parser::Program,
    tokens: Vec<lexer::Token>,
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
    let result = match cli.command {
        Cmd::Run { input, args } => cmd_run(input.as_deref(), &args),
        Cmd::Build {
            input,
            output,
            release,
            pack,
            emit_ir,
        } => cmd_build(input.as_deref(), output.as_deref(), release, pack, emit_ir),
        Cmd::Test { filter } => cmd_test(&filter),
        Cmd::Check { input } => cmd_check(input.as_deref()),
        Cmd::Init { name, package } => cmd_init(&name, &package),
        Cmd::Fmt { input, write } => cmd_fmt(input.as_deref(), write),
    };

    if let Err(error) = result {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn load_manifest(manifest_path: Option<&Path>) -> Manifest {
    manifest_path
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|content| toml::from_str(&content).ok())
        .unwrap_or_default()
}

fn lumiscript_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap_or(Path::new("."))
        .to_path_buf()
}

fn sdk_registry_path() -> PathBuf {
    lumiscript_root().join("sdk").join("sdk.toml")
}

fn load_sdk_registry() -> SdkRegistry {
    fs::read_to_string(sdk_registry_path())
        .ok()
        .and_then(|content| toml::from_str(&content).ok())
        .unwrap_or_default()
}

fn stdlib_module_path(import: &str) -> Option<PathBuf> {
    if !import.starts_with("lumi.") {
        return None;
    }

    let module = import.rsplit('.').next()?;
    let path = lumiscript_root().join("stdlib").join(module).join("mod.ls");
    path.exists().then_some(path)
}

fn sdk_library_path(import: &str) -> Option<PathBuf> {
    let path = lumiscript_root()
        .join("sdk")
        .join("libs")
        .join(format!("{import}.toml"));
    path.exists().then_some(path)
}

fn validate_imports(imports: &[String]) -> Result<(), String> {
    let sdk_registry = load_sdk_registry();
    for import in imports {
        if !import.starts_with("lumi.") {
            continue;
        }

        let known_sdk_lib = sdk_registry.lib.iter().any(|lib| lib.name == *import);
        let has_module = stdlib_module_path(import).is_some();
        let has_sdk_file = sdk_library_path(import).is_some();
        if !known_sdk_lib && !has_module && !has_sdk_file {
            return Err(format!("unknown Lumi SDK import '{import}'"));
        }
    }
    Ok(())
}

fn push_unique_string(items: &mut Vec<String>, value: String) {
    if !items.iter().any(|item| item == &value) {
        items.push(value);
    }
}

fn push_unique_item(items: &mut Vec<(String, Vec<u8>)>, item_name: String, data: Vec<u8>) {
    if items.iter().any(|(name, _)| name == &item_name) {
        return;
    }
    items.push((item_name, data));
}

fn is_source_linked_import(import: &str) -> bool {
    if import.starts_with("lumi.") {
        matches!(import, "lumi.collections")
    } else {
        true
    }
}

fn resolve_local_module_path(root: &Path, import: &str) -> Option<PathBuf> {
    let module_rel = import.replace('.', "/");
    let candidates = [
        root.join("src").join(format!("{module_rel}.ls")),
        root.join("src").join(&module_rel).join("mod.ls"),
        root.join(format!("{module_rel}.ls")),
        root.join(module_rel).join("mod.ls"),
    ];

    candidates.into_iter().find(|candidate| candidate.exists())
}

fn resolve_linked_module_path(root: &Path, import: &str) -> Option<PathBuf> {
    if !is_source_linked_import(import) {
        return None;
    }

    if import.starts_with("lumi.") {
        stdlib_module_path(import)
    } else {
        resolve_local_module_path(root, import)
    }
}

fn normalize_module_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn parse_module(path: &Path) -> Result<ParsedModule, String> {
    let source =
        fs::read_to_string(path).map_err(|error| format!("read '{}': {error}", path.display()))?;
    let tokens = lexer::tokenize(&source)
        .map_err(|error| format_diagnostic("lex", path, &source, &error))?;
    let ast = parser::parse(&tokens)
        .map_err(|error| format_diagnostic("parse", path, &source, &error))?;

    Ok(ParsedModule {
        path: path.to_path_buf(),
        imports: ast.imports.clone(),
        ast,
        tokens,
    })
}

fn load_module_graph(
    root: &Path,
    path: &Path,
    visited: &mut BTreeMap<PathBuf, ParsedModule>,
    visiting: &mut Vec<PathBuf>,
    order: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let normalized = normalize_module_path(path);
    if visited.contains_key(&normalized) {
        return Ok(());
    }

    if let Some(index) = visiting.iter().position(|item| item == &normalized) {
        let mut cycle = visiting[index..]
            .iter()
            .map(|item| item.display().to_string())
            .collect::<Vec<_>>();
        cycle.push(normalized.display().to_string());
        return Err(format!("module import cycle detected: {}", cycle.join(" -> ")));
    }

    let module = parse_module(path)?;
    validate_imports(&module.imports)
        .map_err(|error| format!("import error in {}: {error}", module.path.display()))?;

    visiting.push(normalized.clone());
    for import in &module.imports {
        if let Some(dep_path) = resolve_linked_module_path(root, import) {
            load_module_graph(root, &dep_path, visited, visiting, order)?;
        } else if !import.starts_with("lumi.") {
            return Err(format!(
                "module '{}' not found for {}",
                import,
                module.path.display()
            ));
        }
    }
    visiting.pop();

    visited.insert(normalized.clone(), module);
    order.push(normalized);
    Ok(())
}

fn package_support_items(imports: &[String]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut items = Vec::new();
    let sdk_path = sdk_registry_path();
    if sdk_path.exists() {
        let data = fs::read(&sdk_path)
            .map_err(|error| format!("read '{}': {error}", sdk_path.display()))?;
        push_unique_item(&mut items, "sdk/sdk.toml".to_string(), data);
    }

    for import in imports {
        if let Some(path) = sdk_library_path(import) {
            let file_name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let data =
                fs::read(&path).map_err(|error| format!("read '{}': {error}", path.display()))?;
            push_unique_item(&mut items, format!("sdk/libs/{file_name}"), data);
        }

        if let Some(path) = stdlib_module_path(import) {
            let module = import.rsplit('.').next().unwrap_or(import);
            let data =
                fs::read(&path).map_err(|error| format!("read '{}': {error}", path.display()))?;
            push_unique_item(&mut items, format!("stdlib/{module}/mod.ls"), data);
        }
    }

    Ok(items)
}

fn package_project_linked_modules(
    root: &Path,
    modules: &[PathBuf],
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut items = Vec::new();

    for module in modules {
        if let Ok(relative) = module.strip_prefix(root) {
            let item_name = relative.display().to_string();
            let data =
                fs::read(module).map_err(|error| format!("read '{}': {error}", module.display()))?;
            push_unique_item(&mut items, item_name, data);
        }
    }

    Ok(items)
}

fn find_entry_in(dir: &Path) -> Option<PathBuf> {
    ["src/main.ls", "main.ls", "src/app.ls"]
        .iter()
        .map(|candidate| dir.join(candidate))
        .find(|candidate| candidate.exists())
}

fn resolve_entry(input: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = input {
        if !path.exists() {
            return Err(format!("not found: {}", path.display()));
        }
        if path.is_dir() {
            return find_entry_in(path)
                .ok_or_else(|| format!("no entry file found in {}", path.display()));
        }
        return Ok(path.to_path_buf());
    }

    find_entry_in(Path::new("."))
        .ok_or_else(|| "no entry file found (expected src/main.ls)".to_string())
}

fn find_manifest_path(start: &Path) -> Option<PathBuf> {
    for dir in start.ancestors() {
        let manifest = dir.join("project.toml");
        if manifest.exists() {
            return Some(manifest);
        }
    }
    None
}

fn resolve_context(input: Option<&Path>) -> Result<ProjectContext, String> {
    let entry = resolve_entry(input)?;
    let base_dir = if entry.is_dir() {
        entry.clone()
    } else {
        entry.parent().unwrap_or(Path::new(".")).to_path_buf()
    };
    let manifest_path = find_manifest_path(&base_dir);
    let root = manifest_path
        .as_ref()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or(base_dir);
    let manifest = load_manifest(manifest_path.as_deref());

    Ok(ProjectContext {
        root,
        entry,
        manifest_path,
        manifest,
    })
}

fn project_name(manifest: &Manifest, entry: &Path) -> String {
    manifest
        .project
        .as_ref()
        .and_then(|project| project.name.clone())
        .unwrap_or_else(|| {
            entry
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
}

fn relative_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn find_ls(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                files.extend(find_ls(&path));
            } else if path.extension().map_or(false, |ext| ext == "ls") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

fn find_files_recursive(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                files.extend(find_files_recursive(&path));
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

fn source_files_for_check(context: &ProjectContext) -> Vec<PathBuf> {
    let src_dir = context.root.join("src");
    let mut files = if src_dir.exists() {
        find_ls(&src_dir)
    } else {
        find_ls(context.entry.parent().unwrap_or(&context.root))
    };
    if files.is_empty() {
        files.push(context.entry.clone());
    }
    files
}

fn test_files(root: &Path, filter: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for dir_name in ["src", "tests", "test"] {
        let dir = root.join(dir_name);
        if !dir.exists() {
            continue;
        }
        for file in find_ls(&dir) {
            let stem = file.file_stem().unwrap_or_default().to_string_lossy();
            let in_test_dir = file.parent().map_or(false, |parent| {
                let name = parent.file_name().unwrap_or_default().to_string_lossy();
                name == "tests" || name == "test"
            });
            if stem.ends_with("_test") || stem.starts_with("test_") || in_test_dir {
                if filter.is_empty() || stem.contains(filter) {
                    files.push(file);
                }
            }
        }
    }
    files.sort();
    files
}

fn parse_number_prefix(text: &str) -> Option<(usize, &str)> {
    let digits: String = text.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let value = digits.parse().ok()?;
    Some((value, &text[digits.len()..]))
}

fn extract_line_col(message: &str) -> Option<(usize, usize)> {
    if let Some(pos) = message.find("at line ") {
        let tail = &message[pos + "at line ".len()..];
        if let Some((line, rest)) = parse_number_prefix(tail) {
            if let Some(rest) = rest.strip_prefix(':') {
                if let Some((col, _)) = parse_number_prefix(rest) {
                    return Some((line, col));
                }
            }
            return Some((line, 1));
        }
    }

    if let Some(pos) = message.find("line ") {
        let tail = &message[pos + "line ".len()..];
        if let Some((line, rest)) = parse_number_prefix(tail) {
            if let Some(rest) = rest.strip_prefix(':') {
                if let Some((col, _)) = parse_number_prefix(rest) {
                    return Some((line, col));
                }
            }
            return Some((line, 1));
        }
    }

    None
}

fn format_diagnostic(stage: &str, path: &Path, source: &str, error: &str) -> String {
    if let Some((line, col)) = extract_line_col(error) {
        let snippet = source.lines().nth(line.saturating_sub(1)).unwrap_or("");
        let caret_width = col.saturating_sub(1);
        let caret = format!("{:width$}^", "", width = caret_width);
        return format!(
            "{stage} error in {}:{line}:{col}\n  {snippet}\n  {caret}\n  {error}",
            path.display()
        );
    }

    format!("{stage} error in {}: {error}", path.display())
}

fn compile_frontend(path: &Path) -> Result<FrontEndOutput, String> {
    let context = resolve_context(Some(path))?;
    let mut visited = BTreeMap::new();
    let mut visiting = Vec::new();
    let mut order = Vec::new();
    load_module_graph(&context.root, path, &mut visited, &mut visiting, &mut order)?;

    let entry_key = normalize_module_path(path);
    let entry_module = visited
        .get(&entry_key)
        .cloned()
        .ok_or_else(|| format!("internal: missing parsed entry module {}", path.display()))?;

    let mut imports = Vec::new();
    let mut decls = Vec::new();
    let mut linked_modules = Vec::new();

    for module_path in &order {
        if let Some(module) = visited.get(module_path) {
            for import in &module.imports {
                push_unique_string(&mut imports, import.clone());
            }

            if module_path != &entry_key {
                linked_modules.push(module.path.clone());
            }

            decls.extend(module.ast.decls.clone());
        }
    }

    let ast = parser::Program { imports, decls };
    let source = fs::read_to_string(path).unwrap_or_default();
    let typed = typechecker::check(&ast)
        .map_err(|error| format_diagnostic("type", path, &source, &error))?;

    Ok(FrontEndOutput {
        tokens: entry_module.tokens,
        imports: ast.imports.clone(),
        ast,
        typed,
        linked_modules,
    })
}

fn format_source(source: &str) -> String {
    let mut output = String::new();
    let mut indent = 0usize;
    let mut previous_blank = false;

    for raw_line in source.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            if !previous_blank {
                output.push('\n');
            }
            previous_blank = true;
            continue;
        }

        let leading_closers = line.chars().take_while(|ch| *ch == '}').count();
        indent = indent.saturating_sub(leading_closers);

        output.push_str(&"    ".repeat(indent));
        output.push_str(line);
        output.push('\n');

        let open_count = line.chars().filter(|ch| *ch == '{').count();
        let close_count = line.chars().filter(|ch| *ch == '}').count();
        if open_count > close_count {
            indent += open_count - close_count;
        } else if close_count > leading_closers && close_count - leading_closers > open_count {
            indent = indent.saturating_sub(close_count - leading_closers - open_count);
        }

        previous_blank = false;
    }

    if output.is_empty() {
        output.push('\n');
    }

    output
}

fn cmd_build(
    input: Option<&Path>,
    output: Option<&Path>,
    release: bool,
    pack: bool,
    emit_ir: bool,
) -> Result<(), String> {
    let context = resolve_context(input)?;
    let name = project_name(&context.manifest, &context.entry);
    let mode = if release { "release" } else { "debug" };

    eprintln!("Building {name} ({mode})");
    let t0 = Instant::now();

    let sources = source_files_for_check(&context);
    eprintln!("  {} source(s)", sources.len());

    let frontend = compile_frontend(&context.entry)?;
    eprintln!(
        "  Lexing {}",
        relative_display(&context.root, &context.entry)
    );
    eprintln!("    {} tokens", frontend.tokens.len());
    eprintln!("  Parsing");
    eprintln!(
        "    {} imports, {} decls",
        frontend.imports.len(),
        frontend.ast.decls.len()
    );
    if !frontend.linked_modules.is_empty() {
        eprintln!("    {} linked module(s)", frontend.linked_modules.len());
    }
    eprintln!("  Checking");

    if emit_ir {
        eprintln!("  Lowering IR");
        let lowered = ir::lower(&frontend.typed).map_err(|error| format!("IR: {error}"))?;
        println!("{}", lowered.dump());
        return Ok(());
    }

    eprintln!("  Compiling bytecode");
    let module =
        bytecode::compile(&frontend.typed).map_err(|error| format!("bytecode: {error}"))?;
    let bytecode_bytes = module.serialize();
    eprintln!(
        "    {} function(s), {} class(es), {} constant(s)",
        module.functions.len(),
        module.classes.len(),
        module.constants.len()
    );
    eprintln!("    {} bytes bytecode", bytecode_bytes.len());

    if !release {
        for func in &module.functions {
            eprint!(
                "{}",
                lumi_bytecode::chunk::disassemble(func, &module.constants)
            );
        }
    }

    let version = context
        .manifest
        .project
        .as_ref()
        .and_then(|project| project.version.clone())
        .unwrap_or_else(|| "0.1.0".to_string());
    let package_name = context
        .manifest
        .project
        .as_ref()
        .and_then(|project| project.package.clone())
        .unwrap_or_else(|| format!("com.app.{}", name.to_lowercase()));

    let build_dir = context.root.join("build").join(mode);
    let _ = fs::create_dir_all(&build_dir);
    if !pack {
        let artifact_path = output
            .map(Path::to_path_buf)
            .unwrap_or_else(|| build_dir.join(format!("{name}.lsbc")));
        fs::write(&artifact_path, &bytecode_bytes)
            .map_err(|error| format!("write '{}': {error}", artifact_path.display()))?;
        eprintln!("  Output: {}", artifact_path.display());
        eprintln!("  Finished {mode} {:.2}s", t0.elapsed().as_secs_f64());
        return Ok(());
    }

    let project_type = context
        .manifest
        .project
        .as_ref()
        .and_then(|project| project.project_type.clone())
        .unwrap_or_else(|| "app".to_string());
    let author = context
        .manifest
        .project
        .as_ref()
        .and_then(|project| project.author.clone())
        .unwrap_or_default();
    let description = context
        .manifest
        .project
        .as_ref()
        .and_then(|project| project.description.clone())
        .unwrap_or_default();
    let package_path = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| build_dir.join(format!("{name}-{version}.lmpk")));

    eprintln!("  Packaging {}", package_path.display());

    let mut items: Vec<(String, Vec<u8>)> = Vec::new();
    if let Some(manifest_path) = &context.manifest_path {
        items.push((
            "project.toml".to_string(),
            fs::read(manifest_path).unwrap_or_default(),
        ));
    }

    items.push(("code.lsbc".to_string(), bytecode_bytes));
    items.extend(package_support_items(&frontend.imports)?);
    items.extend(package_project_linked_modules(
        &context.root,
        &frontend.linked_modules,
    )?);

    let import_manifest = serde_json::json!({
        "imports": frontend.imports,
        "linked_modules": frontend
            .linked_modules
            .iter()
            .map(|path| relative_display(&context.root, path))
            .collect::<Vec<_>>(),
        "dependencies": context.manifest.dependencies,
    });
    items.push((
        "imports.json".to_string(),
        import_manifest.to_string().into_bytes(),
    ));

    let resources_dir = context.root.join("resources");
    if resources_dir.exists() {
        for file in find_files_recursive(&resources_dir) {
            if let Ok(data) = fs::read(&file) {
                let relative = file
                    .strip_prefix(&context.root)
                    .unwrap_or(&file)
                    .display()
                    .to_string();
                items.push((relative, data));
            }
        }
    }

    let mut buffer: Vec<u8> = Vec::new();
    buffer.extend(b"LMPK");
    buffer.push(0x03);

    let metadata = serde_json::json!({
        "name": name,
        "package": package_name,
        "version": version,
        "type": project_type,
        "author": author,
        "description": description,
        "imports": frontend.imports,
        "linkedModules": frontend
            .linked_modules
            .iter()
            .map(|path| relative_display(&context.root, path))
            .collect::<Vec<_>>(),
        "dependencies": context.manifest.dependencies,
        "entries": items.len(),
        "runtime": "lumi-vm",
    });
    let metadata_bytes = metadata.to_string().into_bytes();
    buffer.extend(&(metadata_bytes.len() as u32).to_le_bytes());
    buffer.extend(&metadata_bytes);

    for (item_name, data) in &items {
        let name_bytes = item_name.as_bytes();
        buffer.extend(&(name_bytes.len() as u32).to_le_bytes());
        buffer.extend(name_bytes);
        buffer.extend(&(data.len() as u64).to_le_bytes());
        buffer.extend(data);
    }

    fs::write(&package_path, &buffer).map_err(|error| format!("pack: {error}"))?;

    eprintln!("  Output: {}", package_path.display());
    eprintln!("  Package: {package_name}");
    eprintln!("  {} file(s), {} bytes total", items.len(), buffer.len());
    eprintln!("  Finished {mode} {:.2}s", t0.elapsed().as_secs_f64());
    Ok(())
}

fn cmd_run(input: Option<&Path>, _args: &[String]) -> Result<(), String> {
    let context = resolve_context(input)?;
    let name = project_name(&context.manifest, &context.entry);

    eprintln!("Compiling {name}");
    let t0 = Instant::now();

    let frontend = compile_frontend(&context.entry)?;
    eprintln!(
        "  Lexing {}",
        relative_display(&context.root, &context.entry)
    );
    eprintln!("    {} tokens", frontend.tokens.len());
    eprintln!("  Parsing");
    eprintln!(
        "    {} imports, {} decls",
        frontend.imports.len(),
        frontend.ast.decls.len()
    );
    if !frontend.linked_modules.is_empty() {
        eprintln!("    {} linked module(s)", frontend.linked_modules.len());
    }
    eprintln!("  Checking");
    eprintln!("  Compiled {:.2}s", t0.elapsed().as_secs_f64());
    eprintln!();
    eprintln!("Running {name} (dev preview)");
    eprintln!("---");

    for decl in &frontend.ast.decls {
        if let parser::Stmt::ClassDecl {
            name: class_name,
            fields,
            methods,
            ..
        } = decl
        {
            eprintln!("  App class: {class_name}");
            for field in fields {
                if let parser::Stmt::VarDecl {
                    name: field_name,
                    ty,
                    ..
                } = field
                {
                    let type_name = ty
                        .as_ref()
                        .map(|value| format!("{value:?}"))
                        .unwrap_or_else(|| "auto".to_string());
                    eprintln!("    state: {field_name}: {type_name}");
                }
            }
            let view_count = methods
                .iter()
                .filter(|method| matches!(method, parser::Stmt::ViewBlock(_)))
                .count();
            let method_count = methods
                .iter()
                .filter(|method| matches!(method, parser::Stmt::FunDecl { .. }))
                .count();
            eprintln!("    {view_count} view(s), {method_count} method(s)");
        }
    }

    eprintln!("---");
    eprintln!("  App ready (LumiOS runtime required for full execution)");
    eprintln!("  Use 'lsc build --pack' to create a .lmpk package");
    Ok(())
}

fn cmd_test(filter: &str) -> Result<(), String> {
    let current_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let manifest_path = find_manifest_path(&current_dir);
    let root = manifest_path
        .as_ref()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or(current_dir);

    eprintln!("Testing");
    let t0 = Instant::now();

    let files = test_files(&root, filter);
    if files.is_empty() {
        eprintln!("  No test files found");
        eprintln!("  (expected: src/*_test.ls or tests/*.ls)");
        return Ok(());
    }

    let mut passed = 0usize;
    let mut failed = 0usize;
    for file in &files {
        eprint!("  test {} ... ", relative_display(&root, file));
        match compile_frontend(file) {
            Ok(_) => {
                eprintln!("ok");
                passed += 1;
            }
            Err(error) => {
                eprintln!("FAIL");
                eprintln!("{error}");
                failed += 1;
            }
        }
    }

    eprintln!(
        "\n  {passed} passed, {failed} failed ({:.2}s)",
        t0.elapsed().as_secs_f64()
    );
    if failed > 0 {
        Err(format!("{failed} test(s) failed"))
    } else {
        Ok(())
    }
}

fn cmd_check(input: Option<&Path>) -> Result<(), String> {
    let context = resolve_context(input)?;
    let name = project_name(&context.manifest, &context.entry);

    eprintln!("Checking {name}");
    let files = source_files_for_check(&context);
    let total = files.len();
    let mut errors = 0usize;

    for file in files {
        match compile_frontend(&file) {
            Ok(_) => eprintln!("  OK {}", relative_display(&context.root, &file)),
            Err(error) => {
                eprintln!("  FAIL {}", relative_display(&context.root, &file));
                eprintln!("{error}");
                errors += 1;
            }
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
    if dir.exists() {
        return Err(format!("'{}' already exists", name));
    }

    fs::create_dir_all(dir.join("src")).map_err(|error| error.to_string())?;
    fs::create_dir_all(dir.join("resources")).map_err(|error| error.to_string())?;
    fs::create_dir_all(dir.join("tests")).map_err(|error| error.to_string())?;

    let manifest = format!(
        "[project]\n\
         name = \"{name}\"\n\
         package = \"{package}\"\n\
         version = \"0.1.0\"\n\
         author = \"\"\n\
         description = \"A LumiScript application\"\n\
         type = \"app\"\n\n\
         [dependencies]\n"
    );
    fs::write(dir.join("project.toml"), manifest).map_err(|error| error.to_string())?;

    let main_source = format!(
        "// {name} - LumiScript app\n\n\
         import lumi.app\n\
         import lumi.ui\n\n\
         @App(package = \"{package}\", version = \"0.1.0\")\n\
         class MainApp {{\n\
             @State var clicks: Int = 0\n\n\
             fun increment() {{\n\
                 clicks = clicks + 1\n\
             }}\n\n\
             view {{\n\
                 Scaffold {{\n\
                     AppBar(title: \"{name}\", background: Color(0x0F6CBD))\n\n\
                     Column {{\n\
                         Text(\"Ship faster with LumiScript\")\n\
                             .fontSize(24)\n\
                             .padding(Padding(24, 24, 8, 24))\n\
                         Text(\"Tap the button to verify state updates.\")\n\
                             .fontSize(14)\n\
                             .color(Color(0x5F6C7B))\n\
                             .padding(Padding(0, 24, 16, 24))\n\
                         Button(\"Clicks: \" + toString(clicks)) {{ increment() }}\n\
                             .background(Color(0x0F6CBD))\n\
                             .color(Color(0xFFFFFF))\n\
                             .borderRadius(16)\n\
                             .margin(Padding(0, 24, 0, 24))\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    fs::write(dir.join("src/main.ls"), main_source).map_err(|error| error.to_string())?;

    let smoke_test = "fun test_smoke(): String {\n    return \"ok\"\n}\n";
    fs::write(dir.join("tests/app_smoke_test.ls"), smoke_test)
        .map_err(|error| error.to_string())?;

    let readme = format!(
        "# {name}\n\n\
         Generated by `lsc init`.\n\n\
         Commands:\n\
         - `lsc run`\n\
         - `lsc check`\n\
         - `lsc build`        # emit .lsbc bytecode\n\
         - `lsc build --pack` # emit .lmpk package\n\
         - `lsc fmt --write`\n"
    );
    fs::write(dir.join("README.md"), readme).map_err(|error| error.to_string())?;

    fs::write(dir.join(".gitignore"), "build/\n").map_err(|error| error.to_string())?;

    eprintln!("Created {name}/");
    eprintln!("  project.toml");
    eprintln!("  src/main.ls");
    eprintln!("  tests/app_smoke_test.ls");
    eprintln!("  README.md");
    eprintln!("\nRun: cd {name} && lsc run");
    Ok(())
}

fn cmd_fmt(input: Option<&Path>, write: bool) -> Result<(), String> {
    let target = if let Some(path) = input {
        path.to_path_buf()
    } else if Path::new("src").exists() {
        PathBuf::from("src")
    } else {
        PathBuf::from(".")
    };

    if !target.exists() {
        return Err(format!("not found: {}", target.display()));
    }

    let files = if target.is_file() {
        vec![target.clone()]
    } else {
        find_ls(&target)
    };

    if files.is_empty() {
        return Err("no LumiScript files found".to_string());
    }

    let total = files.len();
    let single_file = total == 1;
    let mut changed = 0usize;

    for file in files {
        let source = fs::read_to_string(&file)
            .map_err(|error| format!("read '{}': {error}", file.display()))?;
        let formatted = format_source(&source);

        if write {
            if formatted != source {
                fs::write(&file, formatted)
                    .map_err(|error| format!("write '{}': {error}", file.display()))?;
                changed += 1;
            }
            continue;
        }

        if !single_file {
            println!("// {}", file.display());
        }
        print!("{formatted}");
    }

    if write {
        eprintln!("Formatted {changed}/{total} file(s)");
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_project_dir(name: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("lsc-{name}-{nonce}"));
        fs::create_dir_all(dir.join("src")).expect("create temp src");
        dir
    }

    #[test]
    fn validates_known_lumi_imports() {
        let imports = vec![
            "lumi.app".to_string(),
            "lumi.ui".to_string(),
            "lumi.system".to_string(),
        ];
        validate_imports(&imports).expect("known Lumi imports should validate");
    }

    #[test]
    fn rejects_unknown_lumi_imports() {
        let imports = vec!["lumi.unknown".to_string()];
        let error = validate_imports(&imports).expect_err("unknown import should fail");
        assert!(error.contains("lumi.unknown"));
    }

    #[test]
    fn packages_sdk_and_stdlib_support_files() {
        let items = package_support_items(&[
            "lumi.app".to_string(),
            "lumi.system".to_string(),
        ])
        .expect("support files");

        assert!(items.iter().any(|(name, _)| name == "sdk/sdk.toml"));
        assert!(items
            .iter()
            .any(|(name, _)| name == "sdk/libs/lumi.app.toml"));
        assert!(items
            .iter()
            .any(|(name, _)| name == "sdk/libs/lumi.system.toml"));
        assert!(items
            .iter()
            .any(|(name, _)| name == "stdlib/system/mod.ls"));
    }

    #[test]
    fn links_local_project_modules_into_frontend() {
        let root = temp_project_dir("module-link");
        fs::write(
            root.join("project.toml"),
            "[project]\nname=\"ModuleLink\"\npackage=\"com.example.modulelink\"\nversion=\"0.1.0\"\ntype=\"app\"\n\n[dependencies]\n",
        )
        .expect("write manifest");
        fs::write(
            root.join("src").join("helpers.ls"),
            "fun headline(name: String): String {\n    return \"Hello \" + name\n}\n",
        )
        .expect("write helper");
        fs::write(
            root.join("src").join("main.ls"),
            "import helpers\nimport lumi.app\nimport lumi.ui\n\n@App(package = \"com.example.modulelink\", version = \"0.1.0\")\nclass MainApp {\n    view {\n        Text(headline(\"Lumi\"))\n    }\n}\n",
        )
        .expect("write main");

        let frontend = compile_frontend(&root.join("src").join("main.ls")).expect("compile");
        assert!(frontend.imports.iter().any(|import| import == "helpers"));
        assert_eq!(frontend.linked_modules.len(), 1);
        assert!(frontend
            .linked_modules
            .iter()
            .any(|path| path.ends_with("helpers.ls")));
        assert!(frontend.ast.decls.len() >= 2);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn reports_local_import_cycles() {
        let root = temp_project_dir("module-cycle");
        fs::write(
            root.join("project.toml"),
            "[project]\nname=\"ModuleCycle\"\npackage=\"com.example.modulecycle\"\nversion=\"0.1.0\"\ntype=\"app\"\n\n[dependencies]\n",
        )
        .expect("write manifest");
        fs::write(
            root.join("src").join("main.ls"),
            "import alpha\nfun main(): Void {}\n",
        )
        .expect("write main");
        fs::write(
            root.join("src").join("alpha.ls"),
            "import beta\nfun alpha(): String { return \"alpha\" }\n",
        )
        .expect("write alpha");
        fs::write(
            root.join("src").join("beta.ls"),
            "import alpha\nfun beta(): String { return \"beta\" }\n",
        )
        .expect("write beta");

        let error =
            compile_frontend(&root.join("src").join("main.ls")).expect_err("cycle should fail");
        assert!(error.contains("module import cycle"));
        assert!(error.contains("alpha"));
        assert!(error.contains("beta"));

        let _ = fs::remove_dir_all(root);
    }
}
