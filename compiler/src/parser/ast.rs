//! AST node definitions / AST 节点定义

#![allow(dead_code)]

#[derive(Debug, Clone)]
pub enum Type {
    Int,
    Float,
    Bool,
    StringTy,
    Void,
    Nullable(Box<Type>),
    List(Box<Type>),
    Map(Box<Type>, Box<Type>),
    Named(String),
    Generic(String, Vec<Type>),
}

#[derive(Debug, Clone, Copy)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
    And,
    Or,
}

#[derive(Debug, Clone, Copy)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub ty: Type,
    pub default: Option<Expr>,
}

#[derive(Debug, Clone)]
pub enum AnnotationArg {
    Named(String, Expr),
    Positional(Expr),
}

#[derive(Debug, Clone)]
pub struct Annotation {
    pub name: String,
    pub args: Vec<AnnotationArg>,
}

#[derive(Debug, Clone)]
pub enum Expr {
    IntLit(i64),
    FloatLit(f64),
    StringLit(String),
    BoolLit(bool),
    NullLit,
    Ident(String),
    This,
    Binary(Box<Expr>, BinOp, Box<Expr>),
    Unary(UnaryOp, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    Field(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    NullCoalesce(Box<Expr>, Box<Expr>),
    Assign(Box<Expr>, Box<Expr>),
    CompoundAssign(Box<Expr>, BinOp, Box<Expr>),
    Await(Box<Expr>),
    Lambda(Vec<Param>, Vec<Stmt>),
    ListLit(Vec<Expr>),
    NamedArg(String, Box<Expr>),
    IfExpr {
        cond: Box<Expr>,
        then_expr: Box<Expr>,
        else_expr: Option<Box<Expr>>,
    },
    Builder(Box<Expr>, Vec<Stmt>),
}

#[derive(Debug, Clone)]
pub enum Stmt {
    VarDecl {
        name: String,
        ty: Option<Type>,
        init: Option<Expr>,
        mutable: bool,
        body: Option<Vec<Stmt>>,
    },
    FunDecl {
        name: String,
        params: Vec<Param>,
        ret_ty: Type,
        body: Vec<Stmt>,
        is_async: bool,
        is_override: bool,
    },
    ClassDecl {
        name: String,
        super_class: Option<String>,
        ann: Vec<Annotation>,
        fields: Vec<Stmt>,
        methods: Vec<Stmt>,
    },
    DataClass {
        name: String,
        fields: Vec<Param>,
    },
    Component {
        name: String,
        params: Vec<Param>,
        body: Vec<Stmt>,
    },
    EnumDecl {
        name: String,
        variants: Vec<String>,
    },
    Extension {
        target: String,
        methods: Vec<Stmt>,
    },
    ViewBlock(Vec<Stmt>),
    Import(String),
    Return(Option<Expr>),
    ExprStmt(Expr),
    If {
        cond: Expr,
        then_b: Vec<Stmt>,
        else_b: Option<Vec<Stmt>>,
    },
    For {
        var: String,
        iter: Expr,
        body: Vec<Stmt>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    Block(Vec<Stmt>),
}

#[derive(Debug, Clone)]
pub struct Program {
    pub imports: Vec<String>,
    pub decls: Vec<Stmt>,
}
