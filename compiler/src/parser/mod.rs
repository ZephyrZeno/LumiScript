//! Parser / 语法分析器
//! Transforms token stream into AST. See ast.rs for node definitions.

pub mod ast;

use crate::lexer::{Token, TokenKind};
pub use ast::*;

pub fn parse(tokens: &[Token]) -> Result<Program, String> {
    let mut p = Parser { tokens, pos: 0 };
    p.program()
}

struct Parser<'a> { tokens: &'a [Token], pos: usize }

impl<'a> Parser<'a> {
    fn peek(&self) -> &TokenKind { &self.tokens[self.pos.min(self.tokens.len()-1)].kind }
    fn adv(&mut self) -> &Token { let t = &self.tokens[self.pos.min(self.tokens.len()-1)]; if self.pos < self.tokens.len() { self.pos += 1; } t }
    fn at(&self, k: &TokenKind) -> bool { std::mem::discriminant(self.peek()) == std::mem::discriminant(k) }
    fn eat(&mut self, k: &TokenKind) -> Result<(), String> {
        if self.at(k) { self.adv(); Ok(()) } else { Err(format!("expected {:?}, got {:?}", k, self.peek())) }
    }
    fn ident(&mut self) -> Result<String, String> {
        match self.adv().kind.clone() { TokenKind::Ident(n) => Ok(n), ref k => Err(format!("expected ident, got {:?}", k)) }
    }

    fn program(&mut self) -> Result<Program, String> {
        let (mut imports, mut decls) = (vec![], vec![]);
        while !matches!(self.peek(), TokenKind::Eof) {
            if matches!(self.peek(), TokenKind::KwImport) {
                self.adv();
                if let TokenKind::StringLit(s) | TokenKind::Ident(s) = self.peek().clone() { imports.push(s); self.adv(); }
            } else { decls.push(self.decl()?); }
        }
        Ok(Program { imports, decls })
    }

    fn decl(&mut self) -> Result<Stmt, String> {
        match self.peek() {
            TokenKind::AtApp | TokenKind::AtState | TokenKind::AtComputed | TokenKind::AtWatch => {
                let _ann = self.annotation()?; self.decl()
            }
            TokenKind::KwClass => self.class_decl(),
            TokenKind::KwData => { self.adv(); self.eat(&TokenKind::KwClass)?; let n = self.ident()?; self.eat(&TokenKind::LParen)?; let f = self.params()?; self.eat(&TokenKind::RParen)?; Ok(Stmt::DataClass{name:n,fields:f}) }
            TokenKind::KwComponent => { self.adv(); let n = self.ident()?; let p = if matches!(self.peek(),TokenKind::LParen) { self.adv(); let p=self.params()?; self.eat(&TokenKind::RParen)?; p } else { vec![] }; self.eat(&TokenKind::LBrace)?; let b=self.block()?; self.eat(&TokenKind::RBrace)?; Ok(Stmt::Component{name:n,params:p,body:b}) }
            TokenKind::KwExtension => { self.adv(); let t=self.ident()?; self.eat(&TokenKind::LBrace)?; let mut m=vec![]; while !matches!(self.peek(), TokenKind::RBrace|TokenKind::Eof) { m.push(self.fun_decl()?); } self.eat(&TokenKind::RBrace)?; Ok(Stmt::Extension{target:t,methods:m}) }
            TokenKind::KwFun | TokenKind::KwOverride | TokenKind::KwAsync => self.fun_decl(),
            TokenKind::KwVar | TokenKind::KwLet => self.var_decl(),
            TokenKind::KwReturn => { self.adv(); let e = if matches!(self.peek(), TokenKind::RBrace|TokenKind::Eof) { None } else { Some(self.expr()?) }; Ok(Stmt::Return(e)) }
            TokenKind::KwIf => self.if_stmt(),
            TokenKind::KwFor => { self.adv(); let v=self.ident()?; self.eat(&TokenKind::KwIn)?; let it=self.expr()?; self.eat(&TokenKind::LBrace)?; let b=self.block()?; self.eat(&TokenKind::RBrace)?; Ok(Stmt::For{var:v,iter:it,body:b}) }
            TokenKind::KwWhile => { self.adv(); let c=self.expr()?; self.eat(&TokenKind::LBrace)?; let b=self.block()?; self.eat(&TokenKind::RBrace)?; Ok(Stmt::While{cond:c,body:b}) }
            _ => { let e = self.expr()?; Ok(Stmt::ExprStmt(e)) }
        }
    }

    fn annotation(&mut self) -> Result<Annotation, String> {
        let name = match self.adv().kind { TokenKind::AtApp=>"App", TokenKind::AtState=>"State", TokenKind::AtComputed=>"Computed", TokenKind::AtWatch=>"Watch", _=>return Err("expected annotation".into()) }.into();
        let mut args = vec![];
        if matches!(self.peek(), TokenKind::LParen) { self.adv(); while !matches!(self.peek(), TokenKind::RParen|TokenKind::Eof) { if !args.is_empty(){self.eat(&TokenKind::Comma)?;} let k=self.ident()?; self.eat(&TokenKind::Assign)?; let v=self.expr()?; args.push((k,v)); } self.eat(&TokenKind::RParen)?; }
        Ok(Annotation{name,args})
    }

    fn class_decl(&mut self) -> Result<Stmt, String> {
        self.eat(&TokenKind::KwClass)?; let name=self.ident()?;
        let sc = if matches!(self.peek(), TokenKind::KwExtends) { self.adv(); Some(self.ident()?) } else { None };
        self.eat(&TokenKind::LBrace)?;
        let (mut fields, mut methods) = (vec![], vec![]);
        while !matches!(self.peek(), TokenKind::RBrace|TokenKind::Eof) { let d=self.decl()?; match &d { Stmt::FunDecl{..}=>methods.push(d), _=>fields.push(d) } }
        self.eat(&TokenKind::RBrace)?;
        Ok(Stmt::ClassDecl{name,super_class:sc,ann:vec![],fields,methods})
    }

    fn fun_decl(&mut self) -> Result<Stmt, String> {
        let is_override = if matches!(self.peek(), TokenKind::KwOverride) { self.adv(); true } else { false };
        let is_async = if matches!(self.peek(), TokenKind::KwAsync) { self.adv(); true } else { false };
        self.eat(&TokenKind::KwFun)?; let name=self.ident()?;
        self.eat(&TokenKind::LParen)?; let params=self.params()?; self.eat(&TokenKind::RParen)?;
        let ret_ty = if matches!(self.peek(), TokenKind::Colon) { self.adv(); self.ty()? } else { Type::Void };
        self.eat(&TokenKind::LBrace)?; let body=self.block()?; self.eat(&TokenKind::RBrace)?;
        Ok(Stmt::FunDecl{name,params,ret_ty,body,is_async,is_override})
    }

    fn var_decl(&mut self) -> Result<Stmt, String> {
        let mutable = matches!(self.peek(), TokenKind::KwVar); self.adv();
        let name=self.ident()?;
        let ty = if matches!(self.peek(), TokenKind::Colon) { self.adv(); Some(self.ty()?) } else { None };
        let init = if matches!(self.peek(), TokenKind::Assign) { self.adv(); Some(self.expr()?) } else { None };
        Ok(Stmt::VarDecl{name,ty,init,mutable})
    }

    fn if_stmt(&mut self) -> Result<Stmt, String> {
        self.adv(); let cond=self.expr()?; self.eat(&TokenKind::LBrace)?; let then_b=self.block()?; self.eat(&TokenKind::RBrace)?;
        let else_b = if matches!(self.peek(), TokenKind::KwElse) { self.adv(); self.eat(&TokenKind::LBrace)?; let b=self.block()?; self.eat(&TokenKind::RBrace)?; Some(b) } else { None };
        Ok(Stmt::If{cond,then_b,else_b})
    }

    fn params(&mut self) -> Result<Vec<Param>, String> {
        let mut ps = vec![];
        while !matches!(self.peek(), TokenKind::RParen|TokenKind::Eof) {
            if !ps.is_empty() { self.eat(&TokenKind::Comma)?; }
            let name=self.ident()?; self.eat(&TokenKind::Colon)?; let ty=self.ty()?;
            let default = if matches!(self.peek(), TokenKind::Assign) { self.adv(); Some(self.expr()?) } else { None };
            ps.push(Param{name,ty,default});
        }
        Ok(ps)
    }

    fn ty(&mut self) -> Result<Type, String> {
        let base = match self.peek() {
            TokenKind::TyInt => { self.adv(); Type::Int }
            TokenKind::TyFloat => { self.adv(); Type::Float }
            TokenKind::TyBool => { self.adv(); Type::Bool }
            TokenKind::TyString => { self.adv(); Type::StringTy }
            TokenKind::TyVoid => { self.adv(); Type::Void }
            TokenKind::Ident(_) => { let n=self.ident()?; Type::Named(n) }
            _ => return Err(format!("expected type, got {:?}", self.peek())),
        };
        if matches!(self.peek(), TokenKind::Question) { self.adv(); Ok(Type::Nullable(Box::new(base))) } else { Ok(base) }
    }

    fn block(&mut self) -> Result<Vec<Stmt>, String> {
        let mut s = vec![];
        while !matches!(self.peek(), TokenKind::RBrace|TokenKind::Eof) { s.push(self.decl()?); }
        Ok(s)
    }

    // --- Expression parsing (precedence climbing) ---
    fn expr(&mut self) -> Result<Expr, String> { self.assign_expr() }
    fn assign_expr(&mut self) -> Result<Expr, String> {
        let l = self.or_expr()?;
        match self.peek() {
            TokenKind::Assign => { self.adv(); let r=self.assign_expr()?; Ok(Expr::Assign(Box::new(l),Box::new(r))) }
            TokenKind::PlusAssign => { self.adv(); let r=self.assign_expr()?; Ok(Expr::CompoundAssign(Box::new(l),BinOp::Add,Box::new(r))) }
            TokenKind::MinusAssign => { self.adv(); let r=self.assign_expr()?; Ok(Expr::CompoundAssign(Box::new(l),BinOp::Sub,Box::new(r))) }
            _ => Ok(l),
        }
    }
    fn or_expr(&mut self) -> Result<Expr, String> { let mut l=self.and_expr()?; while matches!(self.peek(),TokenKind::Or){self.adv();let r=self.and_expr()?;l=Expr::Binary(Box::new(l),BinOp::Or,Box::new(r));} Ok(l) }
    fn and_expr(&mut self) -> Result<Expr, String> { let mut l=self.cmp_expr()?; while matches!(self.peek(),TokenKind::And){self.adv();let r=self.cmp_expr()?;l=Expr::Binary(Box::new(l),BinOp::And,Box::new(r));} Ok(l) }
    fn cmp_expr(&mut self) -> Result<Expr, String> {
        let mut l=self.add_expr()?;
        loop { let op=match self.peek(){TokenKind::Eq=>BinOp::Eq,TokenKind::NotEq=>BinOp::NotEq,TokenKind::Lt=>BinOp::Lt,TokenKind::Gt=>BinOp::Gt,TokenKind::LtEq=>BinOp::LtEq,TokenKind::GtEq=>BinOp::GtEq,_=>break}; self.adv(); let r=self.add_expr()?; l=Expr::Binary(Box::new(l),op,Box::new(r)); }
        Ok(l)
    }
    fn add_expr(&mut self) -> Result<Expr, String> {
        let mut l=self.mul_expr()?;
        loop { let op=match self.peek(){TokenKind::Plus=>BinOp::Add,TokenKind::Minus=>BinOp::Sub,_=>break}; self.adv(); let r=self.mul_expr()?; l=Expr::Binary(Box::new(l),op,Box::new(r)); }
        Ok(l)
    }
    fn mul_expr(&mut self) -> Result<Expr, String> {
        let mut l=self.unary_expr()?;
        loop { let op=match self.peek(){TokenKind::Star=>BinOp::Mul,TokenKind::Slash=>BinOp::Div,TokenKind::Percent=>BinOp::Mod,_=>break}; self.adv(); let r=self.unary_expr()?; l=Expr::Binary(Box::new(l),op,Box::new(r)); }
        Ok(l)
    }
    fn unary_expr(&mut self) -> Result<Expr, String> {
        match self.peek() {
            TokenKind::Minus => { self.adv(); let e=self.postfix()?; Ok(Expr::Unary(UnaryOp::Neg,Box::new(e))) }
            TokenKind::Not => { self.adv(); let e=self.postfix()?; Ok(Expr::Unary(UnaryOp::Not,Box::new(e))) }
            TokenKind::KwAwait => { self.adv(); let e=self.postfix()?; Ok(Expr::Await(Box::new(e))) }
            _ => self.postfix(),
        }
    }
    fn postfix(&mut self) -> Result<Expr, String> {
        let mut e = self.primary()?;
        loop { match self.peek() {
            TokenKind::Dot => { self.adv(); let f=self.ident()?;
                if matches!(self.peek(),TokenKind::LParen) { self.adv(); let a=self.args()?; self.eat(&TokenKind::RParen)?; e=Expr::Call(Box::new(Expr::Field(Box::new(e),f)),a); }
                else { e=Expr::Field(Box::new(e),f); }
            }
            TokenKind::LParen => { self.adv(); let a=self.args()?; self.eat(&TokenKind::RParen)?; e=Expr::Call(Box::new(e),a); }
            TokenKind::LBracket => { self.adv(); let i=self.expr()?; self.eat(&TokenKind::RBracket)?; e=Expr::Index(Box::new(e),Box::new(i)); }
            TokenKind::DoubleQuestion => { self.adv(); let r=self.unary_expr()?; e=Expr::NullCoalesce(Box::new(e),Box::new(r)); }
            _ => break,
        }}
        Ok(e)
    }
    fn primary(&mut self) -> Result<Expr, String> {
        match self.peek().clone() {
            TokenKind::IntLit(n) => { self.adv(); Ok(Expr::IntLit(n)) }
            TokenKind::FloatLit(n) => { self.adv(); Ok(Expr::FloatLit(n)) }
            TokenKind::StringLit(s) => { self.adv(); Ok(Expr::StringLit(s)) }
            TokenKind::BoolLit(b) => { self.adv(); Ok(Expr::BoolLit(b)) }
            TokenKind::KwNull => { self.adv(); Ok(Expr::NullLit) }
            TokenKind::KwThis => { self.adv(); Ok(Expr::This) }
            TokenKind::Ident(n) => { self.adv(); Ok(Expr::Ident(n)) }
            TokenKind::LParen => { self.adv(); let e=self.expr()?; self.eat(&TokenKind::RParen)?; Ok(e) }
            _ => Err(format!("unexpected token {:?}", self.peek())),
        }
    }
    fn args(&mut self) -> Result<Vec<Expr>, String> {
        let mut a = vec![];
        while !matches!(self.peek(), TokenKind::RParen|TokenKind::Eof) {
            if !a.is_empty() { self.eat(&TokenKind::Comma)?; }
            a.push(self.expr()?);
        }
        Ok(a)
    }
}
