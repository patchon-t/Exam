//! Formulas: reading them, calculating them, and moving their references.
//!
//! The syntax follows Excel: numbers, "text", TRUE/FALSE, references such as
//! B2, $B$2, Sheet2!B2 and 'My sheet'!B2, ranges such as B2:D4, the operators
//! `: % ^ * / + - & = <> < > <= >=` in Excel's order (a leading minus binds
//! tighter than ^, so -2^2 is 4), and functions.

use crate::{column_name, edit::parse_number, plain_number};

pub const MAX_COLS: usize = 16_384;
pub const MAX_ROWS: usize = 1_048_576;

/// The value shown for a formula that refers to itself, directly or through other cells.
pub const CIRCULAR: &str = "#CIRC!";

const ERRORS: [&str; 7] = ["#NULL!", "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A"];

/// The functions Exam can calculate.
pub const FUNCTIONS: [&str; 26] = [
    "ABS",
    "AND",
    "AVERAGE",
    "CONCAT",
    "CONCATENATE",
    "COUNT",
    "COUNTA",
    "COUNTBLANK",
    "IF",
    "IFERROR",
    "INT",
    "LEN",
    "LOWER",
    "MAX",
    "MIN",
    "MOD",
    "NOT",
    "OR",
    "POWER",
    "PRODUCT",
    "ROUND",
    "ROUNDDOWN",
    "ROUNDUP",
    "SQRT",
    "SUM",
    "UPPER",
];

// ----- Tokens -------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Bool(bool),
    Error(String),
    /// A cell reference; `span` is where its column-and-row part is in the formula.
    Ref {
        sheet: Option<String>,
        col: usize,
        row: usize,
        abs_col: bool,
        abs_row: bool,
        span: (usize, usize),
    },
    Func(String),
    Name(String),
    Op(&'static str),
    LParen,
    RParen,
    Comma,
}

/// "B2", "$B$2": (column, row, column absolute, row absolute).
fn parse_ref(s: &str) -> Option<(usize, usize, bool, bool)> {
    let b = s.as_bytes();
    let mut i = 0;
    let abs_col = b.first() == Some(&b'$');
    if abs_col {
        i += 1;
    }
    let letters_start = i;
    while i < b.len() && b[i].is_ascii_alphabetic() {
        i += 1;
    }
    let letters = &s[letters_start..i];
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    let abs_row = b.get(i) == Some(&b'$');
    if abs_row {
        i += 1;
    }
    let digits = &s[i..];
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) || digits.len() > 7 {
        return None;
    }
    let row: usize = digits.parse().ok()?;
    let mut col = 0usize;
    for c in letters.bytes() {
        col = col * 26 + (c.to_ascii_uppercase() - b'A' + 1) as usize;
    }
    if row == 0 || row > MAX_ROWS || col > MAX_COLS {
        return None;
    }
    Some((col - 1, row - 1, abs_col, abs_row))
}

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        match c {
            b' ' | b'\t' | b'\n' | b'\r' => i += 1,
            b'(' => {
                out.push(Tok::LParen);
                i += 1;
            }
            b')' => {
                out.push(Tok::RParen);
                i += 1;
            }
            b',' | b';' => {
                out.push(Tok::Comma);
                i += 1;
            }
            b'+' | b'-' | b'*' | b'/' | b'^' | b'&' | b'%' | b'=' | b':' => {
                out.push(Tok::Op(match c {
                    b'+' => "+",
                    b'-' => "-",
                    b'*' => "*",
                    b'/' => "/",
                    b'^' => "^",
                    b'&' => "&",
                    b'%' => "%",
                    b'=' => "=",
                    _ => ":",
                }));
                i += 1;
            }
            b'<' | b'>' => {
                let two = &src[i..(i + 2).min(src.len())];
                let op = match two {
                    "<=" => "<=",
                    ">=" => ">=",
                    "<>" => "<>",
                    _ if c == b'<' => "<",
                    _ => ">",
                };
                i += op.len();
                out.push(Tok::Op(op));
            }
            b'"' => {
                let mut s = String::new();
                i += 1;
                loop {
                    match src[i..].find('"') {
                        None => return Err("A text in quotes is not closed.".into()),
                        Some(j) => {
                            s.push_str(&src[i..i + j]);
                            i += j + 1;
                            if b.get(i) == Some(&b'"') {
                                s.push('"');
                                i += 1;
                            } else {
                                break;
                            }
                        }
                    }
                }
                out.push(Tok::Str(s));
            }
            b'#' => {
                let rest = src[i..].to_ascii_uppercase();
                let e = ERRORS.iter().find(|e| rest.starts_with(*e)).ok_or("Unknown error value.")?;
                out.push(Tok::Error(e.to_string()));
                i += e.len();
            }
            b'\'' => {
                // 'Sheet name'!A1 (a quote inside is doubled).
                let mut name = String::new();
                i += 1;
                loop {
                    let j = src[i..].find('\'').ok_or("A sheet name in quotes is not closed.")?;
                    name.push_str(&src[i..i + j]);
                    i += j + 1;
                    if b.get(i) == Some(&b'\'') {
                        name.push('\'');
                        i += 1;
                    } else {
                        break;
                    }
                }
                if b.get(i) != Some(&b'!') {
                    return Err("A sheet name must be followed by ! and a cell.".into());
                }
                i += 1;
                out.push(lex_ref_after_sheet(src, &mut i, Some(name))?);
            }
            _ if c.is_ascii_digit() || c == b'.' => {
                let start = i;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                    i += 1;
                }
                if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
                    let mut j = i + 1;
                    if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
                        j += 1;
                    }
                    if j < b.len() && b[j].is_ascii_digit() {
                        while j < b.len() && b[j].is_ascii_digit() {
                            j += 1;
                        }
                        i = j;
                    }
                }
                let n: f64 = src[start..i]
                    .parse()
                    .map_err(|_| format!("“{}” is not a number.", &src[start..i]))?;
                out.push(Tok::Num(n));
            }
            _ if c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c >= 0x80 => {
                let start = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || matches!(b[i], b'_' | b'.' | b'$') || b[i] >= 0x80) {
                    i += 1;
                }
                let word = &src[start..i];
                if b.get(i) == Some(&b'!') {
                    i += 1;
                    out.push(lex_ref_after_sheet(src, &mut i, Some(word.to_string()))?);
                } else if let Some((col, row, abs_col, abs_row)) = parse_ref(word) {
                    out.push(Tok::Ref {
                        sheet: None,
                        col,
                        row,
                        abs_col,
                        abs_row,
                        span: (start, i),
                    });
                } else if src[i..].trim_start().starts_with('(') {
                    let name = word.to_ascii_uppercase();
                    // Newer Excel functions are stored with a prefix.
                    let name = name.strip_prefix("_XLFN.").unwrap_or(&name).to_string();
                    out.push(Tok::Func(name));
                } else if word.eq_ignore_ascii_case("TRUE") {
                    out.push(Tok::Bool(true));
                } else if word.eq_ignore_ascii_case("FALSE") {
                    out.push(Tok::Bool(false));
                } else {
                    out.push(Tok::Name(word.to_string()));
                }
            }
            _ => return Err(format!("“{}” cannot be used in a formula.", src[i..].chars().next().unwrap_or(' '))),
        }
    }
    Ok(out)
}

fn lex_ref_after_sheet(src: &str, i: &mut usize, sheet: Option<String>) -> Result<Tok, String> {
    let b = src.as_bytes();
    let start = *i;
    while *i < b.len() && (b[*i].is_ascii_alphanumeric() || b[*i] == b'$') {
        *i += 1;
    }
    let (col, row, abs_col, abs_row) = parse_ref(&src[start..*i]).ok_or("A sheet name must be followed by a cell, such as Sheet2!B5.")?;
    Ok(Tok::Ref {
        sheet,
        col,
        row,
        abs_col,
        abs_row,
        span: (start, *i),
    })
}

// ----- Syntax tree ----------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct CellRef {
    pub sheet: Option<String>,
    pub col: usize,
    pub row: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(f64),
    Str(String),
    Bool(bool),
    Error(String),
    Ref(CellRef),
    Range(CellRef, CellRef),
    Neg(Box<Expr>),
    Percent(Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    /// An empty argument, as in SUM(A1,,B1).
    Missing,
    /// A name that is not a cell or a function (a defined name in Excel).
    Name(String),
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn eat_op(&mut self, ops: &[&'static str]) -> Option<&'static str> {
        if let Some(Tok::Op(o)) = self.peek() {
            if let Some(found) = ops.iter().find(|x| *x == o) {
                self.pos += 1;
                return Some(found);
            }
        }
        None
    }

    fn binary(&mut self, ops: &[&'static str], next: fn(&mut Parser) -> Result<Expr, String>) -> Result<Expr, String> {
        let mut left = next(self)?;
        while let Some(op) = self.eat_op(ops) {
            let right = next(self)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn comparison(&mut self) -> Result<Expr, String> {
        self.binary(&["=", "<>", "<=", ">=", "<", ">"], Parser::concat)
    }

    fn concat(&mut self) -> Result<Expr, String> {
        self.binary(&["&"], Parser::additive)
    }

    fn additive(&mut self) -> Result<Expr, String> {
        self.binary(&["+", "-"], Parser::multiplicative)
    }

    fn multiplicative(&mut self) -> Result<Expr, String> {
        self.binary(&["*", "/"], Parser::power)
    }

    fn power(&mut self) -> Result<Expr, String> {
        self.binary(&["^"], Parser::unary)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        match self.eat_op(&["-", "+"]) {
            Some("-") => Ok(Expr::Neg(Box::new(self.unary()?))),
            Some(_) => self.unary(),
            None => self.postfix(),
        }
    }

    fn postfix(&mut self) -> Result<Expr, String> {
        let mut e = self.primary()?;
        while self.eat_op(&["%"]).is_some() {
            e = Expr::Percent(Box::new(e));
        }
        Ok(e)
    }

    fn primary(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(Expr::Num(n)),
            Some(Tok::Str(s)) => Ok(Expr::Str(s)),
            Some(Tok::Bool(b)) => Ok(Expr::Bool(b)),
            Some(Tok::Error(e)) => Ok(Expr::Error(e)),
            Some(Tok::Name(n)) => Ok(Expr::Name(n)),
            Some(Tok::Ref { sheet, col, row, .. }) => {
                let a = CellRef { sheet, col, row };
                if self.eat_op(&[":"]).is_some() {
                    match self.next() {
                        Some(Tok::Ref { sheet: s2, col, row, .. }) => {
                            if s2.is_some() && s2 != a.sheet {
                                return Err("A range must stay on one sheet.".into());
                            }
                            let b = CellRef {
                                sheet: a.sheet.clone(),
                                col,
                                row,
                            };
                            Ok(Expr::Range(a, b))
                        }
                        _ => Err("A range needs a cell after the colon, such as B2:B9.".into()),
                    }
                } else {
                    Ok(Expr::Ref(a))
                }
            }
            Some(Tok::LParen) => {
                let e = self.comparison()?;
                match self.next() {
                    Some(Tok::RParen) => Ok(e),
                    _ => Err("A bracket is not closed.".into()),
                }
            }
            Some(Tok::Func(name)) => {
                self.next(); // the opening bracket
                let mut args = Vec::new();
                if self.peek() == Some(&Tok::RParen) {
                    self.pos += 1;
                    return Ok(Expr::Call(name, args));
                }
                loop {
                    if matches!(self.peek(), Some(Tok::Comma) | Some(Tok::RParen)) {
                        args.push(Expr::Missing);
                    } else {
                        args.push(self.comparison()?);
                    }
                    match self.next() {
                        Some(Tok::Comma) => continue,
                        Some(Tok::RParen) => break,
                        _ => return Err(format!("The brackets of {name} are not closed.")),
                    }
                }
                Ok(Expr::Call(name, args))
            }
            Some(Tok::Op(o)) => Err(format!("“{o}” needs something before it.")),
            Some(Tok::RParen) => Err("There is a closing bracket without an opening one.".into()),
            Some(Tok::Comma) => Err("A comma can only separate the parts of a function.".into()),
            None => Err("The formula ends too early.".into()),
        }
    }
}

/// Read a formula (with or without the leading "=").
pub fn parse(formula: &str) -> Result<Expr, String> {
    let src = formula.strip_prefix('=').unwrap_or(formula);
    if src.trim().is_empty() {
        return Err("The formula is empty.".into());
    }
    let mut p = Parser { toks: lex(src)?, pos: 0 };
    let e = p.comparison()?;
    match p.peek() {
        None => Ok(e),
        Some(Tok::RParen) => Err("There is a closing bracket without an opening one.".into()),
        Some(_) => Err("Something is missing between two parts of the formula (an operator such as +).".into()),
    }
}

/// Add what Excel adds when you press Enter: closing quotes and brackets.
pub fn complete(formula: &str) -> String {
    let mut out = formula.to_string();
    let (mut depth, mut in_str, mut in_sheet) = (0i32, false, false);
    for c in formula.chars() {
        match c {
            '"' if !in_sheet => in_str = !in_str,
            '\'' if !in_str => in_sheet = !in_sheet,
            '(' if !in_str && !in_sheet => depth += 1,
            ')' if !in_str && !in_sheet => depth -= 1,
            _ => {}
        }
    }
    if in_str {
        out.push('"');
    }
    for _ in 0..depth.max(0) {
        out.push(')');
    }
    out
}

/// The formula with its relative references moved by `dc` columns and `dr`
/// rows, as when a formula is copied to another cell. A reference that would
/// fall off the sheet becomes #REF!.
pub fn shift(formula: &str, dc: i64, dr: i64) -> String {
    let src = formula.strip_prefix('=').unwrap_or(formula);
    let Ok(toks) = lex(src) else { return formula.to_string() };
    let mut out = String::from(if formula.starts_with('=') { "=" } else { "" });
    let mut last = 0;
    for t in toks {
        if let Tok::Ref {
            col,
            row,
            abs_col,
            abs_row,
            span,
            ..
        } = t
        {
            let c = if abs_col { col as i64 } else { col as i64 + dc };
            let r = if abs_row { row as i64 } else { row as i64 + dr };
            out.push_str(&src[last..span.0]);
            if c < 0 || r < 0 || c >= MAX_COLS as i64 || r >= MAX_ROWS as i64 {
                out.push_str("#REF!");
            } else {
                out.push_str(&format!(
                    "{}{}{}{}",
                    if abs_col { "$" } else { "" },
                    column_name(c as usize),
                    if abs_row { "$" } else { "" },
                    r + 1
                ));
            }
            last = span.1;
        }
    }
    out.push_str(&src[last..]);
    out
}

/// Functions in the formula that Exam cannot calculate yet.
pub fn unknown_functions(e: &Expr) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(e: &Expr, out: &mut Vec<String>) {
        match e {
            Expr::Call(name, args) => {
                if !FUNCTIONS.contains(&name.as_str()) && name != "IF" && name != "IFERROR" && !out.contains(name) {
                    out.push(name.clone());
                }
                args.iter().for_each(|a| walk(a, out));
            }
            Expr::Neg(x) | Expr::Percent(x) => walk(x, out),
            Expr::Binary(_, a, b) => {
                walk(a, out);
                walk(b, out);
            }
            _ => {}
        }
    }
    walk(e, &mut out);
    out
}

// ----- Values while calculating ---------------------------------------------

/// A value during calculation.
#[derive(Clone, Debug, PartialEq)]
pub enum V {
    Num(f64),
    Text(String),
    Bool(bool),
    Err(String),
    Empty,
    /// A function or name Exam cannot calculate yet: the cell keeps the result
    /// saved in the file.
    Unsupported,
    /// A range, before a function looks at its cells.
    Range {
        sheet: usize,
        c1: usize,
        r1: usize,
        c2: usize,
        r2: usize,
    },
}

fn err(e: &str) -> V {
    V::Err(e.to_string())
}

/// What a formula needs from the workbook.
pub trait Cells {
    /// The sheet a reference names (None: the formula's own sheet). None if there is no such sheet.
    fn sheet_index(&self, name: Option<&str>, home: usize) -> Option<usize>;
    /// The value of a cell (calculating it first if it is a formula).
    fn value(&mut self, sheet: usize, col: usize, row: usize) -> V;
    /// The filled cells of a range, row by row.
    fn range_values(&mut self, sheet: usize, c1: usize, r1: usize, c2: usize, r2: usize) -> Vec<V>;
}

macro_rules! tryv {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(e) => return e,
        }
    };
}

/// A single value from a one-cell range; a bigger range is #VALUE!.
fn scalar(v: V, cells: &mut dyn Cells) -> V {
    match v {
        V::Range { sheet, c1, r1, c2, r2 } if c1 == c2 && r1 == r2 => cells.value(sheet, c1, r1),
        V::Range { .. } => err("#VALUE!"),
        other => other,
    }
}

fn to_num(v: V, cells: &mut dyn Cells) -> Result<f64, V> {
    match scalar(v, cells) {
        V::Num(n) => Ok(n),
        V::Bool(b) => Ok(if b { 1.0 } else { 0.0 }),
        V::Empty => Ok(0.0),
        V::Text(t) => parse_number(t.trim()).ok_or_else(|| err("#VALUE!")),
        e @ (V::Err(_) | V::Unsupported) => Err(e),
        V::Range { .. } => Err(err("#VALUE!")),
    }
}

fn to_text(v: V, cells: &mut dyn Cells) -> Result<String, V> {
    match scalar(v, cells) {
        V::Num(n) => Ok(plain_number(n)),
        V::Bool(b) => Ok(if b { "TRUE" } else { "FALSE" }.into()),
        V::Empty => Ok(String::new()),
        V::Text(t) => Ok(t),
        e @ (V::Err(_) | V::Unsupported) => Err(e),
        V::Range { .. } => Err(err("#VALUE!")),
    }
}

fn to_bool(v: V, cells: &mut dyn Cells) -> Result<bool, V> {
    match scalar(v, cells) {
        V::Bool(b) => Ok(b),
        V::Num(n) => Ok(n != 0.0),
        V::Empty => Ok(false),
        V::Text(t) if t.eq_ignore_ascii_case("TRUE") => Ok(true),
        V::Text(t) if t.eq_ignore_ascii_case("FALSE") => Ok(false),
        V::Text(_) => Err(err("#VALUE!")),
        e @ (V::Err(_) | V::Unsupported) => Err(e),
        V::Range { .. } => Err(err("#VALUE!")),
    }
}

fn num_result(n: f64) -> V {
    if n.is_finite() {
        V::Num(n)
    } else {
        err("#NUM!")
    }
}

/// Excel's order when comparing different kinds: numbers < text < TRUE/FALSE.
fn compare(a: V, b: V, cells: &mut dyn Cells) -> Result<std::cmp::Ordering, V> {
    use std::cmp::Ordering;
    let (a, b) = (scalar(a, cells), scalar(b, cells));
    for v in [&a, &b] {
        if let V::Err(_) | V::Unsupported = v {
            return Err(v.clone());
        }
    }
    // An empty cell counts as 0, "" or FALSE, whichever matches the other side.
    let fill = |e: &V, other: &V| match (e, other) {
        (V::Empty, V::Text(_)) => V::Text(String::new()),
        (V::Empty, V::Bool(_)) => V::Bool(false),
        (V::Empty, _) => V::Num(0.0),
        (x, _) => x.clone(),
    };
    let (a, b) = (fill(&a, &b), fill(&b, &a));
    let rank = |v: &V| match v {
        V::Num(_) => 0,
        V::Text(_) => 1,
        _ => 2,
    };
    Ok(match (&a, &b) {
        (V::Num(x), V::Num(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (V::Text(x), V::Text(y)) => x.to_lowercase().cmp(&y.to_lowercase()),
        (V::Bool(x), V::Bool(y)) => x.cmp(y),
        _ => rank(&a).cmp(&rank(&b)),
    })
}

/// Calculate an expression on sheet `home`.
pub fn eval(e: &Expr, home: usize, cells: &mut dyn Cells) -> V {
    match e {
        Expr::Num(n) => V::Num(*n),
        Expr::Str(s) => V::Text(s.clone()),
        Expr::Bool(b) => V::Bool(*b),
        Expr::Error(e) => V::Err(e.clone()),
        Expr::Missing => V::Empty,
        Expr::Name(_) => V::Unsupported,
        Expr::Ref(r) => match cells.sheet_index(r.sheet.as_deref(), home) {
            Some(s) => cells.value(s, r.col, r.row),
            None => err("#REF!"),
        },
        Expr::Range(a, b) => match cells.sheet_index(a.sheet.as_deref(), home) {
            Some(sheet) => V::Range {
                sheet,
                c1: a.col.min(b.col),
                r1: a.row.min(b.row),
                c2: a.col.max(b.col),
                r2: a.row.max(b.row),
            },
            None => err("#REF!"),
        },
        Expr::Neg(x) => {
            let v = eval(x, home, cells);
            V::Num(-tryv!(to_num(v, cells)))
        }
        Expr::Percent(x) => {
            let v = eval(x, home, cells);
            V::Num(tryv!(to_num(v, cells)) / 100.0)
        }
        Expr::Binary(op, a, b) => {
            let (a, b) = (eval(a, home, cells), eval(b, home, cells));
            binary(op, a, b, cells)
        }
        Expr::Call(name, args) => call(name, args, home, cells),
    }
}

fn binary(op: &str, a: V, b: V, cells: &mut dyn Cells) -> V {
    use std::cmp::Ordering::*;
    match op {
        "&" => {
            let x = tryv!(to_text(a, cells));
            let y = tryv!(to_text(b, cells));
            V::Text(x + &y)
        }
        "=" | "<>" | "<" | ">" | "<=" | ">=" => {
            let o = tryv!(compare(a, b, cells));
            V::Bool(match op {
                "=" => o == Equal,
                "<>" => o != Equal,
                "<" => o == Less,
                ">" => o == Greater,
                "<=" => o != Greater,
                _ => o != Less,
            })
        }
        _ => {
            let x = tryv!(to_num(a, cells));
            let y = tryv!(to_num(b, cells));
            match op {
                "+" => num_result(x + y),
                "-" => num_result(x - y),
                "*" => num_result(x * y),
                "/" if y == 0.0 => err("#DIV/0!"),
                "/" => num_result(x / y),
                _ => {
                    if x == 0.0 && y < 0.0 {
                        err("#DIV/0!")
                    } else {
                        num_result(x.powf(y))
                    }
                }
            }
        }
    }
}

/// The numbers in the arguments, the way SUM sees them: in a range only
/// number cells count; a typed argument such as "3" or TRUE counts too.
fn numbers(args: &[V], cells: &mut dyn Cells) -> Result<Vec<f64>, V> {
    let mut out = Vec::new();
    for a in args {
        match a {
            V::Range { sheet, c1, r1, c2, r2 } => {
                for v in cells.range_values(*sheet, *c1, *r1, *c2, *r2) {
                    match v {
                        V::Num(n) => out.push(n),
                        e @ (V::Err(_) | V::Unsupported) => return Err(e),
                        _ => {}
                    }
                }
            }
            V::Empty => {}
            other => out.push(to_num(other.clone(), cells)?),
        }
    }
    Ok(out)
}

/// Every value in the arguments, ranges opened up (for COUNTA, AND, CONCAT…).
fn flat(args: &[V], cells: &mut dyn Cells) -> Vec<V> {
    let mut out = Vec::new();
    for a in args {
        match a {
            V::Range { sheet, c1, r1, c2, r2 } => out.extend(cells.range_values(*sheet, *c1, *r1, *c2, *r2)),
            other => out.push(other.clone()),
        }
    }
    out
}

fn round_to(x: f64, digits: f64, mode: fn(f64) -> f64) -> f64 {
    let f = 10f64.powi(digits.trunc() as i32);
    let r = mode((x.abs() * f * (1.0 + 4.0 * f64::EPSILON)).max(0.0)) / f;
    r.copysign(x)
}

fn call(name: &str, args: &[Expr], home: usize, cells: &mut dyn Cells) -> V {
    let count_ok = |min: usize, max: usize| (min..=max).contains(&args.len());
    // IF and IFERROR only calculate the branch they need.
    match name {
        "IF" => {
            if !count_ok(2, 3) {
                return err("#VALUE!");
            }
            let c = eval(&args[0], home, cells);
            let yes = tryv!(to_bool(c, cells));
            return match (yes, args.get(2)) {
                (true, _) => scalar(eval(&args[1], home, cells), cells),
                (false, Some(e)) => scalar(eval(e, home, cells), cells),
                (false, None) => V::Bool(false),
            };
        }
        "IFERROR" => {
            if !count_ok(2, 2) {
                return err("#VALUE!");
            }
            return match scalar(eval(&args[0], home, cells), cells) {
                V::Err(_) => scalar(eval(&args[1], home, cells), cells),
                v => v,
            };
        }
        _ => {}
    }
    if !FUNCTIONS.contains(&name) {
        return V::Unsupported;
    }
    let vals: Vec<V> = args.iter().map(|a| eval(a, home, cells)).collect();
    let one = |cells: &mut dyn Cells| to_num(vals.first().cloned().unwrap_or(V::Empty), cells);
    let two = |cells: &mut dyn Cells| -> Result<(f64, f64), V> {
        Ok((
            to_num(vals.first().cloned().unwrap_or(V::Empty), cells)?,
            to_num(vals.get(1).cloned().unwrap_or(V::Empty), cells)?,
        ))
    };
    let arity = |min: usize, max: usize| -> Result<(), V> {
        if count_ok(min, max) {
            Ok(())
        } else {
            Err(err("#VALUE!"))
        }
    };
    match name {
        "SUM" => V::Num(tryv!(numbers(&vals, cells)).iter().sum()),
        "PRODUCT" => V::Num(tryv!(numbers(&vals, cells)).iter().product()),
        "AVERAGE" => {
            let n = tryv!(numbers(&vals, cells));
            if n.is_empty() {
                err("#DIV/0!")
            } else {
                V::Num(n.iter().sum::<f64>() / n.len() as f64)
            }
        }
        "MIN" => V::Num(tryv!(numbers(&vals, cells)).into_iter().reduce(f64::min).unwrap_or(0.0)),
        "MAX" => V::Num(tryv!(numbers(&vals, cells)).into_iter().reduce(f64::max).unwrap_or(0.0)),
        "COUNT" => V::Num(flat(&vals, cells).iter().filter(|v| matches!(v, V::Num(_))).count() as f64),
        "COUNTA" => V::Num(flat(&vals, cells).iter().filter(|v| !matches!(v, V::Empty)).count() as f64),
        "COUNTBLANK" => match vals.as_slice() {
            [V::Range { c1, r1, c2, r2, .. }] => {
                let total = (c2 - c1 + 1) * (r2 - r1 + 1);
                let filled = flat(&vals, cells)
                    .iter()
                    .filter(|v| !matches!(v, V::Empty) && **v != V::Text(String::new()))
                    .count();
                V::Num((total - filled) as f64)
            }
            _ => err("#VALUE!"),
        },
        "AND" | "OR" => {
            let mut seen = Vec::new();
            for v in flat(&vals, cells) {
                match v {
                    V::Empty | V::Text(_) => {}
                    other => seen.push(tryv!(to_bool(other, cells))),
                }
            }
            if seen.is_empty() {
                err("#VALUE!")
            } else if name == "AND" {
                V::Bool(seen.iter().all(|b| *b))
            } else {
                V::Bool(seen.iter().any(|b| *b))
            }
        }
        "NOT" => {
            tryv!(arity(1, 1));
            V::Bool(!tryv!(to_bool(vals[0].clone(), cells)))
        }
        "ABS" => {
            tryv!(arity(1, 1));
            V::Num(tryv!(one(cells)).abs())
        }
        "INT" => {
            tryv!(arity(1, 1));
            V::Num(tryv!(one(cells)).floor())
        }
        "SQRT" => {
            tryv!(arity(1, 1));
            let x = tryv!(one(cells));
            if x < 0.0 {
                err("#NUM!")
            } else {
                V::Num(x.sqrt())
            }
        }
        "POWER" => {
            tryv!(arity(2, 2));
            let (x, y) = tryv!(two(cells));
            binary("^", V::Num(x), V::Num(y), cells)
        }
        "MOD" => {
            tryv!(arity(2, 2));
            let (x, y) = tryv!(two(cells));
            if y == 0.0 {
                err("#DIV/0!")
            } else {
                // The result has the sign of the divisor, as in Excel.
                V::Num(x - y * (x / y).floor())
            }
        }
        "ROUND" | "ROUNDUP" | "ROUNDDOWN" => {
            tryv!(arity(1, 2));
            let (x, d) = tryv!(two(cells));
            let mode: fn(f64) -> f64 = match name {
                "ROUND" => f64::round,
                "ROUNDUP" => f64::ceil,
                _ => f64::floor,
            };
            num_result(round_to(x, d, mode))
        }
        "CONCAT" | "CONCATENATE" => {
            let mut s = String::new();
            for v in flat(&vals, cells) {
                s.push_str(&tryv!(to_text(v, cells)));
            }
            V::Text(s)
        }
        "LEN" | "UPPER" | "LOWER" => {
            tryv!(arity(1, 1));
            let t = tryv!(to_text(vals[0].clone(), cells));
            match name {
                "LEN" => V::Num(t.chars().count() as f64),
                "UPPER" => V::Text(t.to_uppercase()),
                _ => V::Text(t.to_lowercase()),
            }
        }
        _ => V::Unsupported,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A tiny sheet for tests: values by (column, row).
    struct Grid(HashMap<(usize, usize), V>);

    impl Cells for Grid {
        fn sheet_index(&self, name: Option<&str>, home: usize) -> Option<usize> {
            match name {
                None => Some(home),
                Some(n) if n.eq_ignore_ascii_case("Data") => Some(0),
                _ => None,
            }
        }
        fn value(&mut self, _: usize, col: usize, row: usize) -> V {
            self.0.get(&(col, row)).cloned().unwrap_or(V::Empty)
        }
        fn range_values(&mut self, _: usize, c1: usize, r1: usize, c2: usize, r2: usize) -> Vec<V> {
            let mut out = Vec::new();
            for r in r1..=r2 {
                for c in c1..=c2 {
                    if let Some(v) = self.0.get(&(c, r)) {
                        out.push(v.clone());
                    }
                }
            }
            out
        }
    }

    fn grid() -> Grid {
        // A1..A3 = 1, 2, 3; B1 = "hello"; B2 = TRUE; C1 = "5"
        let mut m = HashMap::new();
        m.insert((0, 0), V::Num(1.0));
        m.insert((0, 1), V::Num(2.0));
        m.insert((0, 2), V::Num(3.0));
        m.insert((1, 0), V::Text("hello".into()));
        m.insert((1, 1), V::Bool(true));
        m.insert((2, 0), V::Text("5".into()));
        Grid(m)
    }

    fn calc(f: &str) -> V {
        let e = parse(f).unwrap_or_else(|m| panic!("{f}: {m}"));
        let mut g = grid();
        let v = eval(&e, 0, &mut g);
        scalar(v, &mut g)
    }

    #[test]
    fn arithmetic_follows_excel() {
        assert_eq!(calc("=1+2*3"), V::Num(7.0));
        assert_eq!(calc("=(1+2)*3"), V::Num(9.0));
        assert_eq!(calc("=-2^2"), V::Num(4.0));
        assert_eq!(calc("=2^3^2"), V::Num(64.0));
        assert_eq!(calc("=50%*10"), V::Num(5.0));
        assert_eq!(calc("=10/4"), V::Num(2.5));
        assert_eq!(calc("=1/0"), V::Err("#DIV/0!".into()));
        assert_eq!(calc("=A1+A2*A3"), V::Num(7.0));
        assert_eq!(calc("=C1*2"), V::Num(10.0), "text that is a number counts");
        assert_eq!(calc("=B1+1"), V::Err("#VALUE!".into()));
        assert_eq!(calc("=Z99+1"), V::Num(1.0), "an empty cell is 0");
        assert_eq!(calc("=B2+1"), V::Num(2.0), "TRUE is 1");
        assert_eq!(calc("=\"a\"&\"b\"&A1"), V::Text("ab1".into()));
        assert_eq!(calc("=\"say \"\"hi\"\"\""), V::Text("say \"hi\"".into()));
        assert_eq!(calc("=1.5e2"), V::Num(150.0));
    }

    #[test]
    fn comparisons() {
        assert_eq!(calc("=A1<A2"), V::Bool(true));
        assert_eq!(calc("=A1=1"), V::Bool(true));
        assert_eq!(calc("=B1=\"HELLO\""), V::Bool(true), "text compares without case");
        assert_eq!(calc("=1<\"a\""), V::Bool(true), "numbers come before text");
        assert_eq!(calc("=Z99=0"), V::Bool(true));
        assert_eq!(calc("=Z99=\"\""), V::Bool(true));
        assert_eq!(calc("=A1<>A1"), V::Bool(false));
    }

    #[test]
    fn functions() {
        assert_eq!(calc("=SUM(A1:A3)"), V::Num(6.0));
        assert_eq!(calc("=sum(A1:A3, 10)"), V::Num(16.0));
        assert_eq!(calc("=SUM(A1:B3)"), V::Num(6.0), "text and TRUE in a range are skipped");
        assert_eq!(calc("=SUM(\"3\", TRUE)"), V::Num(4.0), "typed arguments count");
        assert_eq!(calc("=AVERAGE(A1:A3)"), V::Num(2.0));
        assert_eq!(calc("=AVERAGE(Z1:Z9)"), V::Err("#DIV/0!".into()));
        assert_eq!(calc("=MIN(A1:A3)"), V::Num(1.0));
        assert_eq!(calc("=MAX(A1:A3, 7)"), V::Num(7.0));
        assert_eq!(calc("=MAX(Z1:Z9)"), V::Num(0.0));
        assert_eq!(calc("=COUNT(A1:C3)"), V::Num(3.0));
        assert_eq!(calc("=COUNTA(A1:C3)"), V::Num(6.0));
        assert_eq!(calc("=COUNTBLANK(A1:C3)"), V::Num(3.0));
        assert_eq!(calc("=IF(A1>0, \"yes\", \"no\")"), V::Text("yes".into()));
        assert_eq!(calc("=IF(A1>5, \"yes\")"), V::Bool(false));
        assert_eq!(calc("=IF(TRUE, 1, 1/0)"), V::Num(1.0), "the other branch is not calculated");
        assert_eq!(calc("=IFERROR(1/0, \"oops\")"), V::Text("oops".into()));
        assert_eq!(calc("=AND(A1>0, B2)"), V::Bool(true));
        assert_eq!(calc("=OR(A1>5, FALSE)"), V::Bool(false));
        assert_eq!(calc("=NOT(A1)"), V::Bool(false));
        assert_eq!(calc("=ROUND(2.345, 2)"), V::Num(2.35));
        assert_eq!(calc("=ROUND(-2.5, 0)"), V::Num(-3.0));
        assert_eq!(calc("=ROUND(1234, -2)"), V::Num(1200.0));
        assert_eq!(calc("=ROUNDUP(1.21, 1)"), V::Num(1.3));
        assert_eq!(calc("=ROUNDDOWN(-1.29, 1)"), V::Num(-1.2));
        assert_eq!(calc("=MOD(-3, 2)"), V::Num(1.0));
        assert_eq!(calc("=SQRT(-1)"), V::Err("#NUM!".into()));
        assert_eq!(calc("=ABS(-4)+INT(-1.5)+POWER(2,3)"), V::Num(10.0));
        assert_eq!(calc("=CONCAT(B1, \" \", A1:A2)"), V::Text("hello 12".into()));
        assert_eq!(calc("=UPPER(B1)&LEN(B1)"), V::Text("HELLO5".into()));
        assert_eq!(calc("=SUM(A1,,A2)"), V::Num(3.0));
        assert_eq!(calc("=Data!A3"), V::Num(3.0));
        assert_eq!(calc("='Data'!A1:A3+1"), V::Err("#VALUE!".into()), "a range is not one value");
        assert_eq!(calc("=Nope!A1"), V::Err("#REF!".into()));
        assert_eq!(calc("=VLOOKUP(1, A1:B3, 2)"), V::Unsupported);
        assert_eq!(calc("=_xlfn.CONCAT(\"a\")"), V::Text("a".into()));
        assert_eq!(calc("=SUM(1/0, 2)"), V::Err("#DIV/0!".into()));
    }

    #[test]
    fn mistakes_are_explained() {
        for f in ["=1+", "=SUM(1", "=(1", "=1)", "=\"abc", "=1 2", "=A1:", "=@", "=,1"] {
            assert!(parse(f).is_err(), "{f} should not parse");
        }
    }

    #[test]
    fn complete_adds_brackets_and_quotes() {
        assert_eq!(complete("=SUM(A1:A3"), "=SUM(A1:A3)");
        assert_eq!(complete("=IF(A1>0,\"yes"), "=IF(A1>0,\"yes\")");
        assert_eq!(complete("=\"(\""), "=\"(\"");
        assert_eq!(complete("=SUM(A1)"), "=SUM(A1)");
    }

    #[test]
    fn shifting_references() {
        assert_eq!(shift("=SUM(B2:D2)*$A$1", 0, 1), "=SUM(B3:D3)*$A$1");
        assert_eq!(shift("=A1+$B1+C$1", 2, 3), "=C4+$B4+E$1");
        assert_eq!(shift("=Sheet2!A1&\"A1\"", 1, 0), "=Sheet2!B1&\"A1\"");
        assert_eq!(shift("=A1", -1, 0), "=#REF!");
        assert_eq!(calc(&shift("=A1", 0, -1)), V::Err("#REF!".into()));
    }
}
