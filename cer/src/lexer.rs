// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tokens of a script. The whole source is read at once; whether a `/`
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
    /// (cerxes: a punctuator's index; always -1 here)
    pub punct: int,
}

impl Lexer {
    /// (cerxes: punctuator `ki`'s text; no punctuator has an index here)
    pub fn punct_text(&self, _ki: int) -> String {
        String::new()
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
    src: Vec<char>,
    pos: int,
    line: int,
    pub error: String,
    /// next_tok's tokens (CEr reads them all at once) and the next one
    buf: Vec<Tok>,
    bi: int,
    filled: bool,
    /// where a host's compile began (CErXes' lexer checks the stack from
    /// it; this one reads a substitution as text and does not recurse)
    pub sp0: int,
    /// (cerxes: punctuators by index, without text)
    pub lean: bool,
}

/// The next token (pcomp reads them one at a time); after the last, or
/// after an error (`error`), T_EOF.
pub fn next_tok(lx: &mut Lexer) -> Tok {
    if !lx.filled {
        lx.buf = lx.tokenize();
        lx.filled = true;
        lx.bi = 0;
    }
    if lx.bi < lx.buf.len() as int {
        let t = &lx.buf[lx.bi as usize];
        let mut c = Tok::new(t.kind, t.line, t.nl);
        c.text = t.text.clone();
        c.num = t.num;
        c.x = t.x;
        c.escaped = t.escaped;
        c.start = t.start;
        c.end = t.end;
        lx.bi += 1;
        return c;
    }
    Tok::new(T_EOF, lx.line, true)
}

fn is_id_start(c: char) -> bool {
    if (c as int) < 128 {
        return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_' || c == '$';
    }
    crate::regex::id_wide(c, true)
}

fn is_id_part(c: char) -> bool {
    if (c as int) < 128 {
        return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '_' || c == '$';
    }
    c == '\u{200c}' || c == '\u{200d}' || crate::regex::id_wide(c, false)
}

fn hex_val(c: char) -> int {
    if c >= '0' && c <= '9' {
        return (c as int) - 48;
    }
    if c >= 'a' && c <= 'f' {
        return (c as int) - 87;
    }
    if c >= 'A' && c <= 'F' {
        return (c as int) - 55;
    }
    -1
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
        let mut lx = Lexer { xs: Vec::new(), src: src.chars().collect::<Vec<char>>(), pos: 0, line: 1, error: String::new(), buf: Vec::new(), bi: 0, filled: false, sp0: 0, lean: false };
        // a hashbang line at the very start is a comment
        if lx.src.len() >= 2 && lx.src[0] == '#' && lx.src[1] == '!' {
            while (lx.pos as usize) < lx.src.len() && lx.src[lx.pos as usize] != '\n' && lx.src[lx.pos as usize] != '\r' {
                lx.pos += 1;
            }
        }
        lx
    }

    fn at(&self, i: int) -> char {
        if i < 0 || i >= self.src.len() as int {
            return '\0';
        }
        self.src[i as usize]
    }

    fn cur(&self) -> char {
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
            if c == '\n' || c == '\r' || c == '\u{2028}' || c == '\u{2029}' {
                nl = true;
                if c == '\n' {
                    self.line += 1;
                }
                self.pos += 1;
            } else if c == ' ' || c == '\t' || c == '\u{b}' || c == '\u{c}' || c == '\u{a0}' || c == '\u{feff}' || (c as int > 127 && c.is_whitespace()) {
                self.pos += 1;
            } else if c == '/' && self.at(self.pos + 1) == '/' {
                while self.pos < n && self.cur() != '\n' && self.cur() != '\r' {
                    self.pos += 1;
                }
            } else if c == '/' && self.at(self.pos + 1) == '*' {
                self.pos += 2;
                let mut closed = false;
                while self.pos < n {
                    if self.cur() == '*' && self.at(self.pos + 1) == '/' {
                        self.pos += 2;
                        closed = true;
                        break;
                    }
                    if self.cur() == '\n' {
                        nl = true;
                        self.line += 1;
                    }
                    self.pos += 1;
                }
                if !closed {
                    self.fail("unterminated comment");
                }
            } else if (c == '<' && self.at(self.pos + 1) == '!' && self.at(self.pos + 2) == '-' && self.at(self.pos + 3) == '-') || (nl && c == '-' && self.at(self.pos + 1) == '-' && self.at(self.pos + 2) == '>') {
                // an HTML-like comment, as a script allows
                while self.pos < n && self.cur() != '\n' {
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
        let ps = puncts();
        let n = self.src.len() as int;
        // what the previous token allows a `/` to be
        let mut regex_ok = true;
        // the open parentheses: whether each follows `if`, `while`, `for` or
        // `with`, after whose `)` a `/` starts a regular expression
        let mut parens: Vec<bool> = Vec::new();
        let mut start: int = 0;
        loop {
            // the token read last ends here
            let tn = toks.len();
            if tn > 0 && toks[tn - 1].end < 0 {
                toks[tn - 1].start = start;
                toks[tn - 1].end = self.pos;
            }
            let nl = self.skip_space();
            start = self.pos;
            if !self.error.is_empty() {
                break;
            }
            if self.pos >= n {
                grow_toks(&mut toks);
                toks.push(Tok::new(T_EOF, self.line, true));
                break;
            }
            let c = self.cur();
            let line = self.line;
            if is_id_start(c) || c == '\\' {
                let mut t = Tok::new(T_IDENT, line, nl);
                t.text = self.read_ident(&mut t.escaped);
                regex_ok = regex_after_word(t.text.as_str()) && !t.escaped;
                grow_toks(&mut toks);
                toks.push(t);
                continue;
            }
            if c == '#' && (is_id_start(self.at(self.pos + 1)) || self.at(self.pos + 1) == '\\') {
                self.pos += 1;
                let mut t = Tok::new(T_PRIVATE, line, nl);
                t.text = self.read_ident(&mut t.escaped);
                regex_ok = false;
                grow_toks(&mut toks);
                toks.push(t);
                continue;
            }
            if (c >= '0' && c <= '9') || (c == '.' && self.at(self.pos + 1) >= '0' && self.at(self.pos + 1) <= '9') {
                let mut t = Tok::new(T_NUM, line, nl);
                t.num = self.read_number(&mut t.text);
                regex_ok = false;
                grow_toks(&mut toks);
                toks.push(t);
                continue;
            }
            if c == '"' || c == '\'' {
                let mut t = Tok::new(T_STR, line, nl);
                t.text = self.read_string(c, &mut t.escaped);
                regex_ok = false;
                grow_toks(&mut toks);
                toks.push(t);
                continue;
            }
            if c == '`' {
                let mut t = Tok::new(T_TEMPLATE, line, nl);
                self.read_template(&mut t);
                regex_ok = false;
                grow_toks(&mut toks);
                toks.push(t);
                continue;
            }
            if c == '/' && regex_ok {
                let mut t = Tok::new(T_REGEX, line, nl);
                self.read_regex(&mut t);
                regex_ok = false;
                grow_toks(&mut toks);
                toks.push(t);
                continue;
            }
            let mut found = false;
            let c0 = c as int;
            for p in ps.iter() {
                // punctuators are ASCII: compare bytes, first byte first
                // (jsstr::byte_at, jsstr::size: in JavaScript as_bytes is an
                // encoding of p, for each punctuator at each token)
                if jsstr::byte_at(p.as_str(), 0) != c0 {
                    continue;
                }
                let plen = jsstr::size(p.as_str());
                let mut ok = true;
                let mut k: int = 1;
                while k < plen {
                    if (self.at(self.pos + k) as int) != jsstr::byte_at(p.as_str(), k) {
                        ok = false;
                        break;
                    }
                    k += 1;
                }
                // `?.` followed by a digit is `?` and a number
                if ok && p.as_str() == "?." {
                    let d = self.at(self.pos + 2);
                    if d >= '0' && d <= '9' {
                        ok = false;
                    }
                }
                if ok {
                    let mut t = Tok::new(T_PUNCT, line, nl);
                    t.text = p.clone();
                    self.pos += plen;
                    let s = p.as_str();
                    regex_ok = !(s == ")" || s == "]" || s == "}" || s == "++" || s == "--");
                    if s == "}" {
                        regex_ok = true;
                    }
                    if s == "(" {
                        let k = toks.len();
                        let mut keyword = false;
                        if k > 0 && toks[k - 1].kind == T_IDENT && !toks[k - 1].escaped {
                            let w = toks[k - 1].text.as_str();
                            keyword = w == "if" || w == "while" || w == "for" || w == "with";
                        }
                        parens.push(keyword);
                    } else if s == ")" && !parens.is_empty() {
                        // `if (…) /re/.test(s)`: the condition's `)`
                        if parens[parens.len() - 1] {
                            regex_ok = true;
                        }
                        parens.pop();
                    }
                    grow_toks(&mut toks);
                toks.push(t);
                    found = true;
                    break;
                }
            }
            if !found {
                self.fail(format!("unexpected character '{}'", c).as_str());
                break;
            }
        }
        toks
    }

    fn read_unicode_escape(&mut self) -> int {
        // after `\u`
        if self.cur() == '{' {
            self.pos += 1;
            let mut v: int = 0;
            let mut digits = 0;
            while self.cur() != '}' {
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
        let mut s = String::new();
        loop {
            let c = self.cur();
            if c == '\\' && self.at(self.pos + 1) == 'u' {
                self.pos += 2;
                let cp = self.read_unicode_escape();
                let ok = match char::from_u32(cp as u32) {
                    Some(ch) => {
                        if s.is_empty() {
                            is_id_start(ch)
                        } else {
                            is_id_part(ch)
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
                s.push(c);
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
        if c == '0' && (nx == 'x' || nx == 'X' || nx == 'o' || nx == 'O' || nx == 'b' || nx == 'B') {
            let base: double = if nx == 'x' || nx == 'X' {
                16.0
            } else if nx == 'o' || nx == 'O' {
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
                if d == '_' {
                    self.pos += 1;
                    continue;
                }
                let h = hex_val(d);
                if h < 0 || (h as double) >= base {
                    break;
                }
                v = v * base + (h as double);
                text.push(d);
                digits += 1;
                self.pos += 1;
            }
            if self.cur() == 'n' {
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
        if c == '0' && nx >= '0' && nx <= '9' {
            let mut k = self.pos + 1;
            let mut octal = true;
            while self.at(k) >= '0' && self.at(k) <= '9' {
                if self.at(k) >= '8' {
                    octal = false;
                }
                k += 1;
            }
            if octal {
                let mut v: double = 0.0;
                self.pos += 1;
                while self.cur() >= '0' && self.cur() <= '7' {
                    v = v * 8.0 + (((self.cur() as int) - 48) as double);
                    self.pos += 1;
                }
                raw.push_str("octal");
                return v;
            }
        }
        // NonOctalDecimalIntegerLiteral (08, 09): legacy, not in strict code
        let lead0 = c == '0' && nx >= '0' && nx <= '9';
        let mut text = String::new();
        while (self.cur() >= '0' && self.cur() <= '9') || self.cur() == '_' {
            if self.cur() != '_' {
                text.push(self.cur());
            }
            self.pos += 1;
        }
        if lead0 {
            raw.push_str("octal");
        }
        if self.cur() == 'n' {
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
        if self.cur() == '.' {
            text.push('.');
            self.pos += 1;
            while (self.cur() >= '0' && self.cur() <= '9') || self.cur() == '_' {
                if self.cur() != '_' {
                    text.push(self.cur());
                }
                self.pos += 1;
            }
        }
        if self.cur() == 'e' || self.cur() == 'E' {
            let save = self.pos;
            let mut exp = String::from("e");
            self.pos += 1;
            if self.cur() == '+' || self.cur() == '-' {
                exp.push(self.cur());
                self.pos += 1;
            }
            let mut digits = 0;
            while self.cur() >= '0' && self.cur() <= '9' {
                exp.push(self.cur());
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
        if is_id_start(c) || (c >= '0' && c <= '9') {
            self.fail("identifier starts immediately after numeric literal");
        }
    }

    /// One escape sequence after the backslash; appends its value.
    fn read_escape(&mut self, out: &mut String, in_template: bool, octal: &mut bool) {
        let c = self.cur();
        self.pos += 1;
        if c == 'n' {
            out.push('\n');
        } else if c == 't' {
            out.push('\t');
        } else if c == 'r' {
            out.push('\r');
        } else if c == 'b' {
            out.push('\u{8}');
        } else if c == 'f' {
            out.push('\u{c}');
        } else if c == 'v' {
            out.push('\u{b}');
        } else if c == '0' && !(self.cur() >= '0' && self.cur() <= '9') {
            out.push('\0');
        } else if c >= '0' && c <= '7' {
            if in_template {
                self.fail("octal escape in template");
            }
            *octal = true;
            let mut v: int = (c as int) - 48;
            if self.cur() >= '0' && self.cur() <= '7' {
                v = v * 8 + ((self.cur() as int) - 48);
                self.pos += 1;
                if c <= '3' && self.cur() >= '0' && self.cur() <= '7' {
                    v = v * 8 + ((self.cur() as int) - 48);
                    self.pos += 1;
                }
            }
            push_code_point(out, v);
        } else if c == '8' || c == '9' {
            // NonOctalDecimalEscapeSequence: an error where octal ones are
            if in_template {
                self.fail("octal escape in template");
            }
            *octal = true;
            out.push(c);
        } else if c == 'x' {
            let a = hex_val(self.cur());
            let b = hex_val(self.at(self.pos + 1));
            if a < 0 || b < 0 {
                self.fail("bad hex escape");
                return;
            }
            self.pos += 2;
            push_code_point(out, a * 16 + b);
        } else if c == 'u' {
            let mut cp = self.read_unicode_escape();
            // a surrogate pair written as two escapes
            if cp >= 0xd800 && cp <= 0xdbff && self.cur() == '\\' && self.at(self.pos + 1) == 'u' {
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
        } else if c == '\r' {
            if self.cur() == '\n' {
                self.pos += 1;
            }
            self.line += 1;
        } else if c == '\n' || c == '\u{2028}' || c == '\u{2029}' {
            self.line += 1;
        } else {
            out.push(c);
        }
    }

    fn read_string(&mut self, q: char, octal: &mut bool) -> String {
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
            if c == '\n' || c == '\r' {
                self.fail("unterminated string");
                break;
            }
            if c == '\\' {
                self.pos += 1;
                self.read_escape(&mut s, false, octal);
                continue;
            }
            // a character among the lone-surrogate stand-ins as its two units
            if (c as int) >= crate::jsstr::LONE {
                push_code_point(&mut s, c as int);
            } else {
                s.push(c);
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
            let c = self.src[i as usize];
            if c == '\r' {
                out.push('\n');
                if i + 1 < to && self.src[(i + 1) as usize] == '\n' {
                    i += 1;
                }
            } else {
                out.push(c);
            }
            i += 1;
        }
        out
    }

    /// An escape in a template: false when it is not a valid one (the
    /// cooked string is then undefined).
    fn template_escape(&mut self, out: &mut String) -> bool {
        let c = self.cur();
        if c >= '0' && c <= '9' {
            if c == '0' && !(self.at(self.pos + 1) >= '0' && self.at(self.pos + 1) <= '9') {
                self.pos += 1;
                out.push('\0');
                return true;
            }
            self.pos += 1;
            return false;
        }
        if c == 'x' {
            if hex_val(self.at(self.pos + 1)) < 0 || hex_val(self.at(self.pos + 2)) < 0 {
                self.pos += 1;
                return false;
            }
        }
        if c == 'u' {
            if self.at(self.pos + 1) == '{' {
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
                if digits == 0 || v > 0x10ffff || self.at(i) != '}' {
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
            if c == '`' {
                let raw = self.raw_between(start, self.pos);
                x.raws.push(raw);
                self.pos += 1;
                break;
            }
            if c == '\\' {
                self.pos += 1;
                if !self.template_escape(&mut cur) {
                    ok = false;
                }
                continue;
            }
            if c == '$' && self.at(self.pos + 1) == '{' {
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
            if c == '\r' {
                // line terminators in a template are normalised to \n
                cur.push('\n');
                self.pos += 1;
                if self.cur() == '\n' {
                    self.pos += 1;
                }
                self.line += 1;
                continue;
            }
            if c == '\n' {
                self.line += 1;
            }
            cur.push(c);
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
        let mut prev = '\0';
        let mut word = String::new();
        while self.pos < n {
            let d = self.cur();
            if d == '{' {
                depth += 1;
            } else if d == '}' {
                depth -= 1;
                if depth == 0 {
                    self.pos += 1;
                    return true;
                }
            } else if d == '"' || d == '\'' {
                e.push(d);
                self.pos += 1;
                while self.pos < n {
                    let x = self.cur();
                    e.push(x);
                    self.pos += 1;
                    if x == '\\' {
                        e.push(self.cur());
                        self.pos += 1;
                        continue;
                    }
                    if x == d || x == '\n' {
                        break;
                    }
                }
                prev = d;
                word = String::new();
                continue;
            } else if d == '`' {
                self.copy_nested_template(e);
                prev = d;
                word = String::new();
                continue;
            } else if d == '/' && self.at(self.pos + 1) == '/' {
                while self.pos < n && self.cur() != '\n' {
                    e.push(self.cur());
                    self.pos += 1;
                }
                continue;
            } else if d == '/' && self.at(self.pos + 1) == '*' {
                e.push_str("/*");
                self.pos += 2;
                while self.pos < n && !(self.cur() == '*' && self.at(self.pos + 1) == '/') {
                    if self.cur() == '\n' {
                        self.line += 1;
                    }
                    e.push(self.cur());
                    self.pos += 1;
                }
                e.push_str("*/");
                self.pos += 2;
                continue;
            } else if d == '/' && Lexer::regex_may_follow(prev, &word) {
                e.push(d);
                self.pos += 1;
                let mut class = false;
                while self.pos < n {
                    let x = self.cur();
                    if x == '\n' {
                        break;
                    }
                    e.push(x);
                    self.pos += 1;
                    if x == '\\' {
                        e.push(self.cur());
                        self.pos += 1;
                        continue;
                    }
                    if x == '[' {
                        class = true;
                    } else if x == ']' {
                        class = false;
                    } else if x == '/' && !class {
                        break;
                    }
                }
                prev = 'a';
                word = String::new();
                continue;
            } else if d == '\n' {
                self.line += 1;
            }
            if is_id_part(d) {
                word.push(d);
                prev = d;
            } else if d != ' ' && d != '\t' && d != '\n' && d != '\r' {
                word = String::new();
                prev = d;
            }
            e.push(d);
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
            if x == '\\' {
                e.push(x);
                e.push(self.at(self.pos + 1));
                self.pos += 2;
                continue;
            }
            if x == '`' {
                e.push(x);
                self.pos += 1;
                return;
            }
            if x == '$' && self.at(self.pos + 1) == '{' {
                e.push_str("${");
                self.pos += 2;
                self.copy_sub(e);
                e.push('}');
                continue;
            }
            if x == '\n' {
                self.line += 1;
            }
            e.push(x);
            self.pos += 1;
        }
    }

    /// In a substitution's source: a `/` after prev (the last character
    /// that is not a space) and word (the name it ends, if any) starts a
    /// regular expression, not a division
    fn regex_may_follow(prev: char, word: &String) -> bool {
        if prev == '\0' {
            return true;
        }
        if prev == ')' || prev == ']' || prev == '}' {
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
            if self.pos >= n || self.cur() == '\n' {
                self.fail("unterminated regular expression");
                return;
            }
            let c = self.cur();
            if c == '\\' {
                body.push(c);
                body.push(self.at(self.pos + 1));
                self.pos += 2;
                continue;
            }
            if c == '[' {
                in_class = true;
            } else if c == ']' {
                in_class = false;
            } else if c == '/' && !in_class {
                self.pos += 1;
                break;
            }
            body.push(c);
            self.pos += 1;
        }
        let mut flags = String::new();
        while is_id_part(self.cur()) {
            flags.push(self.cur());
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
