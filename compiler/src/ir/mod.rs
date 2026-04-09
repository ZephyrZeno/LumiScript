//! IR (Intermediate Representation) / 中间表示
//!
//! Lowers typed AST into a flat, SSA-like IR suitable for code generation.

#![allow(dead_code)]

use crate::parser::UnaryOp;
use crate::typechecker::*;

#[derive(Debug, Clone)]
pub enum IrType {
    I64,
    F64,
    Bool,
    Ptr,
    Void,
}

#[derive(Debug, Clone, Copy)]
pub struct VReg(pub u32);

#[derive(Debug, Clone)]
pub enum IrInst {
    ConstI64(VReg, i64),
    ConstF64(VReg, f64),
    ConstBool(VReg, bool),
    ConstNull(VReg),
    Add(VReg, VReg, VReg),
    Sub(VReg, VReg, VReg),
    Mul(VReg, VReg, VReg),
    Div(VReg, VReg, VReg),
    Mod(VReg, VReg, VReg),
    Neg(VReg, VReg),
    Not(VReg, VReg),
    CmpEq(VReg, VReg, VReg),
    CmpLt(VReg, VReg, VReg),
    CmpGt(VReg, VReg, VReg),
    And(VReg, VReg, VReg),
    Or(VReg, VReg, VReg),
    Load(VReg, String),
    Store(String, VReg),
    Call(VReg, String, Vec<VReg>),
    FieldGet(VReg, VReg, String),
    FieldSet(VReg, String, VReg),
    Br(usize),
    BrIf(VReg, usize, usize),
    Ret(Option<VReg>),
    Nop,
}

#[derive(Debug)]
pub struct IrBlock {
    pub label: usize,
    pub insts: Vec<IrInst>,
}

#[derive(Debug)]
pub struct IrFunc {
    pub name: String,
    pub params: Vec<(String, IrType)>,
    pub ret_ty: IrType,
    pub blocks: Vec<IrBlock>,
}

#[derive(Debug)]
pub struct IrModule {
    pub functions: Vec<IrFunc>,
}

impl IrModule {
    pub fn dump(&self) -> String {
        let mut s = String::new();
        for f in &self.functions {
            s.push_str(&format!("fn {}(", f.name));
            for (i, (n, t)) in f.params.iter().enumerate() {
                if i > 0 {
                    s.push_str(", ");
                }
                s.push_str(&format!("{}: {:?}", n, t));
            }
            s.push_str(&format!(") -> {:?} {{\n", f.ret_ty));
            for blk in &f.blocks {
                s.push_str(&format!("  bb{}:\n", blk.label));
                for inst in &blk.insts {
                    s.push_str(&format!("    {:?}\n", inst));
                }
            }
            s.push_str("}\n\n");
        }
        s
    }
}

struct Lowerer {
    next_reg: u32,
    next_block: usize,
}

impl Lowerer {
    fn new() -> Self {
        Self {
            next_reg: 0,
            next_block: 0,
        }
    }
    fn vreg(&mut self) -> VReg {
        let r = VReg(self.next_reg);
        self.next_reg += 1;
        r
    }
    fn block_id(&mut self) -> usize {
        let b = self.next_block;
        self.next_block += 1;
        b
    }

    fn lower_type(&self, ty: &ResolvedType) -> IrType {
        match ty {
            ResolvedType::Int => IrType::I64,
            ResolvedType::Float => IrType::F64,
            ResolvedType::Bool => IrType::Bool,
            ResolvedType::Void | ResolvedType::Null => IrType::Void,
            _ => IrType::Ptr,
        }
    }

    fn lower_func(
        &mut self,
        name: &str,
        params: &[(String, ResolvedType)],
        ret: &ResolvedType,
        body: &[TypedStmt],
    ) -> IrFunc {
        let ir_params: Vec<_> = params
            .iter()
            .map(|(n, t)| (n.clone(), self.lower_type(t)))
            .collect();
        let ret_ty = self.lower_type(ret);
        let entry = self.block_id();
        let mut insts = vec![];
        for stmt in body {
            self.lower_stmt(stmt, &mut insts);
        }
        if insts.is_empty() || !matches!(insts.last(), Some(IrInst::Ret(_))) {
            insts.push(IrInst::Ret(None));
        }
        IrFunc {
            name: name.to_string(),
            params: ir_params,
            ret_ty,
            blocks: vec![IrBlock {
                label: entry,
                insts,
            }],
        }
    }

    fn lower_stmt(&mut self, stmt: &TypedStmt, insts: &mut Vec<IrInst>) {
        match stmt {
            TypedStmt::Expr(e) => {
                self.lower_expr(e, insts);
            }
            TypedStmt::Return(e) => {
                let r = e.as_ref().map(|e| self.lower_expr(e, insts));
                insts.push(IrInst::Ret(r));
            }
            TypedStmt::VarDecl { name, init, .. } => {
                if let Some(e) = init {
                    let r = self.lower_expr(e, insts);
                    insts.push(IrInst::Store(name.clone(), r));
                }
            }
            TypedStmt::If {
                cond,
                then_b,
                else_b,
            } => {
                let _cond_reg = self.lower_expr(cond, insts);
                // Simplified: inline both branches
                for s in then_b {
                    self.lower_stmt(s, insts);
                }
                if let Some(eb) = else_b {
                    for s in eb {
                        self.lower_stmt(s, insts);
                    }
                }
            }
            TypedStmt::For { body, .. } | TypedStmt::While { body, .. } => {
                for s in body {
                    self.lower_stmt(s, insts);
                }
            }
        }
    }

    fn lower_expr(&mut self, expr: &TypedExpr, insts: &mut Vec<IrInst>) -> VReg {
        match &expr.kind {
            TypedExprKind::IntLit(n) => {
                let r = self.vreg();
                insts.push(IrInst::ConstI64(r, *n));
                r
            }
            TypedExprKind::FloatLit(n) => {
                let r = self.vreg();
                insts.push(IrInst::ConstF64(r, *n));
                r
            }
            TypedExprKind::StringLit(_) => {
                let r = self.vreg();
                insts.push(IrInst::ConstNull(r));
                r
            }
            TypedExprKind::BoolLit(b) => {
                let r = self.vreg();
                insts.push(IrInst::ConstBool(r, *b));
                r
            }
            TypedExprKind::Null => {
                let r = self.vreg();
                insts.push(IrInst::ConstNull(r));
                r
            }
            TypedExprKind::ListLit(items) => {
                for item in items {
                    let _ = self.lower_expr(item, insts);
                }
                let r = self.vreg();
                insts.push(IrInst::ConstNull(r));
                r
            }
            TypedExprKind::Ident(name) => {
                let r = self.vreg();
                insts.push(IrInst::Load(r, name.clone()));
                r
            }
            TypedExprKind::Binary(l, op, r) => {
                let lr = self.lower_expr(l, insts);
                let rr = self.lower_expr(r, insts);
                let res = self.vreg();
                use crate::parser::ast::BinOp::*;
                let inst = match op {
                    Add => IrInst::Add(res, lr, rr),
                    Sub => IrInst::Sub(res, lr, rr),
                    Mul => IrInst::Mul(res, lr, rr),
                    Div => IrInst::Div(res, lr, rr),
                    Mod => IrInst::Mod(res, lr, rr),
                    Eq | NotEq => IrInst::CmpEq(res, lr, rr),
                    Lt | LtEq => IrInst::CmpLt(res, lr, rr),
                    Gt | GtEq => IrInst::CmpGt(res, lr, rr),
                    And => IrInst::And(res, lr, rr),
                    Or => IrInst::Or(res, lr, rr),
                };
                insts.push(inst);
                res
            }
            TypedExprKind::Unary(op, e) => {
                let er = self.lower_expr(e, insts);
                let res = self.vreg();
                match op {
                    UnaryOp::Neg => insts.push(IrInst::Neg(res, er)),
                    UnaryOp::Not => insts.push(IrInst::Not(res, er)),
                }
                res
            }
            TypedExprKind::Call(callee, args) => {
                let fname = match &callee.kind {
                    TypedExprKind::Ident(n) => n.clone(),
                    _ => "<indirect>".into(),
                };
                let arg_regs: Vec<_> = args.iter().map(|a| self.lower_expr(a, insts)).collect();
                let res = self.vreg();
                insts.push(IrInst::Call(res, fname, arg_regs));
                res
            }
            TypedExprKind::Field(obj, field) => {
                let or = self.lower_expr(obj, insts);
                let res = self.vreg();
                insts.push(IrInst::FieldGet(res, or, field.clone()));
                res
            }
            TypedExprKind::Assign(l, r) => {
                let rr = self.lower_expr(r, insts);
                if let TypedExprKind::Ident(name) = &l.kind {
                    insts.push(IrInst::Store(name.clone(), rr));
                }
                rr
            }
            TypedExprKind::Builder(call, _body) => {
                // UI builders are handled by bytecode path, not native IR
                self.lower_expr(call, insts)
            }
            TypedExprKind::NamedArg(_name, val) => self.lower_expr(val, insts),
            TypedExprKind::Lambda(_, _body) => {
                // Lambdas are handled by bytecode path
                let r = self.vreg();
                insts.push(IrInst::ConstNull(r));
                r
            }
        }
    }
}

pub fn lower(program: &TypedProgram) -> Result<IrModule, String> {
    let mut lowerer = Lowerer::new();
    let mut functions = vec![];
    for decl in &program.decls {
        match decl {
            TypedDecl::Function {
                name,
                params,
                ret,
                body,
            } => {
                functions.push(lowerer.lower_func(name, params, ret, body));
            }
            _ => {}
        }
    }
    Ok(IrModule { functions })
}
