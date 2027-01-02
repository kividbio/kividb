// src/commands/expr.rs
//
// Expression evaluator for FT.AGGREGATE FILTER and APPLY clauses.
//
// ## Design
//
// We use a classic three-phase approach:
//   1. Tokenize  — split the expression string into a flat Vec<Token>
//   2. Parse     — consume tokens into an Expr AST using recursive descent
//   3. Evaluate  — walk the AST against a Row to produce a Value
//
// ## Why recursive descent and not a crate?
//
// Two reasons:
//   - Zero new dependencies. The expression grammar is small and stable.
//   - Learning value: this is the pattern used by every real query engine.
//     Once you understand it here you can read query parsers anywhere.
//
// ## The Expr type
//
// `Expr` is a recursive enum — each variant can contain other `Expr` values
// (via Box<Expr>, because enums can't contain themselves by value).
// Box<T> puts the inner Expr on the heap, breaking the infinite-size cycle.
// This is idiomatic Rust for tree types.

use super::aggregate_pipeline::{
    escaped, held_number, is_nested, number_value, redis_number_text, text_of,
};
use ahash::AHashMap;
use std::cell::{Cell, RefCell};

// ── Value ─────────────────────────────────────────────────────────────────────
//
// An expression evaluates to a Value. We use three variants because Redis's
// expression language mixes numeric and string contexts freely:
//   @price * 1.1      → Num
//   upper(@name)      → Str
//   @price > 100      → Bool (used in FILTER, always reduces to Num 0/1 in APPLY)

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Num(f64),
    Str(String),
    Bool(bool),
    Nil, // field doesn't exist or function returned nothing
    /// A list a reducer made (`TOLIST`, `COLLECT`), as the row holds it.
    Nested(String),
}

impl Value {
    /// Convert to f64 for numeric operations. Non-numeric strings → 0.0.
    pub fn as_num(&self) -> f64 {
        match self {
            Value::Num(n) => *n,
            Value::Str(s) | Value::Nested(s) => s.parse::<f64>().unwrap_or(0.0),
            Value::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            Value::Nil => 0.0,
        }
    }

    /// Convert to string for string operations.
    pub fn as_str(&self) -> String {
        match self {
            // As Redis writes a double: see `redis_number_text`.
            Value::Num(n) => redis_number_text(*n),
            Value::Str(s) | Value::Nested(s) => s.clone(),
            Value::Bool(b) => {
                if *b {
                    "1".into()
                } else {
                    "0".into()
                }
            }
            Value::Nil => String::new(),
        }
    }

    /// [`Value::as_str`], without a copy of what is text already.
    fn into_text(self) -> String {
        match self {
            Value::Str(s) | Value::Nested(s) => s,
            other => other.as_str(),
        }
    }

    /// Truthy check for FILTER evaluation.
    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Num(n) => *n != 0.0,
            // Text that reads as a number (a field's value) is that number.
            Value::Str(s) | Value::Nested(s) => match s.parse::<f64>() {
                Ok(n) => n != 0.0,
                Err(_) => !s.is_empty(),
            },
            Value::Nil => false,
        }
    }

    /// What APPLY puts in the row: a number held as a number (so that the
    /// steps after it work on the double, and the reply writes it as Redis
    /// does), anything else as text (escaped, if it begins as what the row
    /// marks a number or a list with).
    pub fn row_string(&self) -> String {
        match self {
            Value::Num(n) => number_value(*n),
            Value::Bool(b) => number_value(f64::from(u8::from(*b))),
            Value::Str(s) => escaped(s).into_owned(),
            Value::Nested(s) => s.clone(),
            Value::Nil => String::new(),
        }
    }

    /// The number this is, if it is one or reads as one.
    fn number(&self) -> Option<f64> {
        match self {
            Value::Num(n) => Some(*n),
            Value::Str(s) | Value::Nested(s) => s.parse::<f64>().ok(),
            Value::Bool(b) => Some(f64::from(u8::from(*b))),
            Value::Nil => None,
        }
    }

    /// `==`: by number when both are numbers (or text that reads as one),
    /// else by text.
    fn same_as(&self, other: &Value) -> bool {
        match (self.number(), other.number()) {
            (Some(a), Some(b)) if !a.is_nan() && !b.is_nan() => a == b,
            _ => self.as_str() == other.as_str(),
        }
    }
}

// ── Token ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Field(String),  // @fieldname
    NumLit(f64),    // 3.14, -7
    StrLit(String), // "hello"
    Ident(String),  // function names: upper, lower, exists, ...
    Plus,           // +
    Minus,          // -
    Star,           // *
    Slash,          // /
    Percent,        // %
    Caret,          // ^
    EqEq,           // ==
    NotEq,          // !=
    Lt,             //
    LtEq,           // <=
    Gt,             // >
    GtEq,           // >=
    And,            // &&
    Or,             // ||
    Bang,           // !
    LParen,         // (
    RParen,         // )
    Comma,          // ,
}

// ── Tokenizer ─────────────────────────────────────────────────────────────────

/// How an expression is read.
#[derive(Clone, Copy, PartialEq)]
enum Reading {
    /// As a command gives it.
    Given,
    /// As releases up to 1.3.0 read an index's `FILTER`, what they took and
    /// what it meant: a string ends at the next `"`, or where the expression
    /// does, and has no escapes; a field's name can end in `-`; a function
    /// that is not known gives nothing; and two texts that read as numbers
    /// compare as numbers (see [`parse_stored`]).
    Stored,
}

struct Tokenizer<'a> {
    text: &'a str,
    src: &'a [u8],
    pos: usize,
    reading: Reading,
}

/// `Syntax error at offset n near '…'`, as Redis writes it.
fn syntax_error(text: &str, at: usize) -> String {
    let near: String = text
        .get(at..)
        .unwrap_or_default()
        .chars()
        .take(16)
        .collect();
    format!("Syntax error at offset {at} near '{near}'")
}

impl<'a> Tokenizer<'a> {
    fn new(src: &'a str, reading: Reading) -> Self {
        Self {
            text: src,
            src: src.as_bytes(),
            pos: 0,
            reading,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while match self.peek() {
            Some(b' ' | b'\t' | b'\n' | b'\r') => true,
            // A `:` between tokens is passed over too, as in Redis, where
            // `@score:` is `@score`.
            Some(b'\x0b' | b'\x0c' | b':') => self.reading == Reading::Given,
            _ => false,
        } {
            self.pos += 1;
        }
    }

    /// The text of the string that opens at `self.pos`, which is then past
    /// it. A string ends at the first quote of its own kind that is not
    /// escaped. A backslash before punctuation or a space is an escape, and
    /// before anything else a character, as in a tag (`filter::unescape_tag`)
    /// and in Redis. As in Redis, too, a string whose only quotes to come are
    /// escaped ends at the last of them: `"a\"` is `a\`.
    ///
    /// The escapes are read once: `"a\\*"` is `a\*`, so that any text with its
    /// backslashes and quotes escaped is itself. Redis reads them twice
    /// (`a*`), and takes a `\\` before the closing quote for an escape of it
    /// if there is another quote after it.
    fn string(&mut self) -> Result<String, String> {
        let open = self.pos;
        let quote = self.src[open];
        let start = open + 1;
        let mut escaped_quote = None;
        let mut at = start;
        let end = loop {
            match self.src.get(at) {
                Some(b'\\') if self.reading == Reading::Given => {
                    if self.src.get(at + 1) == Some(&quote) {
                        escaped_quote = Some(at + 1);
                    }
                    at += 2;
                }
                Some(c) if *c == quote => break at,
                Some(_) => at += 1,
                None if self.reading == Reading::Stored => break self.src.len(),
                None => break escaped_quote.ok_or_else(|| syntax_error(self.text, open))?,
            }
        };
        self.pos = (end + 1).min(self.src.len());
        let raw = &self.text[start..end];
        Ok(match self.reading {
            Reading::Given => crate::vector::filter::unescape_tag(raw),
            Reading::Stored => raw.to_string(),
        })
    }

    /// The name after an `@`: letters, digits, `_`, any character that is not
    /// ASCII, and a `-` that does not end it. A backslash makes the character
    /// after it part of the name.
    fn field_name(&mut self) -> String {
        if self.reading == Reading::Stored {
            let start = self.pos;
            while self
                .peek()
                .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                self.pos += 1;
            }
            return self.text[start..self.pos].to_string();
        }
        let part = |c: char| c.is_ascii_alphanumeric() || c == '_' || !c.is_ascii();
        let mut name = String::new();
        let mut chars = self.text[self.pos..].chars().peekable();
        while let Some(c) = chars.next() {
            if part(c) || (c == '-' && chars.peek().is_some_and(|c| part(*c) || *c == '-')) {
                name.push(c);
            } else if c == '\\'
                && let Some(escaped) = chars.next()
            {
                name.push(escaped);
                self.pos += escaped.len_utf8();
            } else {
                break;
            }
            self.pos += c.len_utf8();
        }
        name
    }

    /// The tokens, each with where it starts. Every character is part of one:
    /// what no token begins with is an error, not left out. It stops at the
    /// first token over [`TOKENS_MAX`], however long the expression is.
    fn tokenize(&mut self) -> Result<Vec<(Token, usize)>, String> {
        let stored = self.reading == Reading::Stored;
        let mut tokens: Vec<(Token, usize)> = Vec::new();
        loop {
            if tokens.len() > TOKENS_MAX {
                return Err(format!(
                    "Syntax error: the expression has more than {TOKENS_MAX} parts"
                ));
            }
            self.skip_ws();
            let b = match self.peek() {
                None => break,
                Some(b) => b,
            };
            let from = self.pos;
            let compares = matches!(
                tokens.last(),
                Some((Token::EqEq | Token::Lt | Token::Gt, _))
            );
            let mut push = |token: Token| tokens.push((token, from));

            match b {
                // Field reference: @fieldname
                b'@' => {
                    self.pos += 1;
                    let name = self.field_name();
                    if name.is_empty() && !stored {
                        return Err(syntax_error(self.text, from));
                    }
                    push(Token::Field(name));
                }

                // String literal: "..." or '...'
                b'"' => push(Token::StrLit(self.string()?)),
                b'\'' if !stored => push(Token::StrLit(self.string()?)),

                // Numeric literal: digits, optional decimal
                b'0'..=b'9' | b'.' => {
                    let start = self.pos;
                    while matches!(
                        self.peek(),
                        Some(b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
                    ) {
                        // Only consume +/- right after e/E (scientific notation)
                        if matches!(self.peek(), Some(b'+' | b'-')) {
                            let prev = if self.pos > 0 {
                                self.src[self.pos - 1]
                            } else {
                                0
                            };
                            if !matches!(prev, b'e' | b'E') {
                                break;
                            }
                        }
                        self.pos += 1;
                    }
                    let n = match self.text[start..self.pos].parse::<f64>() {
                        Ok(n) => n,
                        Err(_) if stored => 0.0,
                        Err(_) => return Err(syntax_error(self.text, from)),
                    };
                    push(Token::NumLit(n));
                }

                // Identifier (function name)
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                    let start = self.pos;
                    while matches!(
                        self.peek(),
                        Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_')
                    ) {
                        self.pos += 1;
                    }
                    push(Token::Ident(self.text[start..self.pos].to_string()));
                }

                // Operators — must check two-char before one-char
                b'=' => {
                    self.pos += 1;
                    if self.peek() == Some(b'=') {
                        self.pos += 1;
                        push(Token::EqEq);
                    } else if !stored && !compares && !matches!(self.peek(), Some(b'<' | b'>')) {
                        // One `=` compares nothing. Beside another comparison
                        // it is read as not there, as in Redis: `===` is `==`,
                        // and `=<` is `<`.
                        return Err(syntax_error(self.text, from));
                    }
                }
                b'!' => {
                    self.pos += 1;
                    if self.peek() == Some(b'=') {
                        self.pos += 1;
                        push(Token::NotEq);
                    } else {
                        push(Token::Bang);
                    }
                }
                b'<' => {
                    self.pos += 1;
                    if self.peek() == Some(b'=') {
                        self.pos += 1;
                        push(Token::LtEq);
                    } else {
                        push(Token::Lt);
                    }
                }
                b'>' => {
                    self.pos += 1;
                    if self.peek() == Some(b'=') {
                        self.pos += 1;
                        push(Token::GtEq);
                    } else {
                        push(Token::Gt);
                    }
                }
                b'&' => {
                    self.pos += 1;
                    while self.peek() == Some(b'&') && !(stored && self.pos > from + 1) {
                        self.pos += 1;
                    }
                    push(Token::And);
                }
                b'|' => {
                    self.pos += 1;
                    while self.peek() == Some(b'|') && !(stored && self.pos > from + 1) {
                        self.pos += 1;
                    }
                    push(Token::Or);
                }
                b'+' => {
                    self.pos += 1;
                    push(Token::Plus);
                }
                b'-' => {
                    // Could be unary minus before a number — let the parser handle it
                    self.pos += 1;
                    push(Token::Minus);
                }
                b'*' => {
                    self.pos += 1;
                    push(Token::Star);
                }
                b'/' => {
                    self.pos += 1;
                    push(Token::Slash);
                }
                b'%' => {
                    self.pos += 1;
                    push(Token::Percent);
                }
                b'^' if !stored => {
                    self.pos += 1;
                    push(Token::Caret);
                }
                b'(' => {
                    self.pos += 1;
                    push(Token::LParen);
                }
                b')' => {
                    self.pos += 1;
                    push(Token::RParen);
                }
                b',' => {
                    self.pos += 1;
                    push(Token::Comma);
                }
                _ => return Err(syntax_error(self.text, from)),
            }
        }
        Ok(tokens)
    }
}

// ── AST ───────────────────────────────────────────────────────────────────────
//
// The expression AST. Box<Expr> is used for recursive variants — without it
// the enum would have infinite size (Expr contains Expr contains Expr...).
// Box<T> allocates T on the heap and stores a fixed-size pointer in the enum.

/// How two values are compared.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Compare {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    // Leaves
    Literal(Value),
    Field(String),

    // Unary
    Neg(Box<Expr>),
    Not(Box<Expr>),

    // Binary arithmetic
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Div(Box<Expr>, Box<Expr>),
    Mod(Box<Expr>, Box<Expr>),
    Pow(Box<Expr>, Box<Expr>),

    // Binary comparison
    Compare(Compare, Box<Expr>, Box<Expr>),
    /// As an index's `FILTER` of a release up to 1.3.0 compares, where it is
    /// not the same (see [`parse_stored`]).
    CompareLoosely(Compare, Box<Expr>, Box<Expr>),

    // Binary logic
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),

    // Function call: name + argument list
    Call(String, Vec<Expr>),
}

impl Expr {
    /// Every field the expression names, as a row is asked for it.
    pub fn each_field(&self, found: &mut impl FnMut(&str)) {
        match self {
            Expr::Literal(_) => {}
            Expr::Field(name) => found(name),
            Expr::Neg(a) | Expr::Not(a) => a.each_field(found),
            Expr::Add(a, b)
            | Expr::Sub(a, b)
            | Expr::Mul(a, b)
            | Expr::Div(a, b)
            | Expr::Mod(a, b)
            | Expr::Pow(a, b)
            | Expr::Compare(_, a, b)
            | Expr::CompareLoosely(_, a, b)
            | Expr::And(a, b)
            | Expr::Or(a, b) => {
                a.each_field(found);
                b.each_field(found);
            }
            Expr::Call(_, args) => {
                for arg in args {
                    arg.each_field(found);
                }
            }
        }
    }
}

// ── Parser ────────────────────────────────────────────────────────────────────
//
// Recursive descent parser. Operator precedence is encoded in the call chain:
//
//   parse_or          (lowest precedence — evaluated last)
//     parse_and
//       parse_eq
//         parse_cmp
//           parse_add
//             parse_mul
//               parse_unary
//                 parse_pow      (highest binary precedence, from the right)
//                   parse_primary  (atoms: literals, fields, function calls, parens)
//
// Each level calls the level above it for its operands. This naturally
// implements C-style precedence. The pattern is standard and worth learning.

struct Parser {
    /// The tokens, each with where it starts in the expression.
    tokens: Vec<(Token, usize)>,
    reading: Reading,
    pos: usize,
    /// How deep in parentheses, calls and unary operators the parse is.
    depth: u32,
    /// What is amiss, of the first thing that is.
    error: Option<Amiss>,
}

/// Why an expression is refused.
enum Amiss {
    /// The token at this place is not one that can stand there, or the
    /// expression ends where one has to.
    Token(usize),
    TooDeep,
    Function(String),
}

/// The most tokens an expression may have, and the deepest it may nest. The
/// tree is parsed, evaluated and freed by calls that go as deep as it does:
/// without a limit, `((((…` or `1+1+1…` from a client would run the thread
/// out of stack, which takes the server down.
const TOKENS_MAX: usize = 1024;
const DEPTH_MAX: u32 = 64;

impl Parser {
    fn new(tokens: Vec<(Token, usize)>, reading: Reading) -> Self {
        Self {
            tokens,
            reading,
            pos: 0,
            depth: 0,
            error: None,
        }
    }

    /// The parse stops at the first thing amiss: no token is left to read.
    fn amiss(&mut self, why: Amiss) -> Expr {
        self.error.get_or_insert(why);
        self.pos = self.tokens.len();
        Expr::Literal(Value::Nil)
    }

    /// `parse` one level deeper; past [`DEPTH_MAX`] the expression is refused.
    fn deeper(&mut self, parse: impl FnOnce(&mut Self) -> Expr) -> Expr {
        if self.depth >= DEPTH_MAX {
            return self.amiss(Amiss::TooDeep);
        }
        self.depth += 1;
        let expr = parse(self);
        self.depth -= 1;
        expr
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos).map(|(token, _)| token)
    }

    fn advance(&mut self) {
        self.pos += 1;
    }

    fn eat(&mut self, expected: &Token) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_expr(&mut self) -> Expr {
        self.deeper(Self::parse_or)
    }

    fn parse_or(&mut self) -> Expr {
        let mut left = self.parse_and();
        while self.peek() == Some(&Token::Or) {
            self.advance();
            let right = self.parse_and();
            left = Expr::Or(Box::new(left), Box::new(right));
        }
        left
    }

    fn parse_and(&mut self) -> Expr {
        let mut left = self.parse_eq();
        while self.peek() == Some(&Token::And) {
            self.advance();
            let right = self.parse_eq();
            left = Expr::And(Box::new(left), Box::new(right));
        }
        left
    }

    fn parse_eq(&mut self) -> Expr {
        let mut left = self.parse_cmp();
        loop {
            match self.peek() {
                Some(Token::EqEq) => {
                    self.advance();
                    let r = self.parse_cmp();
                    left = self.comparison(Compare::Eq, left, r);
                }
                Some(Token::NotEq) => {
                    self.advance();
                    let r = self.parse_cmp();
                    left = self.comparison(Compare::Ne, left, r);
                }
                _ => break,
            }
        }
        left
    }

    fn parse_cmp(&mut self) -> Expr {
        let mut left = self.parse_add();
        loop {
            match self.peek() {
                Some(Token::Lt) => {
                    self.advance();
                    let r = self.parse_add();
                    left = self.comparison(Compare::Lt, left, r);
                }
                Some(Token::LtEq) => {
                    self.advance();
                    let r = self.parse_add();
                    left = self.comparison(Compare::Le, left, r);
                }
                Some(Token::Gt) => {
                    self.advance();
                    let r = self.parse_add();
                    left = self.comparison(Compare::Gt, left, r);
                }
                Some(Token::GtEq) => {
                    self.advance();
                    let r = self.parse_add();
                    left = self.comparison(Compare::Ge, left, r);
                }
                _ => break,
            }
        }
        left
    }

    fn parse_add(&mut self) -> Expr {
        let mut left = self.parse_mul();
        loop {
            match self.peek() {
                Some(Token::Plus) => {
                    self.advance();
                    let r = self.parse_mul();
                    left = Expr::Add(Box::new(left), Box::new(r));
                }
                Some(Token::Minus) => {
                    self.advance();
                    let r = self.parse_mul();
                    left = Expr::Sub(Box::new(left), Box::new(r));
                }
                _ => break,
            }
        }
        left
    }

    fn parse_mul(&mut self) -> Expr {
        let mut left = self.parse_unary();
        loop {
            match self.peek() {
                Some(Token::Star) => {
                    self.advance();
                    let r = self.parse_unary();
                    left = Expr::Mul(Box::new(left), Box::new(r));
                }
                Some(Token::Slash) => {
                    self.advance();
                    let r = self.parse_unary();
                    left = Expr::Div(Box::new(left), Box::new(r));
                }
                Some(Token::Percent) => {
                    self.advance();
                    let r = self.parse_unary();
                    left = Expr::Mod(Box::new(left), Box::new(r));
                }
                _ => break,
            }
        }
        left
    }

    fn parse_unary(&mut self) -> Expr {
        match self.peek() {
            Some(Token::Minus) => {
                self.advance();
                // The number `-2`, so that `-2^2` is 4, as in Redis.
                if let Some(Token::NumLit(n)) = self.peek() {
                    let n = -*n;
                    self.advance();
                    return self.parse_pow(Expr::Literal(Value::Num(n)));
                }
                Expr::Neg(Box::new(self.deeper(Self::parse_unary)))
            }
            // `+x` is `x` as a number.
            Some(Token::Plus) if self.reading == Reading::Given => {
                self.advance();
                let inner = self.deeper(Self::parse_unary);
                Expr::Neg(Box::new(Expr::Neg(Box::new(inner))))
            }
            Some(Token::Bang) => {
                self.advance();
                Expr::Not(Box::new(self.deeper(Self::parse_unary)))
            }
            _ => {
                let base = self.parse_primary();
                self.parse_pow(base)
            }
        }
    }

    /// `base ^ …`, from the right: `2^3^2` is `2^(3^2)`.
    fn parse_pow(&mut self, base: Expr) -> Expr {
        if !self.eat(&Token::Caret) {
            return base;
        }
        let exponent = self.deeper(Self::parse_unary);
        Expr::Pow(Box::new(base), Box::new(exponent))
    }

    fn comparison(&self, how: Compare, left: Expr, right: Expr) -> Expr {
        // Where one side is a number, or for `==` and `!=` a text that reads
        // as none, 1.3.0 compared as it is done now.
        let settled = |side: &Expr| {
            gives_number(side)
                || (matches!(how, Compare::Eq | Compare::Ne)
                    && matches!(side, Expr::Literal(Value::Str(s)) if s.parse::<f64>().is_err()))
        };
        let as_now = self.reading == Reading::Given || settled(&left) || settled(&right);
        let (left, right) = (Box::new(left), Box::new(right));
        if as_now {
            Expr::Compare(how, left, right)
        } else {
            Expr::CompareLoosely(how, left, right)
        }
    }

    fn parse_primary(&mut self) -> Expr {
        match self.peek().cloned() {
            Some(Token::NumLit(n)) => {
                self.advance();
                Expr::Literal(Value::Num(n))
            }
            Some(Token::StrLit(s)) => {
                self.advance();
                Expr::Literal(Value::Str(s))
            }
            Some(Token::Field(name)) => {
                self.advance();
                Expr::Field(name)
            }

            // Identifier followed by '(' → function call
            Some(Token::Ident(name)) => {
                self.advance();
                if self.eat(&Token::LParen) {
                    let mut args = Vec::new();
                    if !self.eat(&Token::RParen) {
                        loop {
                            args.push(self.parse_expr());
                            if !self.eat(&Token::Comma) {
                                break;
                            }
                            // Taken by releases up to 1.3.0: `f(a,)`.
                            if self.reading == Reading::Stored
                                && self.peek() == Some(&Token::RParen)
                            {
                                break;
                            }
                        }
                        if !self.eat(&Token::RParen) {
                            return self.amiss(Amiss::Token(self.pos));
                        }
                    }
                    let name = name.to_lowercase();
                    if self.reading == Reading::Given
                        && let Err(why) = check_call(&name, args.len())
                    {
                        return self.amiss(Amiss::Function(why));
                    }
                    if self.reading == Reading::Stored {
                        return as_1_3_0_called(name, args);
                    }
                    Expr::Call(name, args)
                } else {
                    // Bare identifier — treat as string literal
                    Expr::Literal(Value::Str(name))
                }
            }

            // Parenthesized expression
            Some(Token::LParen) => {
                self.advance();
                let inner = self.parse_expr();
                if !self.eat(&Token::RParen) {
                    return self.amiss(Amiss::Token(self.pos));
                }
                inner
            }

            // Unexpected token or end
            _ => self.amiss(Amiss::Token(self.pos)),
        }
    }
}

/// Whether `expr` is worth a number whatever the fields hold.
fn gives_number(expr: &Expr) -> bool {
    match expr {
        Expr::Literal(Value::Num(_))
        | Expr::Neg(_)
        | Expr::Not(_)
        | Expr::Sub(..)
        | Expr::Mul(..)
        | Expr::Div(..)
        | Expr::Mod(..)
        | Expr::Pow(..)
        | Expr::Compare(..)
        | Expr::CompareLoosely(..)
        | Expr::And(..)
        | Expr::Or(..) => true,
        Expr::Call(name, _) => matches!(
            name.as_str(),
            "strlen"
                | "length"
                | "startswith"
                | "contains"
                | "abs"
                | "ceil"
                | "floor"
                | "round"
                | "log2"
                | "log"
                | "sqrt"
                | "exp"
                | "pow"
                | "exists"
                | "isnum"
                | "isnumeric"
                | "tonumber"
                | "to_number"
                | "tointeger"
        ),
        _ => false,
    }
}

/// The name [`Eval::call`] knows 1.3.0's `format` by.
const FORMAT_1_3_0: &str = "format of 1.3.0";

/// A call as 1.3.0 ran it, where that differs: it had no `case`, which gave
/// nothing as any name it did not know, and its `format` took each byte of
/// the format for a character.
fn as_1_3_0_called(name: String, args: Vec<Expr>) -> Expr {
    match (name.as_str(), args.first()) {
        ("case", _) => Expr::Literal(Value::Nil),
        ("format", Some(Expr::Literal(Value::Str(s)))) if s.is_ascii() => Expr::Call(name, args),
        ("format", Some(_)) => Expr::Call(FORMAT_1_3_0.to_string(), args),
        _ => Expr::Call(name, args),
    }
}

/// Whether there is a function `name` that takes `n` arguments: the error, in
/// Redis's words, if not.
fn check_call(name: &str, n: usize) -> Result<(), String> {
    let (least, most) = match name {
        "upper" | "lower" | "strlen" | "length" | "ltrim" | "rtrim" | "trim" | "abs" | "ceil"
        | "floor" | "round" | "log2" | "log" | "sqrt" | "exp" | "exists" | "isnum"
        | "isnumeric" | "tostring" | "to_str" | "tonumber" | "to_number" | "tointeger" => (1, 1),
        "startswith" | "contains" | "pow" => (2, 2),
        "split_part" | "substr" | "if" => (2, 3),
        "case" => (3, 3),
        "timefmt" => (1, 2),
        "geodistance" => (2, 4),
        "format" => (1, usize::MAX),
        // Redis's functions that are not here: they give nothing.
        "matched_terms" | "split" | "parsetime" | "minute" | "hour" | "day" | "month"
        | "monthofyear" | "dayofweek" | "dayofmonth" | "dayofyear" | "year" => (0, usize::MAX),
        _ => return Err(format!("Unknown function name '{name}'")),
    };
    if (least..=most).contains(&n) {
        return Ok(());
    }
    let expects = if least == most {
        least.to_string()
    } else if n < least {
        format!("at least {least}")
    } else {
        format!("at most {most}")
    };
    Err(format!(
        "Function '{name}' expects {expects} arguments, but got {n}"
    ))
}

// ── Public parse entry point ──────────────────────────────────────────────────

/// An expression, as `APPLY` and `FILTER` give it, as an AST. The whole of it
/// is read, or it is refused: a string that is not closed, a character that
/// is no part of an expression, an operand or a parenthesis that is not
/// there, anything after its end, and a function there is not.
pub fn parse(expr: &str) -> Result<Expr, String> {
    parse_as(expr, Reading::Given)
}

/// What goes before an index's expression, where it is kept or sent on, if
/// releases up to 1.3.0 would read it and take it for something else. They
/// refuse one that begins so, and so does [`parse`].
const MARK: &str = "'1.3.1':";

/// The expression of an index's `FILTER` as a snapshot, a log, a master or
/// another node of the cluster holds it. The text alone says how to read it:
/// what releases up to 1.3.0 took is read as they read it, unless it has the
/// [`MARK`]; the rest is read as [`parse`] reads it.
pub fn parse_stored(expr: &str) -> Result<Expr, String> {
    match expr.strip_prefix(MARK) {
        Some(expr) => parse(expr),
        None => parse_as(expr, Reading::Stored).or_else(|_| parse(expr)),
    }
}

/// `expr`, that [`parse`] reads, as it is kept and sent on: read back by
/// [`parse_stored`], it means the same.
pub fn to_store(expr: &str) -> std::borrow::Cow<'_, str> {
    match (parse(expr), parse_stored(expr)) {
        (Ok(given), Ok(stored)) if given != stored => {
            std::borrow::Cow::Owned(format!("{MARK}{expr}"))
        }
        _ => std::borrow::Cow::Borrowed(expr),
    }
}

/// A stored expression as it was given.
pub fn as_given(stored: &str) -> &str {
    stored.strip_prefix(MARK).unwrap_or(stored)
}

fn parse_as(expr: &str, reading: Reading) -> Result<Expr, String> {
    let expr = expr.trim();
    let tokens = Tokenizer::new(expr, reading).tokenize()?;
    let mut parser = Parser::new(tokens, reading);
    let ast = parser.parse_expr();
    if parser.error.is_none() && parser.pos < parser.tokens.len() {
        parser.error = Some(Amiss::Token(parser.pos));
    }
    match parser.error {
        None => Ok(ast),
        Some(Amiss::TooDeep) => Err("Syntax error: the expression nests too deep".into()),
        Some(Amiss::Function(why)) => Err(why),
        Some(Amiss::Token(at)) => {
            let at = parser.tokens.get(at).map_or(expr.len(), |(_, at)| *at);
            Err(syntax_error(expr, at))
        }
    }
}

// ── Evaluator ─────────────────────────────────────────────────────────────────
//
// eval() walks the Expr tree and produces a Value.
// The `row` is the current aggregate row — a map of field_name → string_value.

/// The most bytes of text the expressions of one query may add to what its
/// rows hold (see [`Limits`]).
const GROWTH_MAX: usize = 256 * 1024 * 1024;

/// What a row's expression may add without it being counted.
const GROWTH_FREE: usize = 4096;

/// How many bytes of text are handled between two looks at the clock.
const CLOCK_EVERY: usize = 4 * 1024 * 1024;

/// Why an evaluation was given up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stop {
    /// The query's deadline has passed.
    Late,
    /// The texts come to more than [`GROWTH_MAX`].
    TooLarge,
}

/// The error of a query stopped as [`Stop::TooLarge`].
pub const TOO_LARGE: &str =
    "The texts this query's expressions make are too large: more than 256 MB";

/// What the expressions of one query may cost, over all its rows.
///
/// `+` and `format` can make a text longer than what they are given, and a
/// chain of `APPLY`s can double it at each step. What a row's text has over
/// the fields it is made of, each counted once, is taken from one allowance
/// for the query. A copy of a field, or fields put together, take nothing.
///
/// The deadline is looked at as text is handled, so that it holds within a
/// row as well as between rows.
pub struct Limits {
    deadline: Option<std::time::Instant>,
    handled: Cell<usize>,
    /// Added by the rows before this one, and by this one so far.
    grown: Cell<usize>,
    row_grown: Cell<usize>,
    /// The fields this row's expression has read: a hash of the name, and the
    /// length. Short ones are left to [`GROWTH_FREE`].
    read: RefCell<Vec<(u64, usize)>>,
    hasher: ahash::RandomState,
    stop: Cell<Option<Stop>>,
}

impl Limits {
    pub fn new(deadline: Option<std::time::Instant>) -> Self {
        Self {
            deadline,
            handled: Cell::new(0),
            grown: Cell::new(0),
            row_grown: Cell::new(0),
            read: RefCell::new(Vec::new()),
            hasher: ahash::RandomState::with_seeds(1, 2, 3, 4),
            stop: Cell::new(None),
        }
    }

    pub fn stopped(&self) -> Option<Stop> {
        self.stop.get()
    }

    fn next_row(&self) {
        self.grown.set(self.grown.get() + self.row_grown.take());
        self.read.borrow_mut().clear();
    }

    fn handle(&self, bytes: usize) {
        if self.deadline.is_none() {
            return;
        }
        let handled = self.handled.get() + bytes;
        if handled < CLOCK_EVERY {
            self.handled.set(handled);
            return;
        }
        self.handled.set(0);
        if self
            .deadline
            .is_some_and(|at| std::time::Instant::now() >= at)
        {
            self.stop.set(Some(Stop::Late));
        }
    }

    fn field(&self, name: &str, len: usize) {
        self.handle(len);
        if len >= 64 {
            let name = self.hasher.hash_one(name);
            let mut read = self.read.borrow_mut();
            if !read.iter().any(|(n, _)| *n == name) {
                read.push((name, len));
            }
        }
    }

    /// Whether a text of `len` bytes may be made.
    fn may_make(&self, len: usize) -> bool {
        if len > GROWTH_FREE {
            let fields: usize = self.read.borrow().iter().map(|(_, len)| len).sum();
            let grown = len.saturating_sub(GROWTH_FREE + fields);
            if self.grown.get() + grown > GROWTH_MAX {
                self.stop.set(Some(Stop::TooLarge));
                return false;
            }
            self.row_grown.set(self.row_grown.get().max(grown));
        }
        self.handle(len);
        self.stop.get().is_none()
    }
}

/// `expr` over one row of a query; `None` once the query is stopped
/// ([`Limits::stopped`] says why).
pub fn eval_row(expr: &Expr, row: &AHashMap<String, String>, limits: &Limits) -> Option<Value> {
    limits.next_row();
    let value = Eval {
        lookup: &|name| match row.get(name) {
            Some(s) => match held_number(s) {
                Some(x) => Value::Num(x),
                None if is_nested(s) => Value::Nested(s.clone()),
                None => Value::Str(text_of(s).into_owned()),
            },
            None => Value::Nil,
        },
        numeric: &|_| false,
        index_filter: false,
        limits,
    }
    .value(expr);
    limits.stop.get().is_none().then_some(value)
}

/// [`eval_row`] for a row by itself: the tests' (`tests/expr.rs`).
#[allow(dead_code)]
pub fn eval(expr: &Expr, row: &AHashMap<String, String>) -> Value {
    eval_row(expr, row, &Limits::new(None)).unwrap_or(Value::Nil)
}

/// Evaluate an index-time `FILTER` expression.
///
/// Unlike `FT.AGGREGATE`, any comparison (`==`, `!=`, `<`, `<=`, `>`, `>=`)
/// against a missing field (`Nil`) evaluates to `false`, so the document
/// stays out of the index. `numeric` says which fields are NUMERIC in the
/// schema: theirs is a number in a comparison.
pub fn eval_index_filter(
    expr: &Expr,
    lookup: &dyn Fn(&str) -> Value,
    numeric: &dyn Fn(&str) -> bool,
) -> bool {
    let limits = Limits::new(None);
    let value = Eval {
        lookup,
        numeric,
        index_filter: true,
        limits: &limits,
    }
    .value(expr);
    limits.stop.get().is_none() && value.is_truthy()
}

struct Eval<'a> {
    lookup: &'a dyn Fn(&str) -> Value,
    numeric: &'a dyn Fn(&str) -> bool,
    index_filter: bool,
    limits: &'a Limits,
}

impl Eval<'_> {
    fn value(&self, expr: &Expr) -> Value {
        if self.limits.stop.get().is_some() {
            return Value::Nil;
        }
        match expr {
            Expr::Literal(v) => {
                if let Value::Str(s) = v {
                    self.limits.handle(s.len());
                }
                v.clone()
            }

            Expr::Field(name) => {
                let v = (self.lookup)(name.as_str());
                if let Value::Str(s) | Value::Nested(s) = &v {
                    self.limits.field(name, s.len());
                }
                v
            }

            Expr::Neg(inner) => {
                let v = self.value(inner);
                if self.index_filter {
                    match v.number() {
                        Some(n) => Value::Num(-n),
                        None => Value::Nil,
                    }
                } else {
                    Value::Num(-v.as_num())
                }
            }
            Expr::Not(inner) => Value::Bool(!self.value(inner).is_truthy()),

            Expr::Add(l, r) => {
                let lv = self.value(l);
                let rv = self.value(r);
                // If either side is a non-numeric string, concatenate
                let text = |v: &Value| match v {
                    Value::Str(s) | Value::Nested(s) => s.parse::<f64>().is_err(),
                    _ => false,
                };
                if text(&lv) || text(&rv) {
                    let (mut joined, end) = (lv.into_text(), rv.into_text());
                    if !self.limits.may_make(joined.len() + end.len()) {
                        return Value::Nil;
                    }
                    joined.push_str(&end);
                    return Value::Str(joined);
                }
                if self.index_filter {
                    return match (lv.number(), rv.number()) {
                        (Some(a), Some(b)) => Value::Num(a + b),
                        _ => Value::Nil,
                    };
                }
                Value::Num(lv.as_num() + rv.as_num())
            }
            Expr::Sub(l, r) => self.arithmetic(l, r, |a, b| Some(a - b)),
            Expr::Mul(l, r) => self.arithmetic(l, r, |a, b| Some(a * b)),
            // As a double divides: by zero, infinity or NaN.
            Expr::Div(l, r) => self.arithmetic(l, r, |a, b| Some(a / b)),
            Expr::Mod(l, r) => self.arithmetic(l, r, |a, b| (b != 0.0).then_some(a % b)),
            Expr::Pow(l, r) => self.arithmetic(l, r, |a, b| Some(a.powf(b))),

            Expr::Compare(how, l, r) => Value::Bool(self.compare(*how, l, r, false)),
            Expr::CompareLoosely(how, l, r) => Value::Bool(self.compare(*how, l, r, true)),

            // Short-circuit: if left settles it, don't eval right
            Expr::And(l, r) => Value::Bool(self.value(l).is_truthy() && self.value(r).is_truthy()),
            Expr::Or(l, r) => Value::Bool(self.value(l).is_truthy() || self.value(r).is_truthy()),

            Expr::Call(name, args) => self.call(name.as_str(), args),
        }
    }

    fn arithmetic(&self, l: &Expr, r: &Expr, f: impl Fn(f64, f64) -> Option<f64>) -> Value {
        let (lv, rv) = (self.value(l), self.value(r));
        let result = if self.index_filter {
            match (lv.number(), rv.number()) {
                (Some(a), Some(b)) => f(a, b),
                _ => None,
            }
        } else {
            f(lv.as_num(), rv.as_num())
        };
        result.map_or(Value::Nil, Value::Num)
    }

    /// Two texts compare as texts, byte by byte. If either side is a number,
    /// both are compared as numbers: a text that reads as none is equal to no
    /// number, and neither below nor above one.
    ///
    /// `loosely` is how releases up to 1.3.0 compared in an index's `FILTER`:
    /// two texts that read as numbers as numbers too, and no order between
    /// others.
    fn compare(&self, how: Compare, l: &Expr, r: &Expr, loosely: bool) -> bool {
        use std::cmp::Ordering;
        let side = |expr: &Expr| {
            let v = self.value(expr);
            match (&v, expr) {
                (Value::Str(s), Expr::Field(name))
                    if self.index_filter && !loosely && (self.numeric)(name) =>
                {
                    s.parse::<f64>().map_or(v, Value::Num)
                }
                _ => v,
            }
        };
        let (lv, rv) = (side(l), side(r));
        if self.index_filter && (matches!(lv, Value::Nil) || matches!(rv, Value::Nil)) {
            return false;
        }
        let texts = match (&lv, &rv) {
            (Value::Str(a), Value::Str(b)) if !loosely => Some(a.cmp(b)),
            _ => None,
        };
        if let Compare::Eq | Compare::Ne = how {
            let same = texts.map_or_else(|| lv.same_as(&rv), Ordering::is_eq);
            return same == (how == Compare::Eq);
        }
        let order = texts.or_else(|| {
            let number = |v: &Value| match v {
                // A field that a row does not hold is 0 beside a number.
                Value::Nil if !self.index_filter => Some(0.0),
                v => v.number(),
            };
            number(&lv)?.partial_cmp(&number(&rv)?)
        });
        order.is_some_and(|order| match how {
            Compare::Lt => order.is_lt(),
            Compare::Le => order.is_le(),
            Compare::Gt => order.is_gt(),
            _ => order.is_ge(),
        })
    }
}

// ── Built-in functions ────────────────────────────────────────────────────────

impl Eval<'_> {
    fn call(&self, name: &str, args: &[Expr]) -> Value {
        // Every argument once: a call within a call within a call is evaluated
        // in as many steps as it has parts.
        let eargs: Vec<Value> = args.iter().map(|a| self.value(a)).collect();
        self.limits.handle(
            eargs
                .iter()
                .map(|v| match v {
                    Value::Str(s) => s.len(),
                    _ => 0,
                })
                .sum(),
        );
        if self.limits.stop.get().is_some() {
            return Value::Nil;
        }

        match name {
            // String functions
            "upper" => Value::Str(
                eargs
                    .first()
                    .map(|v| v.as_str().to_uppercase())
                    .unwrap_or_default(),
            ),
            "lower" => Value::Str(
                eargs
                    .first()
                    .map(|v| v.as_str().to_lowercase())
                    .unwrap_or_default(),
            ),
            // In bytes, of a value of any bytes too (`key_bytes::text_of`).
            "strlen" | "length" => Value::Num(
                eargs
                    .first()
                    .map(|v| crate::key_bytes::bytes_of(&v.as_str()).len() as f64)
                    .unwrap_or(0.0),
            ),

            "startswith" => {
                let s = eargs.first().map(|v| v.as_str()).unwrap_or_default();
                let prefix = eargs.get(1).map(|v| v.as_str()).unwrap_or_default();
                Value::Bool(s.starts_with(&prefix))
            }
            "contains" => {
                let s = eargs.first().map(|v| v.as_str()).unwrap_or_default();
                let needle = eargs.get(1).map(|v| v.as_str()).unwrap_or_default();
                Value::Bool(s.contains(&needle))
            }

            "split_part" => {
                // split_part(str, sep, n) — 1-indexed like Redis
                let s = eargs.first().map(|v| v.as_str()).unwrap_or_default();
                let sep = eargs.get(1).map(|v| v.as_str()).unwrap_or_default();
                let n = eargs.get(2).map(|v| v.as_num() as usize).unwrap_or(1);
                Value::Str(
                    s.split(&sep)
                        .nth(n.saturating_sub(1))
                        .unwrap_or("")
                        .to_string(),
                )
            }

            "substr" => {
                // substr(str, offset, len) — 0-indexed
                let s = eargs.first().map(|v| v.as_str()).unwrap_or_default();
                let offset = eargs.get(1).map(|v| v.as_num() as usize).unwrap_or(0);
                let len = eargs
                    .get(2)
                    .map(|v| v.as_num() as usize)
                    .unwrap_or(usize::MAX);
                Value::Str(s.chars().skip(offset).take(len).collect())
            }

            "ltrim" | "rtrim" => {
                let s = eargs.first().map(|v| v.as_str()).unwrap_or_default();
                if name == "ltrim" {
                    Value::Str(s.trim_start().to_string())
                } else {
                    Value::Str(s.trim_end().to_string())
                }
            }

            "trim" => Value::Str(
                eargs
                    .first()
                    .map(|v| v.as_str().trim().to_string())
                    .unwrap_or_default(),
            ),

            // Math functions
            "abs" => Value::Num(eargs.first().map(|v| v.as_num().abs()).unwrap_or(0.0)),
            "ceil" => Value::Num(eargs.first().map(|v| v.as_num().ceil()).unwrap_or(0.0)),
            "floor" => Value::Num(eargs.first().map(|v| v.as_num().floor()).unwrap_or(0.0)),
            "round" => Value::Num(eargs.first().map(|v| v.as_num().round()).unwrap_or(0.0)),
            "log2" => Value::Num(eargs.first().map(|v| v.as_num().log2()).unwrap_or(0.0)),
            "log" => Value::Num(eargs.first().map(|v| v.as_num().ln()).unwrap_or(0.0)),
            "sqrt" => Value::Num(eargs.first().map(|v| v.as_num().sqrt()).unwrap_or(0.0)),
            "exp" => Value::Num(eargs.first().map(|v| v.as_num().exp()).unwrap_or(0.0)),
            "pow" => {
                let base = eargs.first().map(|v| v.as_num()).unwrap_or(0.0);
                let exp = eargs.get(1).map(|v| v.as_num()).unwrap_or(1.0);
                Value::Num(base.powf(exp))
            }

            // Type / existence functions
            "exists" => {
                // exists(@field) — true if field is present and non-nil
                Value::Bool(!matches!(eargs.first(), None | Some(Value::Nil)))
            }
            "isnum" | "isnumeric" => {
                let v = eargs.first().map(|v| v.as_str()).unwrap_or_default();
                Value::Bool(v.parse::<f64>().is_ok())
            }

            // Conditional
            "if" | "case" => {
                // if(cond, then, else); `case` is Redis's name for it
                let cond = eargs.first().map(|v| v.is_truthy()).unwrap_or(false);
                if cond {
                    eargs.get(1).cloned().unwrap_or(Value::Nil)
                } else {
                    eargs.get(2).cloned().unwrap_or(Value::Nil)
                }
            }

            // Type conversion
            "tostring" | "to_str" => match eargs.into_iter().next() {
                Some(v) => Value::Str(v.as_str()),
                None => Value::Str(String::new()),
            },
            "tonumber" | "to_number" => match eargs.into_iter().next() {
                Some(v) => Value::Num(v.as_num()),
                None => Value::Num(0.0),
            },
            "tointeger" => match eargs.into_iter().next() {
                Some(v) => Value::Num(v.as_num().trunc()),
                None => Value::Num(0.0),
            },

            // Formatting — basic printf-style: %s, %d, %f
            "format" => self.format(&eargs, false),
            FORMAT_1_3_0 => self.format(&eargs, true),
            "geodistance" => {
                // geodistance(lat1, lon1, lat2, lon2) → meters between two points
                // using the Haversine formula on Redis's geo-sphere of radius
                // 6_372_797.560856 m. Returns Nil if any argument is missing
                // or non-numeric.
                //
                // The formula:
                //   a = sin²(Δlat/2) + cos(lat1) · cos(lat2) · sin²(Δlon/2)
                //   c = 2 · atan2(√a, √(1−a))
                //   d = R · c
                //
                // Inputs are degrees, converted to radians inside the function.

                if eargs.len() < 4 {
                    return Value::Nil;
                }
                let lat1 = eargs[0].as_num();
                let lon1 = eargs[1].as_num();
                let lat2 = eargs[2].as_num();
                let lon2 = eargs[3].as_num();

                // Validate ranges. Real Redis returns NaN for out-of-range
                // coordinates; we return Nil so the row's field is empty rather
                // than the literal "NaN" string.
                if !(-90.0..=90.0).contains(&lat1)
                    || !(-90.0..=90.0).contains(&lat2)
                    || !(-180.0..=180.0).contains(&lon1)
                    || !(-180.0..=180.0).contains(&lon2)
                {
                    return Value::Nil;
                }

                const EARTH_RADIUS_M: f64 = 6_372_797.560856;
                let to_rad = |d: f64| d * std::f64::consts::PI / 180.0;

                let phi1 = to_rad(lat1);
                let phi2 = to_rad(lat2);
                let d_phi = to_rad(lat2 - lat1);
                let d_lambda = to_rad(lon2 - lon1);

                let a = (d_phi / 2.0).sin().powi(2)
                    + phi1.cos() * phi2.cos() * (d_lambda / 2.0).sin().powi(2);
                let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
                Value::Num(EARTH_RADIUS_M * c)
            }

            "timefmt" => {
                // timefmt(timestamp, format) → formatted timestamp string
                //
                // timestamp is seconds since Unix epoch. format defaults to
                // ISO 8601 UTC ("%FT%TZ") when omitted. Returns Nil for
                // negative or absurdly-large timestamps that can't be
                // represented as DateTime.
                //
                // We support the common strftime specifiers manually rather
                // than pulling in chrono — the Redis subset is small (FT, T,
                // F, Y, m, d, H, M, S, j, p, A, B), and we don't need locale
                // handling. This keeps the dependency footprint small and
                // makes the formatter's behaviour predictable across builds.

                let ts = eargs.first().map(|v| v.as_num()).unwrap_or(0.0);
                if !ts.is_finite() {
                    return Value::Nil;
                }

                // Default format matches Redis: ISO 8601 UTC with 'Z' suffix.
                let fmt = eargs
                    .get(1)
                    .map(|v| v.as_str())
                    .unwrap_or_else(|| "%FT%TZ".to_string());

                match crate::commands::strftime::format_unix_seconds(ts as i64, &fmt) {
                    Some(s) => Value::Str(s),
                    None => Value::Nil,
                }
            }

            // Anything unknown → Nil (safe default, won't crash)
            _ => Value::Nil,
        }
    }

    /// `format`; `bytes` as [`FORMAT_1_3_0`] made it.
    fn format(&self, eargs: &[Value], bytes: bool) -> Value {
        let fmt = eargs.first().map(|v| v.as_str()).unwrap_or_default();
        let fmt = if bytes {
            fmt.bytes().map(char::from).collect()
        } else {
            fmt
        };
        let mut result = String::new();
        let mut arg_idx = 1usize;
        let mut chars = fmt.chars();
        while let Some(c) = chars.next() {
            if c != '%' {
                result.push(c);
                continue;
            }
            let Some(kind) = chars.next() else {
                result.push('%');
                break;
            };
            let arg = eargs.get(arg_idx).unwrap_or(&Value::Nil);
            let piece = match kind {
                's' => arg.as_str(),
                'd' => format!("{}", arg.as_num() as i64),
                'f' => format!("{:.6}", arg.as_num()),
                'g' => format!("{}", arg.as_num()),
                '%' => {
                    result.push('%');
                    continue;
                }
                other => {
                    result.push('%');
                    result.push(other);
                    continue;
                }
            };
            if !self.limits.may_make(result.len() + piece.len()) {
                return Value::Nil;
            }
            result.push_str(&piece);
            arg_idx += 1;
        }
        Value::Str(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `expr` is worth over no row.
    fn worth(expr: &str) -> Value {
        eval(
            &parse(expr).unwrap_or_else(|e| panic!("{expr}: {e}")),
            &AHashMap::new(),
        )
    }

    #[test]
    fn a_string_is_read_to_its_own_unescaped_quote() {
        for (expr, text) in [
            (r#""a\"b""#, r#"a"b"#),
            (r#""a\'b""#, "a'b"),
            (r"'a\'b'", "a'b"),
            (r#"'a"b'"#, r#"a"b"#),
            (r#""it's""#, "it's"),
            (r#""a\\b""#, r"a\b"),
            (r#""a\\""#, r"a\"),
            (r#""a\\\"b""#, r#"a\"b"#),
            (r#""a\b\n""#, r"a\b\n"),
            (r#""\$a\*\ \_""#, "$a* _"),
            (r#""\é日本""#, r"\é日本"),
            ("''", ""),
            // The only quotes to come are escaped: the last of them.
            (r#""a\""#, r"a\"),
            (r#""a\"b\""#, r#"a"b\"#),
            (r"'\'", r"\"),
            // Read once: what a string holds is not an expression.
            (r#""@n || 1""#, "@n || 1"),
            (r#""zz\" || \"1""#, r#"zz" || "1"#),
            ("'$US'", "$US"),
        ] {
            assert_eq!(worth(expr), Value::Str(text.into()), "{expr}");
        }
        // Each string ends where it ends, whatever comes after it.
        for expr in [
            r#""a\\" == 'a\\'"#,
            r#"upper("a\\") == "A\\""#,
            r#"'x' != "x\"" && contains('a"b', "\"")"#,
        ] {
            assert!(worth(expr).is_truthy(), "{expr}");
        }
    }

    /// Any text, with its quotes and backslashes escaped, is itself in quotes
    /// of either kind, beside whatever is around it.
    #[test]
    fn escaped_text_is_itself_in_a_string() {
        let parts = [
            "\\", "\"", "'", "a", " ", "||", "1", "$", "é", "n", ")", "*",
        ];
        let mut seed = 7u64;
        let mut next = move |n: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % n
        };
        for _ in 0..20_000 {
            let text: String = (0..next(8)).map(|_| parts[next(parts.len())]).collect();
            for quote in ['"', '\''] {
                let held = text
                    .replace('\\', r"\\")
                    .replace(quote, &format!("\\{quote}"));
                let expr = format!("{quote}{held}{quote}");
                assert_eq!(worth(&expr), Value::Str(text.clone()), "{expr}");
                let expr = format!("({expr} == 'zz') || {quote}zz{quote} == {expr}");
                assert!(!worth(&expr).is_truthy(), "{expr}");
            }
        }
    }

    #[test]
    fn the_whole_of_an_expression_is_read_or_it_is_refused() {
        for (expr, error) in [
            ("", "Syntax error at offset 0 near ''"),
            (r#"@t == "US"#, r#"Syntax error at offset 6 near '"US'"#),
            ("@t == 'US", "Syntax error at offset 6 near ''US'"),
            ("@t == US)", "Syntax error at offset 8 near ')'"),
            (r#""a" "b""#, r#"Syntax error at offset 4 near '"b"'"#),
            ("@t == $p", "Syntax error at offset 6 near '$p'"),
            ("1 # 2", "Syntax error at offset 2 near '# 2'"),
            ("1 é", "Syntax error at offset 2 near 'é'"),
            ("@a.b", "Syntax error at offset 2 near '.b'"),
            ("@", "Syntax error at offset 0 near '@'"),
            ("1.2.3", "Syntax error at offset 0 near '1.2.3'"),
            ("1e", "Syntax error at offset 0 near '1e'"),
            ("@n = 5", "Syntax error at offset 3 near '= 5'"),
            ("@n ==", "Syntax error at offset 5 near ''"),
            ("== 5", "Syntax error at offset 0 near '== 5'"),
            ("(1", "Syntax error at offset 2 near ''"),
            ("()", "Syntax error at offset 1 near ')'"),
            ("1 2", "Syntax error at offset 2 near '2'"),
            ("1,2", "Syntax error at offset 1 near ',2'"),
            ("@n == 5 and 1", "Syntax error at offset 8 near 'and 1'"),
            (r#"upper("a""#, "Syntax error at offset 9 near ''"),
            (r#"upper("a",)"#, "Syntax error at offset 10 near ')'"),
            ("nosuch(1)", "Unknown function name 'nosuch'"),
            ("upper()", "Function 'upper' expects 1 arguments, but got 0"),
            ("abs(1, 2)", "Function 'abs' expects 1 arguments, but got 2"),
            (
                "if(1)",
                "Function 'if' expects at least 2 arguments, but got 1",
            ),
        ] {
            assert_eq!(parse(expr).err().as_deref(), Some(error), "{expr}");
        }
    }

    #[test]
    fn operators_are_read_as_redis_reads_them() {
        for (expr, number) in [
            ("2^3", 8.0),
            ("2^3^2", 512.0),
            ("2*3^2", 18.0),
            ("2^-1", 0.5),
            ("-2^2", 4.0),
            ("+1", 1.0),
            ("1 + +1", 2.0),
            ("1 - -1", 2.0),
            ("1--1", 2.0),
            ("case(0, 1, 2)", 2.0),
        ] {
            assert_eq!(worth(expr).as_num(), number, "{expr}");
        }
        for expr in ["5 === 5", "1 =< 2", "1 ||| 0", "1 &&& 1", "1 > = 0", "!0"] {
            assert!(worth(expr).is_truthy(), "{expr}");
        }
        assert_eq!(worth("format('é%s', 'ü')"), Value::Str("éü".into()));
    }

    #[test]
    fn a_field_name_holds_what_is_escaped_in_it() {
        for (expr, name) in [
            ("@a_1", "a_1"),
            ("@a-b", "a-b"),
            (r"@a\.b", "a.b"),
            (r"@a\ b\-", "a b-"),
            ("@é日", "é日"),
        ] {
            assert!(
                matches!(parse(expr), Ok(Expr::Field(field)) if field == name),
                "{expr}"
            );
        }
        // A `-` after the name is a minus.
        assert!(matches!(parse("@n- 1"), Ok(Expr::Sub(..))));
    }

    /// An index's expression from a release that read strings to the next `"`
    /// is read as it was there, if it is none by today's rules.
    #[test]
    fn a_stored_expression_of_an_earlier_release_is_read() {
        let row = AHashMap::from_iter([("t".to_string(), r"a\".to_string())]);
        for expr in [
            r#"@t == "a\" || @t == "b""#,
            r#"@t == "a\"#,
            r#"nosuch(@t) || @t == "a\""#,
            "1.2.3 || @t",
        ] {
            let ast = parse_stored(expr).unwrap_or_else(|e| panic!("{expr}: {e}"));
            assert!(eval(&ast, &row).is_truthy(), "{expr}");
        }
        // A name that ends in `-`, a string with a backslash, and `case`.
        let row = |name: &str, value: &str| AHashMap::from_iter([(name.into(), value.into())]);
        let holds = |expr: &str, name: &str, value: &str| {
            let ast = parse_stored(expr).unwrap_or_else(|e| panic!("{expr}: {e}"));
            eval(&ast, &row(name, value)).is_truthy()
        };
        assert!(holds("@n- == 5", "n-", "5"));
        assert!(holds(r#"@t == "a\-b""#, "t", r"a\-b"));
        assert!(!holds(r#"@t == "a\-b""#, "t", "a-b"));
        assert!(holds(r#"!case(@t, 1, 1)"#, "t", "1"));
        assert!(holds(r#"@t == "100""#, "t", "1e2"));
        assert!(!holds(r#"@t < "b""#, "t", "a"));
        // What 1.3.0 refused is read by today's rules.
        assert!(holds(r"@t == 'a\-b'", "t", "a-b"));
        assert!(holds("@t < 'b'", "t", "a"));
        assert!(parse(r#"@t == "a\" || @t == "b""#).is_err());
        assert!(parse_stored("@t == 1 2").is_err());
        assert!(parse_stored("'a").is_err());
    }

    #[test]
    fn an_expression_that_nests_too_deep_or_runs_too_long_is_refused() {
        assert!(parse("((1+2))*-3").is_ok());
        assert!(parse(&format!("{}1{}", "(".repeat(63), ")".repeat(63))).is_ok());
        for one in ["(", "-", "+", "!", "2^", "abs(", "1+("] {
            let deep = one.repeat(100_000);
            assert!(parse(&deep).is_err());
            assert!(parse_stored(&deep).is_err());
            // Few enough parts, too deep all the same.
            assert_eq!(
                parse(&one.repeat(200)).err().as_deref(),
                Some("Syntax error: the expression nests too deep"),
                "{one}"
            );
        }
        let long = vec!["1"; 100_000].join("+");
        assert!(parse(&long).is_err());
    }

    /// An index's expression is marked where it is kept if 1.3.0 would read it
    /// as something else, and only then; read back, it is what was given.
    #[test]
    fn an_expression_is_stored_so_that_it_reads_back_the_same() {
        for (expr, marked) in [
            (r#"@status == "published" && @views >= 50"#, false),
            (r#"contains(@t, "a") || -@n * 2 < 3"#, false),
            ("@t == 'US'", false),
            ("format('%s', @t) != 'x'", false),
            (r#"@t == "a\-b""#, true),
            (r#"@t == "100""#, true),
            (r#"@t < "b""#, true),
            ("@a == @b", true),
            ("case(@n, 1, 0)", true),
            (r#"format("é%s", @t) == "éa""#, true),
        ] {
            let stored = to_store(expr);
            assert_eq!(stored != expr, marked, "{expr}");
            assert_eq!(parse_stored(&stored), parse(expr), "{expr}");
            assert_eq!(as_given(&stored), expr);
            assert_eq!(
                parse_as(&stored, Reading::Stored).is_err(),
                marked || expr.contains('\'')
            );
        }
        assert!(parse(&format!("{MARK}1")).is_err());
    }

    #[test]
    fn two_texts_compare_as_texts_and_a_number_with_numbers() {
        let row: AHashMap<String, String> = AHashMap::from_iter([
            ("t".into(), "100".into()),
            ("v".into(), "US".into()),
            ("n".into(), number_value(100.0)),
        ]);
        for (expr, holds) in [
            (r#"@t == "100""#, true),
            (r#"@t == "1e2""#, false),
            (r#"@t != "100.0""#, true),
            (r#"@t < "9""#, true),
            ("@t < 9", false),
            ("@t == 100.0", true),
            (r#"@n == "1e2""#, true),
            (r#"@n < "9""#, false),
            (r#"@v < "V""#, true),
            (r#"@v >= "V""#, false),
            (r#"@v <= "US""#, true),
            (r#"@v > "U""#, true),
            // A text that is no number is on no side of one.
            ("@v < 5", false),
            ("@v >= 0", false),
            ("@v == 0", false),
            ("@v != 0", true),
            (r#"upper(@t) == "1e2""#, false),
            (r#"floor(@t) == "1e2""#, true),
            (r#"to_str(@n) < "9""#, true),
            ("(1 == 1) == '1'", true),
        ] {
            assert_eq!(
                eval(&parse(expr).unwrap(), &row).is_truthy(),
                holds,
                "{expr}"
            );
        }
    }

    /// Every part of an expression is evaluated once, however deep it is.
    #[test]
    fn a_nested_call_is_evaluated_once() {
        let calls = Cell::new(0);
        for (open, close) in [
            ("exists(", ")"),
            ("if(", ",1,2)"),
            ("if(1,", ",2)"),
            ("case(0,1,", ")"),
            ("format('%s',", ")"),
            ("!(", ")"),
            ("(1 && ", ")"),
            ("(0 || ", ")"),
            ("('a' + ", ")"),
            ("(1 == ", ")"),
        ] {
            let expr = format!("{}@x{}", open.repeat(30), close.repeat(30));
            let expr = parse(&expr).unwrap_or_else(|e| panic!("{open}: {e}"));
            calls.set(0);
            eval_index_filter(
                &expr,
                &|_| {
                    calls.set(calls.get() + 1);
                    Value::Str("x".into())
                },
                &|_| false,
            );
            assert_eq!(calls.get(), 1, "{open}");
        }
    }

    #[test]
    fn the_texts_a_query_makes_are_bounded() {
        let grow = |expr: &str, steps: usize, rows: usize, len: usize| {
            let expr = parse(expr).unwrap();
            let limits = Limits::new(None);
            let row = || AHashMap::from_iter([("q".to_string(), "x".repeat(len))]);
            let mut rows: Vec<AHashMap<String, String>> = (0..rows).map(|_| row()).collect();
            for _ in 0..steps {
                for row in &mut rows {
                    let Some(value) = eval_row(&expr, row, &limits) else {
                        return limits.stopped();
                    };
                    row.insert("q".into(), value.row_string());
                }
            }
            None
        };
        assert_eq!(grow("@q + @q", 60, 1, 1), Some(Stop::TooLarge));
        assert_eq!(
            grow("format('%s%s', @q, @q)", 60, 1, 1),
            Some(Stop::TooLarge)
        );
        assert_eq!(grow("@q + @q", 24, 1000, 1), Some(Stop::TooLarge));
        let many = vec!["@q"; 500].join("+");
        assert_eq!(grow(&many, 2, 1, 1000), None);
        assert_eq!(grow(&many, 3, 1, 1000), Some(Stop::TooLarge));
        // Copies, and fields put together, are not growth.
        assert_eq!(grow("format('<%s>', upper(@q))", 1, 300, 1 << 20), None);
    }

    /// The deadline holds within one row.
    #[test]
    fn a_row_with_large_texts_stops_at_the_deadline() {
        let row = AHashMap::from_iter([("q".to_string(), "x".repeat(1 << 20))]);
        let expr = vec!["contains(upper(lower(@q)), 'y')"; 60].join(" || ");
        let limits = Limits::new(Some(std::time::Instant::now()));
        assert_eq!(eval_row(&parse(&expr).unwrap(), &row, &limits), None);
        assert_eq!(limits.stopped(), Some(Stop::Late));
    }

    #[test]
    fn a_text_that_begins_as_a_mark_stays_a_text() {
        for text in ["\u{2}0000000000000000", "\u{3}x", "\u{1}[1]", "\u{3}\u{2}"] {
            let mut row = AHashMap::from_iter([("t".to_string(), escaped(text).into_owned())]);
            for expr in ["@t", "'' + @t", "format('%s', @t)"] {
                let value = eval(&parse(expr).unwrap(), &row).row_string();
                row.insert("q".into(), value);
                assert_eq!(text_of(&row["q"]), text, "{expr}");
                assert!(eval(&parse("@q == @t").unwrap(), &row).is_truthy());
            }
        }
        // A list a reducer made stays a list.
        let row = AHashMap::from_iter([("l".to_string(), "\u{1}[\"a\"]".to_string())]);
        assert!(is_nested(&eval(&parse("@l").unwrap(), &row).row_string()));
    }
}
