// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tokens of a script, read one at a time; whether a `/`
//! starts a regular expression or divides is decided from the token before
//! it, as a parser would.

use ranger::prelude::*;
use crate::jsstr;

pub const T_EOF: int = 0;
pub const T_NUM: int = 1;
pub const T_STR: int = 2;
pub const T_IDENT: int = 3;
pub const T_PUNCT: int = 4;
pub const T_TEMPLATE: int = 5;
pub const T_REGEX: int = 6;
pub const T_PRIVATE: int = 7;

pub struct Tok {
    pub kind: int,
    pub text: String,
    pub num: double,
    /// a line break before this token (automatic semicolons, `return`)
    pub nl: bool,
    pub line: int,
    /// a template's or a regular expression's extra (Lexer.xs), -1 for
    /// none: most tokens have none, and the token stays small
    pub x: int,
    /// an identifier written with an escape, or a string with an octal
    /// escape: not a keyword
    pub escaped: bool,
    /// where the token starts and ends in the source (chars)
    pub start: int,
    pub end: int,
    /// a punctuator's index (Lexer.punct_text) when the lexer is `lean`:
    /// its text is then left empty; -1 otherwise
    pub punct: int,
}

impl Lexer {
    /// Punctuator `ki`'s text (Tok.punct).
    pub fn punct_text(&self, ki: int) -> String {
        self.puncts[ki as usize].clone()
    }
}

impl Tok {
    fn new(kind: int, line: int, nl: bool) -> Tok {
        Tok {
            kind: kind,
            text: String::new(),
            num: 0.0,
            nl: nl,
            line: line,
            x: -1,
            escaped: false,
            start: -1,
            end: -1,
            punct: -1,
        }
    }
}

/// What a template or a regular expression token has besides its text.
pub struct TokX {
    /// a template: the cooked strings around the substitutions
    pub parts: Vec<String>,
    /// a template: the source text of each `${…}`
    pub exprs: Vec<String>,
    /// a template: the raw strings, and whether each cooked string is
    /// valid (an invalid escape is allowed in a tagged template only)
    pub raws: Vec<String>,
    pub cooked_ok: Vec<bool>,
    /// a regular expression: its flags
    pub flags: String,
}

impl TokX {
    pub fn new() -> TokX {
        TokX { parts: Vec::new(), exprs: Vec::new(), raws: Vec::new(), cooked_ok: Vec::new(), flags: String::new() }
    }
}

/// A lexer for `src` (CEr reads no JSX: `jsx` and its names are not used).
pub fn lexer_for(src: &str, _jsx: bool, _factory: &str, _fragment: &str) -> Lexer {
    Lexer::new(src)
}

pub struct Lexer {
    /// the tokens' extras (Tok.x)
    pub xs: Vec<TokX>,
    /// the source's characters, as numbers (a `char` is a string in C++ and
    /// JavaScript, one for each character)
    src: Vec<i32>,
    pos: int,
    line: int,
    pub error: String,
    /// what the previous token allows a `/` to be
    regex_ok: bool,
    /// the previous token is `if`, `while`, `for` or `with`
    kw: bool,
    /// the open parentheses: whether each follows `if`, `while`, `for` or
    /// `with`, after whose `)` a `/` starts a regular expression
    parens: Vec<bool>,
    /// the punctuators (puncts)
    puncts: Vec<String>,
    /// per ASCII character, the punctuators that start with it: the first's
    /// index + 1 (0 none), and per punctuator the next one's
    punct_head: Vec<i32>,
    punct_next: Vec<i32>,
    /// where a host's compile began (CErXes' lexer checks the stack from
    /// it; this one reads a substitution as text and does not recurse)
    pub sp0: int,
    /// punctuators by index (Tok.punct), without text
    pub lean: bool,
}

/// The next token (pcomp reads them one at a time); after the last, or
/// after an error (`error`), T_EOF.
pub fn next_tok(lx: &mut Lexer) -> Tok {
    lx.read_tok()
}

/// A string's characters as numbers.
#[ranger::target(cpp)]
fn codes_of(s: &str) -> Vec<i32> {
    let v: Vec<i32> = ranger::native!(
        rust: Vec::new(),
        cpp: "r_to_chars({s})",
    );
    v
}

#[ranger::target(rust, es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
fn codes_of(s: &str) -> Vec<i32> {
    let mut v: Vec<i32> = Vec::with_capacity(s.len());
    for c in s.chars() {
        v.push(c as i32);
    }
    v
}

/// id_wide of a character past ASCII given by its code.
fn char_wide(c: int, start: bool) -> bool {
    match char::from_u32(c as u32) {
        Some(ch) => crate::regex::id_wide(ch, start),
        None => false,
    }
}

fn wide_space(c: int) -> bool {
    match char::from_u32(c as u32) {
        Some(ch) => ch.is_whitespace(),
        None => false,
    }
}

fn is_id_start(c: int) -> bool {
    if (c as int) < 128 {
        return (c >= b'a' as int && c <= b'z' as int) || (c >= b'A' as int && c <= b'Z' as int) || c == b'_' as int || c == b'$' as int;
    }
    char_wide(c, true)
}

fn is_id_part(c: int) -> bool {
    if (c as int) < 128 {
        return (c >= b'a' as int && c <= b'z' as int) || (c >= b'A' as int && c <= b'Z' as int) || (c >= b'0' as int && c <= b'9' as int) || c == b'_' as int || c == b'$' as int;
    }
    c == 0x200c || c == 0x200d || char_wide(c, false)
}

fn is_digit(c: int) -> bool {
    c >= b'0' as int && c <= b'9' as int
}

fn hex_val(c: int) -> int {
    if c >= b'0' as int && c <= b'9' as int {
        return (c as int) - 48;
    }
    if c >= b'a' as int && c <= b'f' as int {
        return (c as int) - 87;
    }
    if c >= b'A' as int && c <= b'F' as int {
        return (c as int) - 55;
    }
    -1
}

/// Where the punctuators of one character start in `puncts`.
const PUNCT_ONE: usize = 33;

/// The ASCII characters [from, to) of `v` as text.
#[ranger::target(cpp)]
fn ascii_text(v: &Vec<i32>, from: int, to: int) -> String {
    let r: String = ranger::native!(rust: String::new(), cpp: "std::string({v}.begin() + {from}, {v}.begin() + {to})");
    r
}

#[ranger::target(rust, es6, python, go, java7, kotlin, csharp, dart, scala, php, swift6)]
fn ascii_text(v: &Vec<i32>, from: int, to: int) -> String {
    let mut s = String::new();
    let mut i = from;
    while i < to {
        jsstr::push_cp(&mut s, v[i as usize] as int);
        i += 1;
    }
    s
}

/// Punctuators, longest first so the scan takes the longest match.
fn puncts() -> Vec<String> {
    let list = vec![
        ">>>=", "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=", "<=", ">=",
        "&&", "||", "??", "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>", "**", "{", "}",
        "(", ")", "[", "]", ";", ",", "<", ">", "+", "-", "*", "/", "%", "&", "|", "^", "!", "~", "?", ":", "=", ".",
        "@", "#",
    ];
    let mut out: Vec<String> = Vec::new();
    for p in list {
        out.push(String::from(p));
    }
    out
}

/// Keywords after which a `/` starts a regular expression.
fn regex_after_word(w: &str) -> bool {
    w == "return"
        || w == "typeof"
        || w == "instanceof"
        || w == "in"
        || w == "of"
        || w == "new"
        || w == "delete"
        || w == "void"
        || w == "throw"
        || w == "case"
        || w == "do"
        || w == "else"
        || w == "yield"
        || w == "await"
}

/// A lone surrogate escape (\uD83D) keeps its unit (jsstr::push_cp).
pub fn push_code_point(out: &mut String, cp: int) {
    crate::jsstr::push_code(out, cp);
}

impl Lexer {
    pub fn new(src: &str) -> Lexer {
        let mut lx = Lexer { xs: Vec::new(), src: codes_of(src), pos: 0, line: 1, error: String::new(), regex_ok: true, kw: false, parens: Vec::new(), puncts: puncts(), punct_head: Vec::new(), punct_next: Vec::new(), sp0: 0, lean: false };
        lx.index_puncts();
        // a hashbang line at the very start is a comment
        if lx.src.len() >= 2 && lx.src[0] as int == b'#' as int && lx.src[1] as int == b'!' as int {
            while (lx.pos as usize) < lx.src.len() && lx.src[lx.pos as usize] as int != b'\n' as int && lx.src[lx.pos as usize] as int != b'\r' as int {
                lx.pos += 1;
            }
        }
        lx
    }

    fn at(&self, i: int) -> int {
        if i < 0 || i >= self.src.len() as int {
            return 0;
        }
        self.src[i as usize] as int
    }

    fn cur(&self) -> int {
        self.at(self.pos)
    }

    fn fail(&mut self, msg: &str) {
        if self.error.is_empty() {
            self.error = format!("SyntaxError: {} (line {})", msg, self.line);
        }
    }

    /// Skips spaces and comments; true when a line break was passed.
    fn skip_space(&mut self) -> bool {
        let mut nl = self.pos == 0;
        let n = self.src.len() as int;
        while self.pos < n {
            let c = self.cur();
            if c == b'\n' as int || c == b'\r' as int || c == 0x2028 || c == 0x2029 {
                nl = true;
                if c == b'\n' as int {
                    self.line += 1;
                }
                self.pos += 1;
            } else if c == b' ' as int || c == b'\t' as int || c == 0xb || c == 0xc || c == 0xa0 || c == 0xfeff || (c > 127 && wide_space(c)) {
                self.pos += 1;
            } else if c == b'/' as int && self.at(self.pos + 1) == b'/' as int {
                while self.pos < n && self.cur() != b'\n' as int && self.cur() != b'\r' as int {
                    self.pos += 1;
                }
            } else if c == b'/' as int && self.at(self.pos + 1) == b'*' as int {
                self.pos += 2;
                let mut closed = false;
                while self.pos < n {
                    if self.cur() == b'*' as int && self.at(self.pos + 1) == b'/' as int {
                        self.pos += 2;
                        closed = true;
                        break;
                    }
                    if self.cur() == b'\n' as int {
                        nl = true;
                        self.line += 1;
                    }
                    self.pos += 1;
                }
                if !closed {
                    self.fail("unterminated comment");
                }
            } else if (c == b'<' as int && self.at(self.pos + 1) == b'!' as int && self.at(self.pos + 2) == b'-' as int && self.at(self.pos + 3) == b'-' as int) || (nl && c == b'-' as int && self.at(self.pos + 1) == b'-' as int && self.at(self.pos + 2) == b'>' as int) {
                // an HTML-like comment, as a script allows
                while self.pos < n && self.cur() != b'\n' as int {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
        nl
    }

    pub fn tokenize(&mut self) -> Vec<Tok> {
        let mut toks: Vec<Tok> = Vec::new();
        loop {
            let t = self.read_tok();
            let k = t.kind;
            if k == T_EOF && !self.error.is_empty() {
                break;
            }
            grow_toks(&mut toks);
            toks.push(t);
            if k == T_EOF {
                break;
            }
        }
        toks
    }

    /// The next token; T_EOF at the end of the source and after an error
    /// (`error`).
    fn read_tok(&mut self) -> Tok {
        let nl = self.skip_space();
        let start = self.pos;
        if !self.error.is_empty() || self.pos >= self.src.len() as int {
            return Tok::new(T_EOF, self.line, true);
        }
        let c = self.cur();
        let line = self.line;
        let after_kw = self.kw;
        self.kw = false;
        let mut t = Tok::new(T_IDENT, line, nl);
        t.start = start;
        if is_id_start(c) || c == b'\\' as int {
            t.text = self.read_ident(&mut t.escaped);
            let w = t.text.as_str();
            self.regex_ok = !t.escaped && regex_after_word(w);
            self.kw = !t.escaped && (w == "if" || w == "while" || w == "for" || w == "with");
        } else if c == b'#' as int && (is_id_start(self.at(self.pos + 1)) || self.at(self.pos + 1) == b'\\' as int) {
            self.pos += 1;
            t.kind = T_PRIVATE;
            t.text = self.read_ident(&mut t.escaped);
            self.regex_ok = false;
        } else if is_digit(c) || (c == b'.' as int && is_digit(self.at(self.pos + 1))) {
            t.kind = T_NUM;
            t.num = self.read_number(&mut t.text);
            self.regex_ok = false;
        } else if c == b'"' as int || c == b'\'' as int {
            t.kind = T_STR;
            t.text = self.read_string(c, &mut t.escaped);
            self.regex_ok = false;
        } else if c == b'`' as int {
            t.kind = T_TEMPLATE;
            self.read_template(&mut t);
            self.regex_ok = false;
        } else if c == b'/' as int && self.regex_ok {
            t.kind = T_REGEX;
            self.read_regex(&mut t);
            self.regex_ok = false;
        } else {
            let k = self.find_punct(c);
            if k < 0 {
                self.fail(format!("unexpected character '{}'", self.char_text(c)).as_str());
                return Tok::new(T_EOF, self.line, true);
            }
            t.kind = T_PUNCT;
            let c2 = self.at(self.pos + 1);
            let n = jsstr::size(self.puncts[k as usize].as_str());
            self.pos += n;
            if self.lean {
                t.punct = k;
            } else {
                t.text = self.puncts[k as usize].clone();
            }
            // after `)`, `]`, `++` and `--` a `/` divides
            self.regex_ok = !((n == 1 && (c == b')' as int || c == b']' as int)) || (n == 2 && c == c2 && (c == b'+' as int || c == b'-' as int)));
            if c == b'(' as int {
                self.parens.push(after_kw);
            } else if c == b')' as int && !self.parens.is_empty() {
                // `if (…) /re/.test(s)`: the condition's `)`
                if self.parens[self.parens.len() - 1] {
                    self.regex_ok = true;
                }
                self.parens.pop();
            }
        }
        t.end = self.pos;
        t
    }

    /// A character's text, for a message.
    fn char_text(&self, c: int) -> String {
        let mut s = String::new();
        jsstr::push_cp(&mut s, c);
        s
    }

    /// The index in `puncts` of the longest punctuator here, which starts
    /// with c; -1 when there is none.
    fn find_punct(&self, c: int) -> int {
        let c1 = self.at(self.pos + 1);
        let c2 = self.at(self.pos + 2);
        // most are one character, and the next one is none of these
        let more = c1 == b'=' as int || c1 == b'>' as int || c1 == b'<' as int || c1 == b'.' as int || c1 == b'*' as int || c1 == b'&' as int || c1 == b'|' as int || c1 == b'?' as int || c1 == b'+' as int || c1 == b'-' as int;
        if c >= 128 {
            return -1;
        }
        let mut k = self.punct_head[c as usize] as int - 1;
        while k >= 0 {
            if more || k >= PUNCT_ONE as int {
                let p = self.puncts[k as usize].as_str();
                let n = jsstr::size(p);
                // (punctuators are ASCII)
                let ok = (n < 2 || jsstr::byte_at(p, 1) == c1) && (n < 3 || jsstr::byte_at(p, 2) == c2) && (n < 4 || jsstr::byte_at(p, 3) == self.at(self.pos + 3));
                // `?.` followed by a digit is `?` and a number
                if ok && !(n == 2 && c == b'?' as int && c1 == b'.' as int && is_digit(c2)) {
                    return k;
                }
            }
            k = self.punct_next[k as usize] as int - 1;
        }
        -1
    }

    /// punct_head and punct_next from `puncts`, in its order.
    fn index_puncts(&mut self) {
        let mut i: usize = 0;
        while i < 128 {
            self.punct_head.push(0);
            i += 1;
        }
        i = 0;
        while i < self.puncts.len() {
            self.punct_next.push(0);
            i += 1;
        }
        while i > 0 {
            i -= 1;
            let c = jsstr::byte_at(self.puncts[i].as_str(), 0) as usize;
            self.punct_next[i] = self.punct_head[c];
            self.punct_head[c] = (i + 1) as i32;
        }
    }

    fn read_unicode_escape(&mut self) -> int {
        // after `\u`
        if self.cur() == b'{' as int {
            self.pos += 1;
            let mut v: int = 0;
            let mut digits = 0;
            while self.cur() != b'}' as int {
                let h = hex_val(self.cur());
                if h < 0 {
                    self.fail("bad unicode escape");
                    return 0;
                }
                v = v * 16 + h;
                digits += 1;
                self.pos += 1;
            }
            self.pos += 1;
            if digits == 0 || v > 0x10ffff {
                self.fail("bad unicode escape");
            }
            return v;
        }
        let mut v: int = 0;
        let mut k = 0;
        while k < 4 {
            let h = hex_val(self.cur());
            if h < 0 {
                self.fail("bad unicode escape");
                return 0;
            }
            v = v * 16 + h;
            self.pos += 1;
            k += 1;
        }
        v
    }

    fn read_ident(&mut self, escaped: &mut bool) -> String {
        // most names are ASCII without an escape: one piece
        let from = self.pos;
        let mut to = from;
        while self.at(to) < 128 && is_id_part(self.at(to)) {
            to += 1;
        }
        let mut s = ascii_text(&self.src, from, to);
        self.pos = to;
        loop {
            let c = self.cur();
            if c == b'\\' as int && self.at(self.pos + 1) == b'u' as int {
                self.pos += 2;
                let cp = self.read_unicode_escape();
                let ok = match char::from_u32(cp as u32) {
                    Some(_) => {
                        if s.is_empty() {
                            is_id_start(cp)
                        } else {
                            is_id_part(cp)
                        }
                    }
                    None => false,
                };
                if !ok {
                    self.fail("Invalid Unicode escape sequence");
                }
                push_code_point(&mut s, cp);
                *escaped = true;
                continue;
            }
            if is_id_part(c) {
                jsstr::push_cp(&mut s, c);
                self.pos += 1;
                continue;
            }
            break;
        }
        if s.is_empty() {
            // a `\` that starts no escape: step over it, or the lexer
            // reads the same empty name forever
            self.fail("Invalid or unexpected token");
            self.pos += 1;
        }
        s
    }

    fn read_number(&mut self, raw: &mut String) -> double {
        let start = self.pos;
        let c = self.cur();
        let nx = self.at(self.pos + 1);
        if c == b'0' as int && (nx == b'x' as int || nx == b'X' as int || nx == b'o' as int || nx == b'O' as int || nx == b'b' as int || nx == b'B' as int) {
            let base: double = if nx == b'x' as int || nx == b'X' as int {
                16.0
            } else if nx == b'o' as int || nx == b'O' as int {
                8.0
            } else {
                2.0
            };
            self.pos += 2;
            let mut v: double = 0.0;
            let mut digits = 0;
            let mut text = String::new();
            loop {
                let d = self.cur();
                if d == b'_' as int {
                    self.pos += 1;
                    continue;
                }
                let h = hex_val(d);
                if h < 0 || (h as double) >= base {
                    break;
                }
                v = v * base + (h as double);
                jsstr::push_cp(&mut text, d);
                digits += 1;
                self.pos += 1;
            }
            if self.cur() == b'n' as int {
                // a BigInt literal: its decimal text, marked
                self.pos += 1;
                let dec = crate::bigint::from_radix(text.as_str(), base as int);
                *raw = format!("n:{}", dec);
            }
            if digits == 0 {
                self.fail("missing digits");
            }
            self.check_after_number();
            return v;
        }
        // legacy octal: 017
        if c == b'0' as int && nx >= b'0' as int && nx <= b'9' as int {
            let mut k = self.pos + 1;
            let mut octal = true;
            while self.at(k) >= b'0' as int && self.at(k) <= b'9' as int {
                if self.at(k) >= b'8' as int {
                    octal = false;
                }
                k += 1;
            }
            if octal {
                let mut v: double = 0.0;
                self.pos += 1;
                while self.cur() >= b'0' as int && self.cur() <= b'7' as int {
                    v = v * 8.0 + (((self.cur() as int) - 48) as double);
                    self.pos += 1;
                }
                raw.push_str("octal");
                return v;
            }
        }
        // NonOctalDecimalIntegerLiteral (08, 09): legacy, not in strict code
        let lead0 = c == b'0' as int && nx >= b'0' as int && nx <= b'9' as int;
        let mut text = String::new();
        while (self.cur() >= b'0' as int && self.cur() <= b'9' as int) || self.cur() == b'_' as int {
            if self.cur() != b'_' as int {
                jsstr::push_cp(&mut text, self.cur());
            }
            self.pos += 1;
        }
        if lead0 {
            raw.push_str("octal");
        }
        if self.cur() == b'n' as int {
            if lead0 {
                self.fail("Invalid BigInt literal");
            }
            // a BigInt literal: its decimal text, marked
            self.pos += 1;
            self.check_after_number();
            let dec = crate::bigint::from_radix(text.as_str(), 10);
            *raw = format!("n:{}", dec);
            return text.parse::<f64>().unwrap_or(0.0);
        }
        if self.cur() == b'.' as int {
            text.push('.');
            self.pos += 1;
            while (self.cur() >= b'0' as int && self.cur() <= b'9' as int) || self.cur() == b'_' as int {
                if self.cur() != b'_' as int {
                    jsstr::push_cp(&mut text, self.cur());
                }
                self.pos += 1;
            }
        }
        if self.cur() == b'e' as int || self.cur() == b'E' as int {
            let save = self.pos;
            let mut exp = String::from("e");
            self.pos += 1;
            if self.cur() == b'+' as int || self.cur() == b'-' as int {
                jsstr::push_cp(&mut exp, self.cur());
                self.pos += 1;
            }
            let mut digits = 0;
            while self.cur() >= b'0' as int && self.cur() <= b'9' as int {
                jsstr::push_cp(&mut exp, self.cur());
                self.pos += 1;
                digits += 1;
            }
            if digits == 0 {
                self.pos = save;
            } else {
                text.push_str(exp.as_str());
            }
        }
        let _ = start;
        self.check_after_number();
        if text.starts_with(".") {
            text = format!("0{}", text);
        }
        if text.ends_with(".") {
            text.push('0');
        }
        text.parse::<f64>().unwrap_or(0.0)
    }

    fn check_after_number(&mut self) {
        let c = self.cur();
        if is_id_start(c) || (c >= b'0' as int && c <= b'9' as int) {
            self.fail("identifier starts immediately after numeric literal");
        }
    }

    /// One escape sequence after the backslash; appends its value.
    fn read_escape(&mut self, out: &mut String, in_template: bool, octal: &mut bool) {
        let c = self.cur();
        self.pos += 1;
        if c == b'n' as int {
            out.push('\n');
        } else if c == b't' as int {
            out.push('\t');
        } else if c == b'r' as int {
            out.push('\r');
        } else if c == b'b' as int {
            out.push('\u{8}');
        } else if c == b'f' as int {
            out.push('\u{c}');
        } else if c == b'v' as int {
            out.push('\u{b}');
        } else if c == b'0' as int && !(self.cur() >= b'0' as int && self.cur() <= b'9' as int) {
            out.push('\0');
        } else if c >= b'0' as int && c <= b'7' as int {
            if in_template {
                self.fail("octal escape in template");
            }
            *octal = true;
            let mut v: int = (c as int) - 48;
            if self.cur() >= b'0' as int && self.cur() <= b'7' as int {
                v = v * 8 + ((self.cur() as int) - 48);
                self.pos += 1;
                if c <= b'3' as int && self.cur() >= b'0' as int && self.cur() <= b'7' as int {
                    v = v * 8 + ((self.cur() as int) - 48);
                    self.pos += 1;
                }
            }
            push_code_point(out, v);
        } else if c == b'8' as int || c == b'9' as int {
            // NonOctalDecimalEscapeSequence: an error where octal ones are
            if in_template {
                self.fail("octal escape in template");
            }
            *octal = true;
            jsstr::push_cp(out, c);
        } else if c == b'x' as int {
            let a = hex_val(self.cur());
            let b = hex_val(self.at(self.pos + 1));
            if a < 0 || b < 0 {
                self.fail("bad hex escape");
                return;
            }
            self.pos += 2;
            push_code_point(out, a * 16 + b);
        } else if c == b'u' as int {
            let mut cp = self.read_unicode_escape();
            // a surrogate pair written as two escapes
            if cp >= 0xd800 && cp <= 0xdbff && self.cur() == b'\\' as int && self.at(self.pos + 1) == b'u' as int {
                let save = self.pos;
                self.pos += 2;
                let lo = self.read_unicode_escape();
                if lo >= 0xdc00 && lo <= 0xdfff {
                    cp = 0x10000 + ((cp - 0xd800) * 1024) + (lo - 0xdc00);
                } else {
                    self.pos = save;
                }
            }
            push_code_point(out, cp);
        } else if c == b'\r' as int {
            if self.cur() == b'\n' as int {
                self.pos += 1;
            }
            self.line += 1;
        } else if c == b'\n' as int || c == 0x2028 || c == 0x2029 {
            self.line += 1;
        } else {
            jsstr::push_cp(out, c);
        }
    }

    fn read_string(&mut self, q: int, octal: &mut bool) -> String {
        self.pos += 1;
        let mut s = String::new();
        let n = self.src.len() as int;
        loop {
            if self.pos >= n {
                self.fail("unterminated string");
                break;
            }
            let c = self.cur();
            if c == q {
                self.pos += 1;
                break;
            }
            if c == b'\n' as int || c == b'\r' as int {
                self.fail("unterminated string");
                break;
            }
            if c == b'\\' as int {
                self.pos += 1;
                self.read_escape(&mut s, false, octal);
                continue;
            }
            // a character among the lone-surrogate stand-ins as its two units
            if (c as int) >= crate::jsstr::LONE {
                push_code_point(&mut s, c as int);
            } else {
                jsstr::push_cp(&mut s, c);
            }
            self.pos += 1;
        }
        s
    }

    /// The raw text of a template part: the source with CR and CRLF as LF.
    fn raw_between(&self, from: int, to: int) -> String {
        let mut out = String::new();
        let mut i = from;
        while i < to {
            let c = self.src[i as usize] as int;
            if c == b'\r' as int {
                out.push('\n');
                if i + 1 < to && self.src[(i + 1) as usize] as int == b'\n' as int {
                    i += 1;
                }
            } else {
                jsstr::push_cp(&mut out, c);
            }
            i += 1;
        }
        out
    }

    /// An escape in a template: false when it is not a valid one (the
    /// cooked string is then undefined).
    fn template_escape(&mut self, out: &mut String) -> bool {
        let c = self.cur();
        if c >= b'0' as int && c <= b'9' as int {
            if c == b'0' as int && !(self.at(self.pos + 1) >= b'0' as int && self.at(self.pos + 1) <= b'9' as int) {
                self.pos += 1;
                out.push('\0');
                return true;
            }
            self.pos += 1;
            return false;
        }
        if c == b'x' as int {
            if hex_val(self.at(self.pos + 1)) < 0 || hex_val(self.at(self.pos + 2)) < 0 {
                self.pos += 1;
                return false;
            }
        }
        if c == b'u' as int {
            if self.at(self.pos + 1) == b'{' as int {
                let mut i = self.pos + 2;
                let mut v: int = 0;
                let mut digits = 0;
                while hex_val(self.at(i)) >= 0 {
                    v = v * 16 + hex_val(self.at(i));
                    if v > 0x10ffff {
                        break;
                    }
                    digits += 1;
                    i += 1;
                }
                if digits == 0 || v > 0x10ffff || self.at(i) != b'}' as int {
                    self.pos += 1;
                    return false;
                }
            } else {
                let mut k = 1;
                while k <= 4 {
                    if hex_val(self.at(self.pos + k)) < 0 {
                        self.pos += 1;
                        return false;
                    }
                    k += 1;
                }
            }
        }
        let mut octal = false;
        self.read_escape(out, true, &mut octal);
        true
    }

    fn read_template(&mut self, t: &mut Tok) {
        let mut x = TokX::new();
        self.pos += 1;
        let n = self.src.len() as int;
        let mut cur = String::new();
        let mut ok = true;
        let mut start = self.pos;
        loop {
            if self.pos >= n {
                self.fail("unterminated template");
                break;
            }
            let c = self.cur();
            if c == b'`' as int {
                let raw = self.raw_between(start, self.pos);
                x.raws.push(raw);
                self.pos += 1;
                break;
            }
            if c == b'\\' as int {
                self.pos += 1;
                if !self.template_escape(&mut cur) {
                    ok = false;
                }
                continue;
            }
            if c == b'$' as int && self.at(self.pos + 1) == b'{' as int {
                let raw = self.raw_between(start, self.pos);
                x.raws.push(raw);
                self.pos += 2;
                x.parts.push(cur.clone());
                x.cooked_ok.push(ok);
                ok = true;
                cur = String::new();
                // the substitution's source: braces balanced, strings,
                // templates, regular expressions and comments in it copied
                // whole (a `/'/g` in it read as a string start had the
                // template run to the end of the file: nuqs's
                // `${n.replace(/"/g,"%22").replace(/'/g,"%27")}`)
                let mut e = String::new();
                self.copy_sub(&mut e);
                x.exprs.push(e);
                start = self.pos;
                continue;
            }
            if c == b'\r' as int {
                // line terminators in a template are normalised to \n
                cur.push('\n');
                self.pos += 1;
                if self.cur() == b'\n' as int {
                    self.pos += 1;
                }
                self.line += 1;
                continue;
            }
            if c == b'\n' as int {
                self.line += 1;
            }
            jsstr::push_cp(&mut cur, c);
            self.pos += 1;
        }
        x.parts.push(cur);
        x.cooked_ok.push(ok);
        if x.raws.len() < x.parts.len() {
            x.raws.push(String::new());
        }
        t.x = self.xs.len() as int;
        self.xs.push(x);
    }

    /// After a template's `${`: its source into e up to the matching `}`
    /// (passed, not copied); false at the end of the source.
    fn copy_sub(&mut self, e: &mut String) -> bool {
        let n = self.src.len() as int;
        let mut depth = 1;
        let mut prev = 0;
        let mut word = String::new();
        while self.pos < n {
            let d = self.cur();
            if d == b'{' as int {
                depth += 1;
            } else if d == b'}' as int {
                depth -= 1;
                if depth == 0 {
                    self.pos += 1;
                    return true;
                }
            } else if d == b'"' as int || d == b'\'' as int {
                jsstr::push_cp(e, d);
                self.pos += 1;
                while self.pos < n {
                    let x = self.cur();
                    jsstr::push_cp(e, x);
                    self.pos += 1;
                    if x == b'\\' as int {
                        jsstr::push_cp(e, self.cur());
                        self.pos += 1;
                        continue;
                    }
                    if x == d || x == b'\n' as int {
                        break;
                    }
                }
                prev = d;
                word = String::new();
                continue;
            } else if d == b'`' as int {
                self.copy_nested_template(e);
                prev = d;
                word = String::new();
                continue;
            } else if d == b'/' as int && self.at(self.pos + 1) == b'/' as int {
                while self.pos < n && self.cur() != b'\n' as int {
                    jsstr::push_cp(e, self.cur());
                    self.pos += 1;
                }
                continue;
            } else if d == b'/' as int && self.at(self.pos + 1) == b'*' as int {
                e.push_str("/*");
                self.pos += 2;
                while self.pos < n && !(self.cur() == b'*' as int && self.at(self.pos + 1) == b'/' as int) {
                    if self.cur() == b'\n' as int {
                        self.line += 1;
                    }
                    jsstr::push_cp(e, self.cur());
                    self.pos += 1;
                }
                e.push_str("*/");
                self.pos += 2;
                continue;
            } else if d == b'/' as int && Lexer::regex_may_follow(prev, &word) {
                jsstr::push_cp(e, d);
                self.pos += 1;
                let mut class = false;
                while self.pos < n {
                    let x = self.cur();
                    if x == b'\n' as int {
                        break;
                    }
                    jsstr::push_cp(e, x);
                    self.pos += 1;
                    if x == b'\\' as int {
                        jsstr::push_cp(e, self.cur());
                        self.pos += 1;
                        continue;
                    }
                    if x == b'[' as int {
                        class = true;
                    } else if x == b']' as int {
                        class = false;
                    } else if x == b'/' as int && !class {
                        break;
                    }
                }
                prev = b'a' as int;
                word = String::new();
                continue;
            } else if d == b'\n' as int {
                self.line += 1;
            }
            if is_id_part(d) {
                jsstr::push_cp(&mut word, d);
                prev = d;
            } else if d != b' ' as int && d != b'\t' as int && d != b'\n' as int && d != b'\r' as int {
                word = String::new();
                prev = d;
            }
            jsstr::push_cp(e, d);
            self.pos += 1;
        }
        false
    }

    /// A template inside a substitution copied whole into e, its own
    /// substitutions as copy_sub reads them.
    fn copy_nested_template(&mut self, e: &mut String) {
        let n = self.src.len() as int;
        e.push('`');
        self.pos += 1;
        while self.pos < n {
            let x = self.cur();
            if x == b'\\' as int {
                jsstr::push_cp(e, x);
                jsstr::push_cp(e, self.at(self.pos + 1));
                self.pos += 2;
                continue;
            }
            if x == b'`' as int {
                jsstr::push_cp(e, x);
                self.pos += 1;
                return;
            }
            if x == b'$' as int && self.at(self.pos + 1) == b'{' as int {
                e.push_str("${");
                self.pos += 2;
                self.copy_sub(e);
                e.push('}');
                continue;
            }
            if x == b'\n' as int {
                self.line += 1;
            }
            jsstr::push_cp(e, x);
            self.pos += 1;
        }
    }

    /// In a substitution's source: a `/` after prev (the last character
    /// that is not a space) and word (the name it ends, if any) starts a
    /// regular expression, not a division
    fn regex_may_follow(prev: int, word: &String) -> bool {
        if prev == 0 {
            return true;
        }
        if prev == b')' as int || prev == b']' as int || prev == b'}' as int {
            return false;
        }
        if is_id_part(prev) {
            return regex_after_word(word.as_str());
        }
        true
    }

    fn read_regex(&mut self, t: &mut Tok) {
        self.pos += 1;
        let n = self.src.len() as int;
        let mut body = String::new();
        let mut in_class = false;
        loop {
            if self.pos >= n || self.cur() == b'\n' as int {
                self.fail("unterminated regular expression");
                return;
            }
            let c = self.cur();
            if c == b'\\' as int {
                jsstr::push_cp(&mut body, c);
                jsstr::push_cp(&mut body, self.at(self.pos + 1));
                self.pos += 2;
                continue;
            }
            if c == b'[' as int {
                in_class = true;
            } else if c == b']' as int {
                in_class = false;
            } else if c == b'/' as int && !in_class {
                self.pos += 1;
                break;
            }
            jsstr::push_cp(&mut body, c);
            self.pos += 1;
        }
        let mut flags = String::new();
        while is_id_part(self.cur()) {
            jsstr::push_cp(&mut flags, self.cur());
            self.pos += 1;
        }
        t.text = body;
        let mut x = TokX::new();
        x.flags = flags;
        t.x = self.xs.len() as int;
        self.xs.push(x);
    }
}

/// Rust: the token buffer grows by a quarter (at least 256 tokens), not by
/// doubling.
#[ranger::target(rust)]
pub fn grow_toks(v: &mut Vec<Tok>) {
    if v.len() == v.capacity() {
        let n = v.len() / 4;
        v.reserve_exact(if n < 256 { 256 } else { n });
    }
}

#[ranger::target(es6, python, go, cpp, java7, kotlin, csharp, dart, scala, php, swift6)]
pub fn grow_toks(_v: &mut Vec<Tok>) {}
