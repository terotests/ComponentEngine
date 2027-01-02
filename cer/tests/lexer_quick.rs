// pcomp's tokens (lexer.rs quick_tok, next_tok where that has none) are the
// ones next_tok alone reads.
use cer::lexer::*;

fn words_regex(w: &str) -> bool {
    ["return", "typeof", "instanceof", "in", "of", "new", "delete", "void", "throw", "case", "do", "else", "yield", "await"].contains(&w)
}

fn words_head(w: &str) -> bool {
    ["if", "while", "for", "with"].contains(&w)
}

fn plain(src: &str) -> Vec<String> {
    let mut lx = Lexer::new(src);
    let mut out = Vec::new();
    loop {
        let t = next_tok(&mut lx);
        out.push(format!("{} {}-{} {} {} {:?}", t.kind, t.start, t.end, t.nl, t.num, t.text));
        if t.kind == T_EOF {
            break;
        }
    }
    out.push(lx.error.clone());
    out
}

fn quick(src: &str) -> (Vec<String>, usize) {
    let mut lx = Lexer::new(src);
    let mut out = Vec::new();
    let mut n = 0;
    loop {
        let k = quick_tok(&mut lx);
        if k == Q_SLOW {
            let t = next_tok(&mut lx);
            out.push(format!("{} {}-{} {} {} {:?}", t.kind, t.start, t.end, t.nl, t.num, t.text));
            if t.kind == T_EOF {
                break;
            }
            continue;
        }
        n += 1;
        let mut text = if k == T_PUNCT { lx.punct_text(lx.q_punct) } else { lex_text(&lx, lx.q_from, lx.q_to) };
        let mut num = 0.0;
        if k == T_NUM {
            num = lx.q_num;
            text = String::new();
        }
        if k == T_IDENT {
            after_word(&mut lx, words_regex(&text), words_head(&text));
        }
        out.push(format!("{} {}-{} {} {} {:?}", k, lx.q_start, lx.at_pos(), lx.q_nl, num, text));
    }
    out.push(lx.error.clone());
    (out, n)
}

#[test]
fn quick_tokens_are_the_same() {
    let cases = include_str!("cases.txt");
    let mut srcs: Vec<String> = cases.lines().map(String::from).collect();
    srcs.push(String::from(cases));
    for s in [
        "#!hash bang\nlet a = 1",
        "a\n/re/g; b / c / d; (a) / 2; if (x) /re/.test(y); while(a)/x/.y; a[0] / 2; a++ / 2; b\n++\n/x/",
        "return /x/; typeof /x/; this / 2; a.in / 2; yield /re/",
        "0 00 017 08 1.5 1. .5 1e3 1E-3 0x1f 0b11 1_000 12n 123456789012345 1234567890123456 99999999999999999999 1..toString() 3in x",
        "'' \"\" 'a\\n' 'é' '\u{2028}' \"it's\" 'a\\\nb' 'long text here, more than eight'",
        "a?.b a?.5:1 a??b a??=c a**=b a>>>=b ... .. . => == === !== < << <<= <!-- x\n--> y\n1",
        "h\\u0061 \\u0061b caf\u{e9} x\u{e9}y $ _ $_a1 #p #\\u0061 `t${a + `n${b}`}e` `` @ ~",
        "'open", "\"a\nb\"", "/* open", "a \\ b", "1a", "// end", "/* a\n */ b // c\n d", "\u{feff}a\u{a0}b\u{2028}c", "\u{7f} \u{1}",
    ] {
        srcs.push(String::from(s));
    }
    let mut n = 0;
    for s in srcs.iter() {
        let (q, k) = quick(s);
        assert_eq!(q, plain(s), "{}", s);
        n += k;
    }
    assert!(n > 1000, "{}", n);
}
