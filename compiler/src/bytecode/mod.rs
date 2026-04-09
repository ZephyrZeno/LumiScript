//! Bytecode Compiler — converts typed AST into LumiScript bytecode
//!
//! Takes the output of the typechecker and produces a lumi_bytecode::Module
//! that can be serialized into .lmpk packages and executed by lumi-vm.

use crate::parser::ast::{BinOp, UnaryOp};
use crate::typechecker::*;
use lumi_bytecode::chunk::{ClassDef, Constant, FuncChunk, Module};
use lumi_bytecode::op::Op;

/// Compile a typed program into a bytecode module
pub fn compile(program: &TypedProgram) -> Result<Module, String> {
    let mut compiler = Compiler::new();
    compiler.compile_program(program)?;
    Ok(compiler.module)
}

#[derive(Clone)]
struct Local {
    name: String,
    slot: u16,
    depth: usize,
}

struct Compiler {
    module: Module,
    /// Current function being compiled
    current_func: Option<FuncChunk>,
    /// Local variable tracking
    locals: Vec<Local>,
    /// Scope depth
    scope_depth: usize,
    /// Next local slot
    next_slot: u16,
}

impl Compiler {
    fn new() -> Self {
        Self {
            module: Module::new(),
            current_func: None,
            locals: Vec::new(),
            scope_depth: 0,
            next_slot: 0,
        }
    }

    fn compile_program(&mut self, program: &TypedProgram) -> Result<(), String> {
        // Create the entry function (<script>)
        let script_name = self.module.add_string("<script>");
        self.begin_function(script_name, 0);

        for decl in &program.decls {
            self.compile_decl(decl)?;
        }

        self.emit_op(Op::Null);
        self.emit_op(Op::Return);
        let script_func = self.end_function();
        let entry = self.module.add_function(script_func);
        self.module.entry = entry;

        Ok(())
    }

    fn compile_decl(&mut self, decl: &TypedDecl) -> Result<(), String> {
        match decl {
            TypedDecl::Function {
                name,
                params,
                ret: _,
                body,
            } => {
                let name_idx = self.module.add_string(name);
                let arity = params.len() as u8;

                // Save current compilation context
                let saved_func = self.current_func.take();
                let saved_locals = std::mem::take(&mut self.locals);
                let saved_depth = self.scope_depth;
                let saved_slot = self.next_slot;

                self.begin_function(name_idx, arity);

                // Register parameters as locals
                for (pname, _ty) in params {
                    self.add_local(pname.clone());
                }

                // Compile body
                for stmt in body {
                    self.compile_stmt(stmt)?;
                }

                // Implicit return null if no return statement
                if !self.last_was_return() {
                    self.emit_op(Op::Null);
                    self.emit_op(Op::Return);
                }

                let func = self.end_function();
                let func_idx = self.module.add_function(func);

                // Restore context
                self.current_func = saved_func;
                self.locals = saved_locals;
                self.scope_depth = saved_depth;
                self.next_slot = saved_slot;

                // In the parent scope, store the function ref as a global
                let name_idx2 = self.module.add_string(name);
                // Use Closure opcode (func_idx + 0 upvalues) to push a callable reference
                self.emit_op_u16(Op::Closure, func_idx);
                self.emit_byte(0); // 0 upvalues
                                   // Store function as global variable
                self.emit_op_u16(Op::StoreGlobal, name_idx2);
                self.emit_op(Op::Pop);
            }
            TypedDecl::Variable { name, ty: _, init } => {
                if let Some(expr) = init {
                    self.compile_expr(expr)?;
                } else {
                    self.emit_op(Op::Null);
                }

                if self.scope_depth == 0 {
                    // Global variable
                    let name_idx = self.module.add_string(name);
                    self.emit_op_u16(Op::StoreGlobal, name_idx);
                    self.emit_op(Op::Pop);
                } else {
                    // Local variable
                    self.add_local(name.clone());
                }
            }
            TypedDecl::Class {
                name,
                methods,
                fields,
            } => {
                let name_idx = self.module.add_string(name);

                // Compile fields
                let mut field_indices = Vec::new();
                for (fname, _) in fields {
                    let fidx = self.module.add_string(fname);
                    field_indices.push(fidx);
                }

                // Compile methods (each is a TypedDecl::Function)
                let mut method_entries = Vec::new();
                for method_decl in methods {
                    if let TypedDecl::Function {
                        name: mname,
                        params: mparams,
                        ret: _mret,
                        body: mbody,
                    } = method_decl
                    {
                        let mname_idx = self.module.add_string(mname);
                        let arity = mparams.len() as u8 + 1; // +1 for self

                        let saved_func = self.current_func.take();
                        let saved_locals = std::mem::take(&mut self.locals);
                        let saved_depth = self.scope_depth;
                        let saved_slot = self.next_slot;

                        self.begin_function(mname_idx, arity);
                        self.add_local("self".into());
                        for (pn, _) in mparams {
                            self.add_local(pn.clone());
                        }

                        for stmt in mbody {
                            self.compile_stmt(stmt)?;
                        }

                        if !self.last_was_return() {
                            self.emit_op(Op::Null);
                            self.emit_op(Op::Return);
                        }

                        let mfunc = self.end_function();
                        let mfunc_idx = self.module.add_function(mfunc);

                        self.current_func = saved_func;
                        self.locals = saved_locals;
                        self.scope_depth = saved_depth;
                        self.next_slot = saved_slot;

                        method_entries.push((mname_idx, mfunc_idx));
                    }
                }

                let class_def = ClassDef {
                    name_idx,
                    parent_idx: 0xFFFF,
                    fields: field_indices,
                    methods: method_entries,
                    annotations: Vec::new(),
                };
                self.module.classes.push(class_def);
            }
        }
        Ok(())
    }

    fn compile_stmt(&mut self, stmt: &TypedStmt) -> Result<(), String> {
        match stmt {
            TypedStmt::Expr(expr) => {
                // Check if this is Builder.onEvent(lambda) pattern
                if let Some((builder_call, builder_body, events)) =
                    Self::extract_builder_events(expr)
                {
                    self.compile_builder_with_events(builder_call, builder_body, &events)?;
                // Check if this is a leaf UI component like Text(label).fontSize(16)
                } else if let Some((comp_name, ctor_args, modifiers)) = Self::extract_ui_leaf(expr)
                {
                    self.compile_ui_leaf(comp_name, ctor_args, &modifiers)?;
                } else {
                    self.compile_expr(expr)?;
                }
                self.emit_op(Op::Pop);
            }
            TypedStmt::Return(expr) => {
                if let Some(e) = expr {
                    self.compile_expr(e)?;
                } else {
                    self.emit_op(Op::Null);
                }
                self.emit_op(Op::Return);
            }
            TypedStmt::VarDecl {
                name,
                init,
                mutable: _,
                ..
            } => {
                if let Some(expr) = init {
                    self.compile_expr(expr)?;
                } else {
                    self.emit_op(Op::Null);
                }
                if self.scope_depth == 0 {
                    let name_idx = self.module.add_string(name);
                    self.emit_op_u16(Op::StoreGlobal, name_idx);
                    self.emit_op(Op::Pop);
                } else {
                    self.add_local(name.clone());
                }
            }
            TypedStmt::If {
                cond,
                then_b,
                else_b,
            } => {
                self.compile_expr(cond)?;
                let else_jump = self.emit_jump(Op::JumpIfFalse);

                self.begin_scope();
                for s in then_b {
                    self.compile_stmt(s)?;
                }
                self.end_scope();

                if let Some(eb) = else_b {
                    let end_jump = self.emit_jump(Op::Jump);
                    self.patch_jump(else_jump);
                    self.begin_scope();
                    for s in eb {
                        self.compile_stmt(s)?;
                    }
                    self.end_scope();
                    self.patch_jump(end_jump);
                } else {
                    self.patch_jump(else_jump);
                }
            }
            TypedStmt::While { cond, body } => {
                let loop_start = self.current_offset();
                self.compile_expr(cond)?;
                let exit_jump = self.emit_jump(Op::JumpIfFalse);

                self.begin_scope();
                for s in body {
                    self.compile_stmt(s)?;
                }
                self.end_scope();

                self.emit_loop(loop_start);
                self.patch_jump(exit_jump);
            }
            TypedStmt::For {
                var,
                var_ty: _,
                iter,
                body,
            } => {
                // For loops: compile iterator, then loop
                self.compile_expr(iter)?;
                // TODO: proper iterator protocol
                // For now treat it as while(true) with the iterable
                let name_idx = self.module.add_string(var);
                self.emit_op_u16(Op::StoreGlobal, name_idx);
                self.emit_op(Op::Pop);

                self.begin_scope();
                for s in body {
                    self.compile_stmt(s)?;
                }
                self.end_scope();
            }
        }
        Ok(())
    }

    fn compile_expr(&mut self, expr: &TypedExpr) -> Result<(), String> {
        match &expr.kind {
            TypedExprKind::IntLit(n) => {
                if *n >= i16::MIN as i64 && *n <= i16::MAX as i64 {
                    // Small int: use constant pool
                    let idx = self.module.add_constant(Constant::Int(*n));
                    self.emit_op_u16(Op::Const, idx);
                } else {
                    self.emit_op(Op::IntLit);
                    self.emit_bytes(&n.to_le_bytes());
                }
            }
            TypedExprKind::FloatLit(f) => {
                let idx = self.module.add_constant(Constant::Float(*f));
                self.emit_op_u16(Op::Const, idx);
            }
            TypedExprKind::StringLit(s) => {
                let idx = self.module.add_string(s);
                self.emit_op_u16(Op::Const, idx);
            }
            TypedExprKind::BoolLit(true) => self.emit_op(Op::True),
            TypedExprKind::BoolLit(false) => self.emit_op(Op::False),
            TypedExprKind::Null => self.emit_op(Op::Null),
            TypedExprKind::ListLit(items) => {
                for item in items {
                    self.compile_expr(item)?;
                }
                self.emit_op_u16(Op::NewList, items.len() as u16);
            }

            TypedExprKind::Ident(name) => {
                // Try local first, then global
                if let Some(slot) = self.resolve_local(name) {
                    self.emit_op_u16(Op::LoadLocal, slot);
                } else {
                    let idx = self.module.add_string(name);
                    self.emit_op_u16(Op::LoadGlobal, idx);
                }
            }

            TypedExprKind::Binary(left, op, right) => {
                self.compile_expr(left)?;
                self.compile_expr(right)?;
                match op {
                    BinOp::Add => self.emit_op(Op::Add),
                    BinOp::Sub => self.emit_op(Op::Sub),
                    BinOp::Mul => self.emit_op(Op::Mul),
                    BinOp::Div => self.emit_op(Op::Div),
                    BinOp::Mod => self.emit_op(Op::Mod),
                    BinOp::Eq => self.emit_op(Op::Eq),
                    BinOp::NotEq => self.emit_op(Op::NotEq),
                    BinOp::Lt => self.emit_op(Op::Lt),
                    BinOp::Gt => self.emit_op(Op::Gt),
                    BinOp::LtEq => self.emit_op(Op::LtEq),
                    BinOp::GtEq => self.emit_op(Op::GtEq),
                    BinOp::And => self.emit_op(Op::And),
                    BinOp::Or => self.emit_op(Op::Or),
                }
            }

            TypedExprKind::Unary(op, operand) => {
                self.compile_expr(operand)?;
                match op {
                    UnaryOp::Neg => self.emit_op(Op::Neg),
                    UnaryOp::Not => self.emit_op(Op::Not),
                }
            }

            TypedExprKind::Call(callee, args) => {
                self.compile_expr(callee)?;
                for arg in args {
                    self.compile_expr(arg)?;
                }
                self.emit_op(Op::Call);
                self.emit_byte(args.len() as u8);
            }

            TypedExprKind::Field(obj, field) => {
                self.compile_expr(obj)?;
                let idx = self.module.add_string(field);
                self.emit_op_u16(Op::GetField, idx);
            }

            TypedExprKind::NamedArg(_name, val) => {
                // Named args outside of Builder context: just compile the value
                self.compile_expr(val)?;
            }

            TypedExprKind::Builder(call, body) => {
                // UI component builder → UiBegin / UiProp / children / UiEnd
                // Extract component name and properties from the call expression
                let (comp_name, args) = match &call.kind {
                    TypedExprKind::Ident(name) => (name.clone(), vec![]),
                    TypedExprKind::Call(callee, args) => {
                        let name = match &callee.kind {
                            TypedExprKind::Ident(n) => n.clone(),
                            _ => "Unknown".into(),
                        };
                        (name, args.clone())
                    }
                    _ => ("Unknown".into(), vec![]),
                };

                let comp_idx = self.module.add_string(&comp_name);
                self.emit_op_u16(Op::UiBegin, comp_idx);

                // Emit properties and events from call arguments
                for arg in &args {
                    match &arg.kind {
                        TypedExprKind::NamedArg(prop_name, val) => {
                            self.compile_expr(val)?;
                            let idx = self.module.add_string(prop_name);
                            if Self::is_event_name(prop_name) {
                                self.emit_op_u16(Op::UiEvent, idx);
                            } else {
                                self.emit_op_u16(Op::UiProp, idx);
                            }
                        }
                        _ => {
                            // Positional arg → treat as "text" property
                            self.compile_expr(arg)?;
                            let text_idx = self.module.add_string("text");
                            self.emit_op_u16(Op::UiProp, text_idx);
                        }
                    }
                }

                // Compile children (body statements)
                for stmt in body {
                    self.compile_stmt(stmt)?;
                }

                self.emit_op(Op::UiEnd);
                // VM's UiEnd already pushes Null for ExprStmt's Pop
            }

            TypedExprKind::Lambda(params, body) => {
                // Compile lambda as anonymous function + Closure
                // 1. Find captured locals from enclosing scope
                let enclosing_locals = self.locals.clone();
                let mut captures: Vec<(String, u16)> = Vec::new();
                let param_names: Vec<String> =
                    params.iter().map(|(name, _)| name.clone()).collect();
                Self::find_captures_in_lambda(body, &param_names, &enclosing_locals, &mut captures);

                // 2. Push captured values onto stack (in enclosing scope)
                for (_, slot) in &captures {
                    self.emit_op_u16(Op::LoadLocal, *slot);
                }

                // 3. Create anonymous function
                let name_idx = self.module.add_string("<lambda>");
                let saved_func = self.current_func.take();
                let saved_locals = std::mem::take(&mut self.locals);
                let saved_depth = self.scope_depth;
                let saved_slot = self.next_slot;

                self.begin_function(name_idx, params.len() as u8);

                // Register captured variables as leading locals followed by explicit params.
                for (cap_name, _) in &captures {
                    self.add_local(cap_name.clone());
                }
                for (param_name, _) in params {
                    self.add_local(param_name.clone());
                }

                // 4. Compile lambda body
                for stmt in body {
                    self.compile_stmt(stmt)?;
                }
                if !self.last_was_return() {
                    self.emit_op(Op::Null);
                    self.emit_op(Op::Return);
                }

                let func = self.end_function();
                let func_idx = self.module.add_function(func);

                // 5. Restore context
                self.current_func = saved_func;
                self.locals = saved_locals;
                self.scope_depth = saved_depth;
                self.next_slot = saved_slot;

                // 6. Emit Closure opcode (VM pops captured values from stack)
                self.emit_op_u16(Op::Closure, func_idx);
                self.emit_byte(captures.len() as u8);
            }

            TypedExprKind::Assign(target, value) => {
                self.compile_expr(value)?;
                match &target.kind {
                    TypedExprKind::Ident(name) => {
                        if let Some(slot) = self.resolve_local(name) {
                            self.emit_op_u16(Op::StoreLocal, slot);
                        } else {
                            let idx = self.module.add_string(name);
                            self.emit_op_u16(Op::StoreGlobal, idx);
                        }
                    }
                    TypedExprKind::Field(obj, field) => {
                        self.compile_expr(obj)?;
                        let idx = self.module.add_string(field);
                        self.emit_op_u16(Op::SetField, idx);
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    // ── Function management ──

    fn begin_function(&mut self, name_idx: u16, arity: u8) {
        self.current_func = Some(FuncChunk::new(name_idx, arity));
        self.locals.clear();
        self.scope_depth = 0;
        self.next_slot = 0;
    }

    fn end_function(&mut self) -> FuncChunk {
        let mut func = self.current_func.take().unwrap();
        func.locals = self.next_slot;
        func
    }

    // ── Scope management ──

    fn begin_scope(&mut self) {
        self.scope_depth += 1;
    }

    fn end_scope(&mut self) {
        self.scope_depth -= 1;
        while let Some(local) = self.locals.last() {
            if local.depth <= self.scope_depth {
                break;
            }
            self.locals.pop();
            self.emit_op(Op::Pop);
        }
    }

    fn add_local(&mut self, name: String) {
        let slot = self.next_slot;
        self.next_slot += 1;
        self.locals.push(Local {
            name,
            slot,
            depth: self.scope_depth,
        });
    }

    fn resolve_local(&self, name: &str) -> Option<u16> {
        for local in self.locals.iter().rev() {
            if local.name == name {
                return Some(local.slot);
            }
        }
        None
    }

    // ── Emission helpers ──

    fn emit_op(&mut self, op: Op) {
        if let Some(func) = &mut self.current_func {
            func.emit_op(op);
        }
    }

    fn emit_op_u16(&mut self, op: Op, operand: u16) {
        if let Some(func) = &mut self.current_func {
            func.emit_op_u16(op, operand);
        }
    }

    fn emit_byte(&mut self, byte: u8) {
        if let Some(func) = &mut self.current_func {
            func.emit(byte);
        }
    }

    fn emit_bytes(&mut self, bytes: &[u8]) {
        if let Some(func) = &mut self.current_func {
            for &b in bytes {
                func.emit(b);
            }
        }
    }

    fn emit_jump(&mut self, op: Op) -> usize {
        if let Some(func) = &mut self.current_func {
            func.emit_jump(op)
        } else {
            0
        }
    }

    fn patch_jump(&mut self, offset: usize) {
        if let Some(func) = &mut self.current_func {
            func.patch_jump(offset);
        }
    }

    fn emit_loop(&mut self, loop_start: usize) {
        if let Some(func) = &mut self.current_func {
            func.emit_op(Op::Loop);
            let back = func.offset() + 2 - loop_start;
            func.emit(back as u8);
            func.emit((back >> 8) as u8);
        }
    }

    fn current_offset(&self) -> usize {
        self.current_func.as_ref().map(|f| f.offset()).unwrap_or(0)
    }

    fn last_was_return(&self) -> bool {
        self.current_func
            .as_ref()
            .map_or(false, |f| f.code.last().copied() == Some(Op::Return as u8))
    }

    // ── UI leaf component helpers ──

    /// Check if a name is a known UI component.
    fn is_component_name(name: &str) -> bool {
        matches!(
            name,
            "AppBar"
                | "Avatar"
                | "BottomSheet"
                | "Button"
                | "Card"
                | "Column"
                | "Dialog"
                | "Divider"
                | "Grid"
                | "Icon"
                | "Image"
                | "NavigationBar"
                | "ProgressBar"
                | "Row"
                | "Scaffold"
                | "ScrollView"
                | "Slider"
                | "Spacer"
                | "Stack"
                | "Switch"
                | "TabBar"
                | "Text"
                | "TextField"
        )
    }

    /// Find captured variables in statements (locals from enclosing scope referenced in lambda body)
    fn find_captures_in_stmts(
        stmts: &[TypedStmt],
        enclosing: &[Local],
        captures: &mut Vec<(String, u16)>,
    ) {
        for stmt in stmts {
            match stmt {
                TypedStmt::Expr(e) => Self::find_captures_in_expr(e, enclosing, captures),
                TypedStmt::Return(Some(e)) => Self::find_captures_in_expr(e, enclosing, captures),
                TypedStmt::VarDecl { init: Some(e), .. } => {
                    Self::find_captures_in_expr(e, enclosing, captures)
                }
                TypedStmt::If {
                    cond,
                    then_b,
                    else_b,
                } => {
                    Self::find_captures_in_expr(cond, enclosing, captures);
                    Self::find_captures_in_stmts(then_b, enclosing, captures);
                    if let Some(eb) = else_b {
                        Self::find_captures_in_stmts(eb, enclosing, captures);
                    }
                }
                TypedStmt::While { cond, body } => {
                    Self::find_captures_in_expr(cond, enclosing, captures);
                    Self::find_captures_in_stmts(body, enclosing, captures);
                }
                _ => {}
            }
        }
    }

    /// Find captured variables in an expression
    fn find_captures_in_expr(
        expr: &TypedExpr,
        enclosing: &[Local],
        captures: &mut Vec<(String, u16)>,
    ) {
        match &expr.kind {
            TypedExprKind::Ident(name) => {
                if let Some(local) = enclosing.iter().find(|l| l.name == *name) {
                    if !captures.iter().any(|(n, _)| n == name) {
                        captures.push((name.clone(), local.slot));
                    }
                }
            }
            TypedExprKind::Call(callee, args) => {
                Self::find_captures_in_expr(callee, enclosing, captures);
                for a in args {
                    Self::find_captures_in_expr(a, enclosing, captures);
                }
            }
            TypedExprKind::Binary(l, _, r) => {
                Self::find_captures_in_expr(l, enclosing, captures);
                Self::find_captures_in_expr(r, enclosing, captures);
            }
            TypedExprKind::Unary(_, e) => Self::find_captures_in_expr(e, enclosing, captures),
            TypedExprKind::Field(obj, _) => Self::find_captures_in_expr(obj, enclosing, captures),
            TypedExprKind::Assign(l, r) => {
                Self::find_captures_in_expr(l, enclosing, captures);
                Self::find_captures_in_expr(r, enclosing, captures);
            }
            TypedExprKind::NamedArg(_, val) => {
                Self::find_captures_in_expr(val, enclosing, captures)
            }
            TypedExprKind::Lambda(params, body) => {
                let param_names: Vec<String> =
                    params.iter().map(|(name, _)| name.clone()).collect();
                Self::find_captures_in_lambda(body, &param_names, enclosing, captures);
            }
            TypedExprKind::Builder(call, body) => {
                Self::find_captures_in_expr(call, enclosing, captures);
                Self::find_captures_in_stmts(body, enclosing, captures);
            }
            _ => {}
        }
    }

    fn find_captures_in_lambda(
        body: &[TypedStmt],
        params: &[String],
        enclosing: &[Local],
        captures: &mut Vec<(String, u16)>,
    ) {
        let visible: Vec<Local> = enclosing
            .iter()
            .filter(|local| !params.iter().any(|param| param == &local.name))
            .cloned()
            .collect();
        Self::find_captures_in_stmts(body, &visible, captures);
    }

    /// Check if a name is an event handler (starts with "on" + uppercase)
    fn is_event_name(name: &str) -> bool {
        name.len() >= 3
            && name.starts_with("on")
            && name
                .chars()
                .nth(2)
                .map(|c| c.is_uppercase())
                .unwrap_or(false)
    }

    /// Extract UI leaf component info from an expression.
    /// Detects patterns like:
    ///   Text(label)                → ("Text", [label], [])
    ///   Text(label).fontSize(16)   → ("Text", [label], [("fontSize", [16])])
    ///   Spacer()                   → ("Spacer", [], [])
    ///   Icon("wifi")               → ("Icon", ["wifi"], [])
    fn extract_ui_leaf<'a>(
        expr: &'a TypedExpr,
    ) -> Option<(&'a str, &'a [TypedExpr], Vec<(&'a str, &'a [TypedExpr])>)> {
        match &expr.kind {
            TypedExprKind::Call(callee, args) => {
                match &callee.kind {
                    // Direct: Component(args)
                    TypedExprKind::Ident(name) if Self::is_component_name(name) => {
                        Some((name.as_str(), args.as_slice(), vec![]))
                    }
                    // Chain: something.method(args) where something is a UI leaf
                    TypedExprKind::Field(receiver, method_name) => {
                        if let Some((comp, ctor_args, mut mods)) = Self::extract_ui_leaf(receiver) {
                            mods.push((method_name.as_str(), args.as_slice()));
                            Some((comp, ctor_args, mods))
                        } else {
                            None
                        }
                    }
                    _ => None,
                }
            }
            // Bare identifier: Component
            TypedExprKind::Ident(name) if Self::is_component_name(name) => {
                Some((name.as_str(), &[], vec![]))
            }
            _ => None,
        }
    }

    /// Extract Builder.onEvent(lambda) pattern: returns (builder_call, builder_body, [(event_name, event_arg)])
    fn extract_builder_events<'a>(
        expr: &'a TypedExpr,
    ) -> Option<(
        &'a TypedExpr,
        &'a [TypedStmt],
        Vec<(&'a str, &'a TypedExpr)>,
    )> {
        // Pattern: Call(Field(Builder(call, body), event_name), [lambda])
        // Or chained: Call(Field(Call(Field(Builder(call, body), ev1), [lam1]), ev2), [lam2])
        if let TypedExprKind::Call(callee, args) = &expr.kind {
            if args.len() == 1 {
                if let TypedExprKind::Field(inner, method_name) = &callee.kind {
                    if Self::is_event_name(method_name) {
                        // Check if inner is a Builder directly
                        if let TypedExprKind::Builder(call, body) = &inner.kind {
                            return Some((call, body, vec![(method_name.as_str(), &args[0])]));
                        }
                        // Check if inner is another Builder.onEvent chain
                        if let Some((call, body, mut events)) = Self::extract_builder_events(inner)
                        {
                            events.push((method_name.as_str(), &args[0]));
                            return Some((call, body, events));
                        }
                    }
                }
            }
        }
        None
    }

    /// Compile a Builder with event handlers applied before UiEnd
    fn compile_builder_with_events(
        &mut self,
        call: &TypedExpr,
        body: &[TypedStmt],
        events: &[(&str, &TypedExpr)],
    ) -> Result<(), String> {
        // Extract component name and args from the call expression
        let (comp_name, args) = match &call.kind {
            TypedExprKind::Ident(name) => (name.clone(), vec![]),
            TypedExprKind::Call(callee, args) => {
                let name = match &callee.kind {
                    TypedExprKind::Ident(n) => n.clone(),
                    _ => "Unknown".into(),
                };
                (name, args.clone())
            }
            _ => ("Unknown".into(), vec![]),
        };

        let comp_idx = self.module.add_string(&comp_name);
        self.emit_op_u16(Op::UiBegin, comp_idx);

        // Emit properties and events from call arguments
        for arg in &args {
            match &arg.kind {
                TypedExprKind::NamedArg(prop_name, val) => {
                    self.compile_expr(val)?;
                    let idx = self.module.add_string(prop_name);
                    if Self::is_event_name(prop_name) {
                        self.emit_op_u16(Op::UiEvent, idx);
                    } else {
                        self.emit_op_u16(Op::UiProp, idx);
                    }
                }
                _ => {
                    self.compile_expr(arg)?;
                    let text_idx = self.module.add_string("text");
                    self.emit_op_u16(Op::UiProp, text_idx);
                }
            }
        }

        // Compile children (body statements)
        for stmt in body {
            self.compile_stmt(stmt)?;
        }

        // Emit event handlers BEFORE UiEnd
        for (event_name, handler) in events {
            self.compile_expr(handler)?;
            let idx = self.module.add_string(event_name);
            self.emit_op_u16(Op::UiEvent, idx);
        }

        self.emit_op(Op::UiEnd);
        Ok(())
    }

    /// Compile a leaf UI component as UiBegin / UiProp / UiEnd
    fn compile_ui_leaf(
        &mut self,
        comp_name: &str,
        ctor_args: &[TypedExpr],
        modifiers: &[(&str, &[TypedExpr])],
    ) -> Result<(), String> {
        let comp_idx = self.module.add_string(comp_name);
        self.emit_op_u16(Op::UiBegin, comp_idx);

        // Constructor arguments as properties or events
        for arg in ctor_args {
            match &arg.kind {
                TypedExprKind::NamedArg(prop_name, val) => {
                    self.compile_expr(val)?;
                    let idx = self.module.add_string(prop_name);
                    if Self::is_event_name(prop_name) {
                        self.emit_op_u16(Op::UiEvent, idx);
                    } else {
                        self.emit_op_u16(Op::UiProp, idx);
                    }
                }
                _ => {
                    // Positional arg → "text" property
                    self.compile_expr(arg)?;
                    let text_idx = self.module.add_string("text");
                    self.emit_op_u16(Op::UiProp, text_idx);
                }
            }
        }

        // Modifiers as properties or events
        for (mod_name, mod_args) in modifiers {
            if !mod_args.is_empty() {
                self.compile_expr(&mod_args[0])?;
                let idx = self.module.add_string(mod_name);
                if Self::is_event_name(mod_name) {
                    self.emit_op_u16(Op::UiEvent, idx);
                } else {
                    self.emit_op_u16(Op::UiProp, idx);
                }
            }
        }

        self.emit_op(Op::UiEnd);
        // VM's UiEnd pushes Null for the Pop in compile_stmt
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer, parser, typechecker};
    use lumi_bytecode::chunk::Constant;

    #[test]
    fn namespace_calls_do_not_compile_as_ui_components() {
        let source = r#"
            fun demo(): Void {
                Log.info("ok")
            }
        "#;
        let tokens = lexer::tokenize(source).expect("tokenize");
        let ast = parser::parse(&tokens).expect("parse");
        let typed = typechecker::check(&ast).expect("typecheck");
        let module = compile(&typed).expect("compile");

        let demo = module
            .functions
            .iter()
            .find(|func| matches!(module.constants.get(func.name_idx as usize), Some(Constant::Str(name)) if &**name == "demo"))
            .expect("demo function");

        assert!(demo.code.contains(&(Op::Call as u8)));
        assert!(!demo.code.contains(&(Op::UiBegin as u8)));
        assert!(!demo.code.contains(&(Op::UiProp as u8)));
    }

    #[test]
    fn list_literals_compile_to_new_list() {
        let source = r#"
            fun demo(): Void {
                let values = ["one", "two"]
            }
        "#;
        let tokens = lexer::tokenize(source).expect("tokenize");
        let ast = parser::parse(&tokens).expect("parse");
        let typed = typechecker::check(&ast).expect("typecheck");
        let module = compile(&typed).expect("compile");

        let demo = module
            .functions
            .iter()
            .find(|func| {
                matches!(
                    module.constants.get(func.name_idx as usize),
                    Some(Constant::Str(name)) if &**name == "demo"
                )
            })
            .expect("demo function");

        assert!(demo.code.contains(&(Op::NewList as u8)));
        assert!(!demo.code.windows(2).any(|window| window[0] == Op::Null as u8 && window[1] == Op::Add as u8));
    }

    #[test]
    fn explicit_lambda_params_compile_to_locals() {
        let source = r#"
            fun demo(): Void {
                let handler = { value => value }
            }
        "#;
        let tokens = lexer::tokenize(source).expect("tokenize");
        let ast = parser::parse(&tokens).expect("parse");
        let typed = typechecker::check(&ast).expect("typecheck");
        let module = compile(&typed).expect("compile");

        let lambda = module
            .functions
            .iter()
            .find(|func| {
                matches!(
                    module.constants.get(func.name_idx as usize),
                    Some(Constant::Str(name)) if &**name == "<lambda>"
                )
            })
            .expect("lambda function");

        assert!(lambda.code.contains(&(Op::LoadLocal as u8)));
        assert!(!lambda.code.contains(&(Op::LoadGlobal as u8)));
    }

    #[test]
    fn implicit_it_binds_as_lambda_local() {
        let source = r#"
            fun demo(): Void {
                let handler = { it }
            }
        "#;
        let tokens = lexer::tokenize(source).expect("tokenize");
        let ast = parser::parse(&tokens).expect("parse");
        let typed = typechecker::check(&ast).expect("typecheck");
        let module = compile(&typed).expect("compile");

        let lambda = module
            .functions
            .iter()
            .find(|func| {
                matches!(
                    module.constants.get(func.name_idx as usize),
                    Some(Constant::Str(name)) if &**name == "<lambda>"
                )
            })
            .expect("lambda function");

        assert!(lambda.code.contains(&(Op::LoadLocal as u8)));
        assert!(!lambda.code.contains(&(Op::LoadGlobal as u8)));
    }
}
