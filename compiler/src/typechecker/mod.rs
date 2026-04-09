//! Type Checker / 类型检查器
//!
//! Performs type inference, null-safety checks, and semantic analysis.
//! 执行类型推断、空安全检查和语义分析。

use crate::parser::ast::*;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedType {
    Int,
    Float,
    Bool,
    String,
    Void,
    Null,
    Nullable(Box<ResolvedType>),
    List(Box<ResolvedType>),
    Map(Box<ResolvedType>, Box<ResolvedType>),
    Func(Vec<ResolvedType>, Box<ResolvedType>),
    Class(String),
    Unknown,
}

#[derive(Debug)]
pub struct TypedProgram {
    pub decls: Vec<TypedDecl>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum TypedDecl {
    Function {
        name: String,
        params: Vec<(String, ResolvedType)>,
        ret: ResolvedType,
        body: Vec<TypedStmt>,
    },
    Class {
        name: String,
        fields: Vec<(String, ResolvedType)>,
        methods: Vec<TypedDecl>,
    },
    Variable {
        name: String,
        ty: ResolvedType,
        init: Option<TypedExpr>,
    },
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum TypedStmt {
    Expr(TypedExpr),
    Return(Option<TypedExpr>),
    If {
        cond: TypedExpr,
        then_b: Vec<TypedStmt>,
        else_b: Option<Vec<TypedStmt>>,
    },
    For {
        var: String,
        var_ty: ResolvedType,
        iter: TypedExpr,
        body: Vec<TypedStmt>,
    },
    While {
        cond: TypedExpr,
        body: Vec<TypedStmt>,
    },
    VarDecl {
        name: String,
        ty: ResolvedType,
        init: Option<TypedExpr>,
        mutable: bool,
    },
}

#[derive(Debug, Clone)]
pub struct TypedExpr {
    pub kind: TypedExprKind,
    pub ty: ResolvedType,
}

#[derive(Debug, Clone)]
pub enum TypedExprKind {
    IntLit(i64),
    FloatLit(f64),
    StringLit(String),
    BoolLit(bool),
    Null,
    ListLit(Vec<TypedExpr>),
    Ident(String),
    Binary(Box<TypedExpr>, BinOp, Box<TypedExpr>),
    Unary(UnaryOp, Box<TypedExpr>),
    Call(Box<TypedExpr>, Vec<TypedExpr>),
    Field(Box<TypedExpr>, String),
    Assign(Box<TypedExpr>, Box<TypedExpr>),
    /// UI builder: component call + child body (compiled to UiBegin/UiEnd)
    Builder(Box<TypedExpr>, Vec<TypedStmt>),
    /// Named argument in UI builder call: name = value
    NamedArg(String, Box<TypedExpr>),
    /// Lambda / closure: compiled as anonymous function
    Lambda(Vec<(String, ResolvedType)>, Vec<TypedStmt>),
}

#[derive(Clone)]
struct Scope {
    vars: HashMap<String, ResolvedType>,
    parent: Option<Box<Scope>>,
}

impl Scope {
    fn new() -> Self {
        Self {
            vars: HashMap::new(),
            parent: None,
        }
    }
    #[allow(dead_code)]
    fn child(parent: Self) -> Self {
        Self {
            vars: HashMap::new(),
            parent: Some(Box::new(parent)),
        }
    }
    fn lookup(&self, name: &str) -> Option<&ResolvedType> {
        self.vars
            .get(name)
            .or_else(|| self.parent.as_ref().and_then(|p| p.lookup(name)))
    }
    fn define(&mut self, name: String, ty: ResolvedType) {
        self.vars.insert(name, ty);
    }
}

pub fn check(program: &Program) -> Result<TypedProgram, String> {
    let mut checker = TypeChecker {
        scope: Scope::new(),
        errors: vec![],
    };
    let decls = checker.check_program(program)?;
    if !checker.errors.is_empty() {
        return Err(checker.errors.join("\n"));
    }
    Ok(TypedProgram { decls })
}

struct TypeChecker {
    scope: Scope,
    errors: Vec<String>,
}

impl TypeChecker {
    fn check_program(&mut self, program: &Program) -> Result<Vec<TypedDecl>, String> {
        let mut decls = vec![];
        for d in &program.decls {
            match d {
                Stmt::FunDecl {
                    name,
                    params,
                    ret_ty,
                    body,
                    ..
                } => {
                    let ret = self.resolve_type(ret_ty);
                    let typed_params: Vec<_> = params
                        .iter()
                        .map(|p| (p.name.clone(), self.resolve_type(&p.ty)))
                        .collect();
                    for (n, t) in &typed_params {
                        self.scope.define(n.clone(), t.clone());
                    }
                    let typed_body = self.check_stmts(body)?;
                    decls.push(TypedDecl::Function {
                        name: name.clone(),
                        params: typed_params,
                        ret,
                        body: typed_body,
                    });
                }
                Stmt::ClassDecl {
                    name,
                    fields,
                    methods,
                    ..
                } => {
                    // Emit class-level variables as top-level globals (with init expressions)
                    // so <script> will initialize them at runtime
                    let mut typed_fields = Vec::new();
                    for f in fields {
                        if let Stmt::VarDecl {
                            name: vname,
                            ty,
                            init,
                            mutable: _,
                            ..
                        } = f
                        {
                            let resolved = ty
                                .as_ref()
                                .map(|t| self.resolve_type(t))
                                .unwrap_or(ResolvedType::Unknown);
                            self.scope.define(vname.clone(), resolved.clone());
                            let typed_init =
                                init.as_ref().map(|e| self.check_expr(e)).transpose()?;
                            // Emit as top-level Variable so bytecode compiler generates StoreGlobal
                            decls.push(TypedDecl::Variable {
                                name: vname.clone(),
                                ty: resolved.clone(),
                                init: typed_init,
                            });
                            typed_fields.push((vname.clone(), resolved));
                        }
                    }
                    let typed_methods = self.check_program(&Program {
                        imports: vec![],
                        decls: methods.clone(),
                    })?;
                    decls.push(TypedDecl::Class {
                        name: name.clone(),
                        fields: typed_fields,
                        methods: typed_methods,
                    });
                }
                Stmt::VarDecl {
                    name,
                    ty,
                    init,
                    mutable: _,
                    ..
                } => {
                    let resolved = ty
                        .as_ref()
                        .map(|t| self.resolve_type(t))
                        .unwrap_or(ResolvedType::Unknown);
                    self.scope.define(name.clone(), resolved.clone());
                    let typed_init = init.as_ref().map(|e| self.check_expr(e)).transpose()?;
                    decls.push(TypedDecl::Variable {
                        name: name.clone(),
                        ty: resolved,
                        init: typed_init,
                    });
                }
                Stmt::ViewBlock(body) => {
                    /* Convert view { ... } block to a view() method */
                    let typed_body = self.check_stmts(body)?;
                    decls.push(TypedDecl::Function {
                        name: "view".into(),
                        params: vec![],
                        ret: ResolvedType::Void,
                        body: typed_body,
                    });
                }
                _ => { /* TODO: other declarations */ }
            }
        }
        Ok(decls)
    }

    fn check_stmts(&mut self, stmts: &[Stmt]) -> Result<Vec<TypedStmt>, String> {
        stmts.iter().map(|s| self.check_stmt(s)).collect()
    }

    fn check_stmt(&mut self, stmt: &Stmt) -> Result<TypedStmt, String> {
        match stmt {
            Stmt::ExprStmt(e) => Ok(TypedStmt::Expr(self.check_expr(e)?)),
            Stmt::Return(e) => Ok(TypedStmt::Return(
                e.as_ref().map(|e| self.check_expr(e)).transpose()?,
            )),
            Stmt::VarDecl {
                name,
                ty,
                init,
                mutable,
                ..
            } => {
                let resolved = ty
                    .as_ref()
                    .map(|t| self.resolve_type(t))
                    .unwrap_or(ResolvedType::Unknown);
                self.scope.define(name.clone(), resolved.clone());
                let typed_init = init.as_ref().map(|e| self.check_expr(e)).transpose()?;
                Ok(TypedStmt::VarDecl {
                    name: name.clone(),
                    ty: resolved,
                    init: typed_init,
                    mutable: *mutable,
                })
            }
            Stmt::If {
                cond,
                then_b,
                else_b,
            } => {
                let c = self.check_expr(cond)?;
                let t = self.check_stmts(then_b)?;
                let e = else_b.as_ref().map(|b| self.check_stmts(b)).transpose()?;
                Ok(TypedStmt::If {
                    cond: c,
                    then_b: t,
                    else_b: e,
                })
            }
            Stmt::For { var, iter, body } => {
                let it = self.check_expr(iter)?;
                let var_ty = ResolvedType::Unknown; // TODO: infer from iterator
                self.scope.define(var.clone(), var_ty.clone());
                let b = self.check_stmts(body)?;
                Ok(TypedStmt::For {
                    var: var.clone(),
                    var_ty,
                    iter: it,
                    body: b,
                })
            }
            Stmt::While { cond, body } => {
                let c = self.check_expr(cond)?;
                let b = self.check_stmts(body)?;
                Ok(TypedStmt::While { cond: c, body: b })
            }
            _ => Err(format!("unhandled statement in type checker: {:?}", stmt)),
        }
    }

    fn check_expr(&mut self, expr: &Expr) -> Result<TypedExpr, String> {
        match expr {
            Expr::IntLit(n) => Ok(TypedExpr {
                kind: TypedExprKind::IntLit(*n),
                ty: ResolvedType::Int,
            }),
            Expr::FloatLit(n) => Ok(TypedExpr {
                kind: TypedExprKind::FloatLit(*n),
                ty: ResolvedType::Float,
            }),
            Expr::StringLit(s) => Ok(TypedExpr {
                kind: TypedExprKind::StringLit(s.clone()),
                ty: ResolvedType::String,
            }),
            Expr::BoolLit(b) => Ok(TypedExpr {
                kind: TypedExprKind::BoolLit(*b),
                ty: ResolvedType::Bool,
            }),
            Expr::NullLit => Ok(TypedExpr {
                kind: TypedExprKind::Null,
                ty: ResolvedType::Null,
            }),
            Expr::ListLit(items) => {
                let typed_items: Vec<_> = items
                    .iter()
                    .map(|item| self.check_expr(item))
                    .collect::<Result<_, _>>()?;
                let element_ty = typed_items
                    .first()
                    .map(|item| item.ty.clone())
                    .unwrap_or(ResolvedType::Unknown);
                let homogeneous = typed_items
                    .iter()
                    .all(|item| item.ty == element_ty || item.ty == ResolvedType::Unknown);
                Ok(TypedExpr {
                    kind: TypedExprKind::ListLit(typed_items),
                    ty: ResolvedType::List(Box::new(if homogeneous {
                        element_ty
                    } else {
                        ResolvedType::Unknown
                    })),
                })
            }
            Expr::Ident(name) => {
                let ty = self
                    .scope
                    .lookup(name)
                    .cloned()
                    .unwrap_or(ResolvedType::Unknown);
                Ok(TypedExpr {
                    kind: TypedExprKind::Ident(name.clone()),
                    ty,
                })
            }
            Expr::Binary(l, op, r) => {
                let tl = self.check_expr(l)?;
                let tr = self.check_expr(r)?;
                let ty = self.binary_result_type(&tl.ty, *op, &tr.ty);
                Ok(TypedExpr {
                    kind: TypedExprKind::Binary(Box::new(tl), *op, Box::new(tr)),
                    ty,
                })
            }
            Expr::Unary(op, e) => {
                let te = self.check_expr(e)?;
                let ty = te.ty.clone();
                Ok(TypedExpr {
                    kind: TypedExprKind::Unary(*op, Box::new(te)),
                    ty,
                })
            }
            Expr::Call(callee, args) => {
                let tc = self.check_expr(callee)?;
                let ta: Vec<_> = args
                    .iter()
                    .map(|a| self.check_expr(a))
                    .collect::<Result<_, _>>()?;
                let ret_ty = if let ResolvedType::Func(_, ret) = &tc.ty {
                    *ret.clone()
                } else {
                    ResolvedType::Unknown
                };
                Ok(TypedExpr {
                    kind: TypedExprKind::Call(Box::new(tc), ta),
                    ty: ret_ty,
                })
            }
            Expr::Field(obj, field) => {
                let to = self.check_expr(obj)?;
                Ok(TypedExpr {
                    kind: TypedExprKind::Field(Box::new(to), field.clone()),
                    ty: ResolvedType::Unknown,
                })
            }
            Expr::Assign(l, r) => {
                let tl = self.check_expr(l)?;
                let tr = self.check_expr(r)?;
                Ok(TypedExpr {
                    kind: TypedExprKind::Assign(Box::new(tl), Box::new(tr)),
                    ty: ResolvedType::Void,
                })
            }
            Expr::CompoundAssign(l, _op, r) => {
                let tl = self.check_expr(l)?;
                let tr = self.check_expr(r)?;
                Ok(TypedExpr {
                    kind: TypedExprKind::Assign(Box::new(tl), Box::new(tr)),
                    ty: ResolvedType::Void,
                })
            }
            Expr::NamedArg(name, val) => {
                let tv = self.check_expr(val)?;
                let ty = tv.ty.clone();
                Ok(TypedExpr {
                    kind: TypedExprKind::NamedArg(name.clone(), Box::new(tv)),
                    ty,
                })
            }
            Expr::IfExpr {
                cond,
                then_expr,
                else_expr,
            } => {
                let _c = self.check_expr(cond)?;
                let t = self.check_expr(then_expr)?;
                let _ty = t.ty.clone();
                let _ = else_expr.as_ref().map(|e| self.check_expr(e)).transpose()?;
                Ok(t)
            }
            Expr::Builder(call, body) => {
                let tc = self.check_expr(call)?;
                let tb = self.check_stmts(body)?;
                Ok(TypedExpr {
                    kind: TypedExprKind::Builder(Box::new(tc), tb),
                    ty: ResolvedType::Void,
                })
            }
            Expr::This => Ok(TypedExpr {
                kind: TypedExprKind::Ident("this".into()),
                ty: ResolvedType::Unknown,
            }),
            Expr::Index(obj, _idx) => {
                let _obj_ty = self.check_expr(obj)?;
                Ok(TypedExpr {
                    kind: TypedExprKind::Null,
                    ty: ResolvedType::Unknown,
                })
            }
            Expr::NullCoalesce(l, r) => {
                let tl = self.check_expr(l)?;
                let _ = self.check_expr(r)?;
                Ok(tl)
            }
            Expr::Await(e) => self.check_expr(e),
            Expr::Lambda(params, body) => {
                let saved_scope = self.scope.clone();
                let typed_params = self.lambda_params(params, body);
                for (name, ty) in &typed_params {
                    self.scope.define(name.clone(), ty.clone());
                }
                let body_stmts = self.check_stmts(body)?;
                self.scope = saved_scope;
                Ok(TypedExpr {
                    kind: TypedExprKind::Lambda(typed_params.clone(), body_stmts),
                    ty: ResolvedType::Func(
                        typed_params.into_iter().map(|(_, ty)| ty).collect(),
                        Box::new(ResolvedType::Void),
                    ),
                })
            }
        }
    }

    fn resolve_type(&self, ty: &Type) -> ResolvedType {
        match ty {
            Type::Int => ResolvedType::Int,
            Type::Float => ResolvedType::Float,
            Type::Bool => ResolvedType::Bool,
            Type::StringTy => ResolvedType::String,
            Type::Void => ResolvedType::Void,
            Type::Nullable(inner) => ResolvedType::Nullable(Box::new(self.resolve_type(inner))),
            Type::List(inner) => ResolvedType::List(Box::new(self.resolve_type(inner))),
            Type::Named(n) => ResolvedType::Class(n.clone()),
            Type::Map(k, v) => ResolvedType::Map(
                Box::new(self.resolve_type(k)),
                Box::new(self.resolve_type(v)),
            ),
            Type::Generic(n, _) => ResolvedType::Class(n.clone()),
        }
    }

    fn binary_result_type(&self, l: &ResolvedType, op: BinOp, r: &ResolvedType) -> ResolvedType {
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                if matches!(l, ResolvedType::Float) || matches!(r, ResolvedType::Float) {
                    ResolvedType::Float
                } else if matches!(l, ResolvedType::Int) && matches!(r, ResolvedType::Int) {
                    ResolvedType::Int
                } else if matches!(l, ResolvedType::String) && matches!(op, BinOp::Add) {
                    ResolvedType::String
                } else if matches!(op, BinOp::Add)
                    && matches!(l, ResolvedType::List(_))
                    && matches!(r, ResolvedType::List(_))
                {
                    l.clone()
                } else {
                    ResolvedType::Unknown
                }
            }
            BinOp::Eq
            | BinOp::NotEq
            | BinOp::Lt
            | BinOp::Gt
            | BinOp::LtEq
            | BinOp::GtEq
            | BinOp::And
            | BinOp::Or => ResolvedType::Bool,
        }
    }

    fn lambda_params(&self, params: &[Param], body: &[Stmt]) -> Vec<(String, ResolvedType)> {
        let mut typed_params: Vec<_> = params
            .iter()
            .map(|param| {
                let ty = if matches!(param.ty, Type::Void) {
                    ResolvedType::Unknown
                } else {
                    self.resolve_type(&param.ty)
                };
                (param.name.clone(), ty)
            })
            .collect();

        if typed_params.is_empty() && Self::stmts_reference_ident(body, "it") {
            typed_params.push(("it".into(), ResolvedType::Unknown));
        }

        typed_params
    }

    fn stmts_reference_ident(stmts: &[Stmt], ident: &str) -> bool {
        stmts.iter().any(|stmt| Self::stmt_references_ident(stmt, ident))
    }

    fn stmt_references_ident(stmt: &Stmt, ident: &str) -> bool {
        match stmt {
            Stmt::VarDecl { init, body, .. } => {
                init.as_ref()
                    .map(|expr| Self::expr_references_ident(expr, ident))
                    .unwrap_or(false)
                    || body
                        .as_ref()
                        .map(|stmts| Self::stmts_reference_ident(stmts, ident))
                        .unwrap_or(false)
            }
            Stmt::Return(Some(expr)) | Stmt::ExprStmt(expr) => Self::expr_references_ident(expr, ident),
            Stmt::If {
                cond,
                then_b,
                else_b,
            } => {
                Self::expr_references_ident(cond, ident)
                    || Self::stmts_reference_ident(then_b, ident)
                    || else_b
                        .as_ref()
                        .map(|stmts| Self::stmts_reference_ident(stmts, ident))
                        .unwrap_or(false)
            }
            Stmt::For { iter, body, .. } => {
                Self::expr_references_ident(iter, ident)
                    || Self::stmts_reference_ident(body, ident)
            }
            Stmt::While { cond, body } => {
                Self::expr_references_ident(cond, ident)
                    || Self::stmts_reference_ident(body, ident)
            }
            Stmt::Block(stmts) | Stmt::ViewBlock(stmts) => Self::stmts_reference_ident(stmts, ident),
            _ => false,
        }
    }

    fn expr_references_ident(expr: &Expr, ident: &str) -> bool {
        match expr {
            Expr::Ident(name) => name == ident,
            Expr::Binary(left, _, right)
            | Expr::Assign(left, right)
            | Expr::CompoundAssign(left, _, right)
            | Expr::NullCoalesce(left, right) => {
                Self::expr_references_ident(left, ident)
                    || Self::expr_references_ident(right, ident)
            }
            Expr::Unary(_, inner) | Expr::Await(inner) | Expr::Field(inner, _) => {
                Self::expr_references_ident(inner, ident)
            }
            Expr::Call(callee, args) => {
                Self::expr_references_ident(callee, ident)
                    || args.iter().any(|arg| Self::expr_references_ident(arg, ident))
            }
            Expr::Index(target, index) => {
                Self::expr_references_ident(target, ident)
                    || Self::expr_references_ident(index, ident)
            }
            Expr::ListLit(items) => items
                .iter()
                .any(|item| Self::expr_references_ident(item, ident)),
            Expr::NamedArg(_, value) => Self::expr_references_ident(value, ident),
            Expr::IfExpr {
                cond,
                then_expr,
                else_expr,
            } => {
                Self::expr_references_ident(cond, ident)
                    || Self::expr_references_ident(then_expr, ident)
                    || else_expr
                        .as_ref()
                        .map(|expr| Self::expr_references_ident(expr, ident))
                        .unwrap_or(false)
            }
            Expr::Builder(call, body) => {
                Self::expr_references_ident(call, ident)
                    || Self::stmts_reference_ident(body, ident)
            }
            Expr::Lambda(_, _) => false,
            Expr::IntLit(_)
            | Expr::FloatLit(_)
            | Expr::StringLit(_)
            | Expr::BoolLit(_)
            | Expr::NullLit
            | Expr::This => false,
        }
    }
}
