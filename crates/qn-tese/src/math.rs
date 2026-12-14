//! LaTeX math, as notes write it (the same syntax KaTeX draws on screen),
//! turned into Typst math.
//!
//! The two are like two dialects of one language: `\frac{a}{b}` is
//! `frac(a, b)`, `x^{2n}` is `x^(2 n)`, `\alpha` is `alpha`. This module
//! translates the common vocabulary (Greek letters, operators, relations,
//! arrows, fractions, roots, accents, fonts, text, matrices, cases and
//! aligned lines) and never lets the Typst source break:
//!
//! - letters are written one by one with a space between them, because
//!   `ab` in LaTeX is a times b, but in Typst it would be a variable `ab`;
//! - every character Typst treats specially is escaped;
//! - inside an argument (of `frac`, a script, an accent...) the brackets,
//!   commas, semicolons and colons of the note are escaped too, so an
//!   interval such as `[0, 1)` cannot close the argument early;
//! - a command it does not know is written as its own text (`\foo`), so the
//!   reader sees what was typed instead of a missing symbol.

/// How deep groups may nest before the rest is written as text: a guard
/// against a note built to exhaust the stack.
const MAX_DEPTH: usize = 64;

/// One piece of LaTeX.
#[derive(Clone, Debug, PartialEq)]
enum Token {
    /// `\name` (letters) or `\c` (one other character).
    Command(String),
    Open,
    Close,
    Sup,
    Sub,
    /// `&`: a column break in matrices and aligned lines.
    Align,
    /// `\\`: a row break.
    Row,
    Char(char),
}

/// Splits LaTeX into tokens. Math ignores spaces, so they are no tokens;
/// the second list says, for each token, whether a space came before it,
/// which text inside `\text{…}` keeps.
fn tokenize(tex: &str) -> (Vec<Token>, Vec<bool>) {
    let mut tokens = Vec::new();
    let mut spaced = Vec::new();
    let mut space = false;
    let mut chars = tex.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.peek().copied() {
                Some('\\') => {
                    chars.next();
                    push(&mut tokens, &mut spaced, &mut space, Token::Row);
                }
                Some(l) if l.is_ascii_alphabetic() => {
                    let mut name = String::new();
                    while let Some(&l) = chars.peek().filter(|l| l.is_ascii_alphabetic()) {
                        name.push(l);
                        chars.next();
                    }
                    push(&mut tokens, &mut spaced, &mut space, Token::Command(name));
                }
                Some(other) => {
                    chars.next();
                    push(
                        &mut tokens,
                        &mut spaced,
                        &mut space,
                        Token::Command(other.to_string()),
                    );
                }
                None => push(&mut tokens, &mut spaced, &mut space, Token::Char('\\')),
            },
            '{' => push(&mut tokens, &mut spaced, &mut space, Token::Open),
            '}' => push(&mut tokens, &mut spaced, &mut space, Token::Close),
            '^' => push(&mut tokens, &mut spaced, &mut space, Token::Sup),
            '_' => push(&mut tokens, &mut spaced, &mut space, Token::Sub),
            '&' => push(&mut tokens, &mut spaced, &mut space, Token::Align),
            c if c.is_whitespace() => space = true,
            // `%` starts a comment that runs to the end of the line.
            '%' => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            c => push(&mut tokens, &mut spaced, &mut space, Token::Char(c)),
        }
    }
    (tokens, spaced)
}

/// Adds a token, noting whether a space came before it.
fn push(tokens: &mut Vec<Token>, spaced: &mut Vec<bool>, space: &mut bool, token: Token) {
    tokens.push(token);
    spaced.push(std::mem::take(space));
}

/// Typst's name for a LaTeX command that is a single symbol or operator.
fn symbol(name: &str) -> Option<&'static str> {
    Some(match name {
        // Greek, lower case: LaTeX's \epsilon and \phi are Typst's ".alt"
        // forms, and the other way round for \varepsilon and \varphi.
        "alpha" => "alpha",
        "beta" => "beta",
        "gamma" => "gamma",
        "delta" => "delta",
        "epsilon" => "epsilon.alt",
        "varepsilon" => "epsilon",
        "zeta" => "zeta",
        "eta" => "eta",
        "theta" => "theta",
        "vartheta" => "theta.alt",
        "iota" => "iota",
        "kappa" => "kappa",
        "lambda" => "lambda",
        "mu" => "mu",
        "nu" => "nu",
        "xi" => "xi",
        "pi" => "pi",
        "varpi" => "pi.alt",
        "rho" => "rho",
        "varrho" => "rho.alt",
        "sigma" => "sigma",
        "varsigma" => "sigma.alt",
        "tau" => "tau",
        "upsilon" => "upsilon",
        "phi" => "phi.alt",
        "varphi" => "phi",
        "chi" => "chi",
        "psi" => "psi",
        "omega" => "omega",
        // Greek, upper case (the ones that differ from Latin letters).
        "Gamma" => "Gamma",
        "Delta" => "Delta",
        "Theta" => "Theta",
        "Lambda" => "Lambda",
        "Xi" => "Xi",
        "Pi" => "Pi",
        "Sigma" => "Sigma",
        "Upsilon" => "Upsilon",
        "Phi" => "Phi",
        "Psi" => "Psi",
        "Omega" => "Omega",
        // Big operators and named functions.
        "sum" => "sum",
        "prod" => "product",
        "coprod" => "product.co",
        "int" => "integral",
        "iint" => "integral.double",
        "iiint" => "integral.triple",
        "oint" => "integral.cont",
        "bigcup" => "union.big",
        "bigcap" => "inter.big",
        "lim" => "lim",
        "limsup" => "limsup",
        "liminf" => "liminf",
        "log" => "log",
        "ln" => "ln",
        "lg" => "lg",
        "exp" => "exp",
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "cot" => "cot",
        "sec" => "sec",
        "csc" => "csc",
        "arcsin" => "arcsin",
        "arccos" => "arccos",
        "arctan" => "arctan",
        "sinh" => "sinh",
        "cosh" => "cosh",
        "tanh" => "tanh",
        "max" => "max",
        "min" => "min",
        "sup" => "sup",
        "inf" => "inf",
        "det" => "det",
        "gcd" => "gcd",
        "arg" => "arg",
        "deg" => "deg",
        "dim" => "dim",
        "ker" => "ker",
        "Pr" => "Pr",
        // Binary operators.
        "cdot" => "dot.op",
        "times" => "times",
        "div" => "div",
        "pm" => "plus.minus",
        "mp" => "minus.plus",
        "ast" => "ast",
        "star" => "star",
        "circ" => "circle.small",
        "bullet" => "bullet",
        "oplus" => "plus.circle",
        "otimes" => "times.circle",
        "cup" => "union",
        "cap" => "inter",
        "setminus" => "without",
        "wedge" | "land" => "and",
        "vee" | "lor" => "or",
        // Relations.
        "leq" | "le" => "<=",
        "geq" | "ge" => ">=",
        "neq" | "ne" => "!=",
        "ll" => "<<",
        "gg" => ">>",
        "approx" => "approx",
        "equiv" => "equiv",
        "sim" => "tilde.op",
        "simeq" => "tilde.eq",
        "cong" => "tilde.equiv",
        "propto" => "prop",
        "in" => "in",
        "notin" => "in.not",
        "ni" => "in.rev",
        "subset" => "subset",
        "subseteq" => "subset.eq",
        "supset" => "supset",
        "supseteq" => "supset.eq",
        "perp" => "perp",
        "parallel" => "parallel",
        "mid" => "divides",
        // Arrows.
        "to" | "rightarrow" => "->",
        "leftarrow" | "gets" => "<-",
        "leftrightarrow" => "<->",
        "Rightarrow" | "implies" => "=>",
        "Leftarrow" => "arrow.l.double",
        "Leftrightarrow" | "iff" => "<=>",
        "mapsto" => "|->",
        "uparrow" => "arrow.t",
        "downarrow" => "arrow.b",
        "longrightarrow" => "-->",
        // Logic and sets.
        "forall" => "forall",
        "exists" => "exists",
        "nexists" => "exists.not",
        "neg" | "lnot" => "not",
        "emptyset" | "varnothing" => "emptyset",
        // Miscellaneous.
        "infty" => "infinity",
        "partial" => "partial",
        "nabla" => "nabla",
        "ell" => "ell",
        "aleph" => "aleph",
        "angle" => "angle",
        "degree" => "degree",
        "prime" => "prime",
        "ldots" | "dots" | "dotsc" => "dots.h",
        "cdots" | "dotsb" => "dots.c",
        "vdots" => "dots.v",
        "ddots" => "dots.down",
        "langle" => "chevron.l",
        "rangle" => "chevron.r",
        "lfloor" => "floor.l",
        "rfloor" => "floor.r",
        "lceil" => "ceil.l",
        "rceil" => "ceil.r",
        "vert" => "bar.v",
        "Vert" => "bar.v.double",
        // Spacing.
        "quad" => "quad",
        "qquad" => "wide",
        "," | "thinspace" => "thin",
        ":" | ">" | "medspace" => "med",
        ";" | "thickspace" => "thick",
        " " => "space",
        _ => return None,
    })
}

/// The Typst function for a LaTeX command that takes one argument.
fn one_argument(name: &str) -> Option<&'static str> {
    Some(match name {
        "sqrt" => "sqrt",
        "mathbf" | "boldsymbol" | "bm" => "bold",
        "mathit" => "italic",
        "mathcal" => "cal",
        "mathbb" => "bb",
        "mathsf" => "sans",
        "mathtt" => "mono",
        "mathfrak" => "frak",
        "mathrm" | "operatorname" => "upright",
        "hat" | "widehat" => "hat",
        "bar" => "macron",
        "overline" => "overline",
        "underline" => "underline",
        "vec" => "arrow",
        "dot" => "dot",
        "ddot" => "dot.double",
        "tilde" | "widetilde" => "tilde",
        "check" => "caron",
        "breve" => "breve",
        "acute" => "acute",
        "grave" => "grave",
        "overbrace" => "overbrace",
        "underbrace" => "underbrace",
        _ => return None,
    })
}

/// Turns LaTeX math into the inside of a Typst `$...$`. The result never
/// starts or ends with a space, so it stays inline unless the caller pads
/// it for a display equation.
pub fn to_typst(tex: &str) -> String {
    let (tokens, spaced) = tokenize(tex);
    let mut out = Converter {
        tokens: &tokens,
        spaced: &spaced,
        at: 0,
    }
    .sequence(0, &[]);
    let trimmed = out.trim();
    if trimmed.len() != out.len() {
        out = trimmed.to_owned();
    }
    if out.is_empty() {
        // `$$` would be an error: an empty string is nothing, written.
        out.push_str("\"\"");
    }
    out
}

/// Walks the tokens once, writing Typst as it goes.
struct Converter<'t> {
    tokens: &'t [Token],
    /// Whether a space came before each token (kept in text only).
    spaced: &'t [bool],
    at: usize,
}

impl<'t> Converter<'t> {
    /// The token about to be read, left unread.
    fn peek(&self) -> Option<&'t Token> {
        self.tokens.get(self.at)
    }

    /// Reads one token (and moves past the end when there is none).
    fn next(&mut self) -> Option<&'t Token> {
        let token = self.tokens.get(self.at);
        self.at += 1;
        token
    }

    /// Reads one token for text kept as written: a space goes into `text`
    /// first when one came before the token. `None` at the end.
    fn next_spaced(&mut self, text: &mut String) -> Option<&'t Token> {
        let token = self.tokens.get(self.at)?;
        if self.spaced.get(self.at) == Some(&true) {
            text.push(' ');
        }
        self.at += 1;
        Some(token)
    }

    /// Atoms up to the end, a closing brace, or one of `stops` (left
    /// unread), joined by spaces. `depth` > 0 means inside an argument.
    fn sequence(&mut self, depth: usize, stops: &[Token]) -> String {
        let mut parts: Vec<String> = Vec::new();
        while let Some(token) = self.peek() {
            if *token == Token::Close || stops.contains(token) {
                break;
            }
            let Some(atom) = self.atom(depth) else {
                continue;
            };
            parts.push(self.scripts(atom, depth));
        }
        parts.retain(|p| !p.is_empty());
        // A line break at the end of a group breaks nothing, and Typst
        // would read it as an escape of the closing `)` or `$`.
        while parts.last().is_some_and(|p| p == "\\") {
            parts.pop();
        }
        parts.join(" ")
    }

    /// `base` with the `^` and `_` that follow it.
    fn scripts(&mut self, mut base: String, depth: usize) -> String {
        loop {
            let mark = match self.peek() {
                Some(Token::Sup) => "^",
                Some(Token::Sub) => "_",
                _ => return base,
            };
            self.at += 1;
            if base.is_empty() {
                base.push_str("\"\"");
            }
            let argument = self.argument(depth + 1);
            base = format!("{base}{mark}({argument})");
        }
    }

    /// One argument: a braced group, or else the next single atom. An
    /// empty one (`\sqrt{}`, a `\hat` at the end) is an empty string,
    /// because Typst refuses `sqrt()` with nothing inside.
    fn argument(&mut self, depth: usize) -> String {
        if depth > MAX_DEPTH {
            return self.rest_as_text();
        }
        let argument = match self.peek() {
            Some(Token::Open) => {
                self.at += 1;
                let inner = self.sequence(depth, &[]);
                if self.peek() == Some(&Token::Close) {
                    self.at += 1;
                }
                inner
            }
            // An unbraced argument is one character, as in TeX: `\frac12` is
            // one half and `x^23` is x squared then 3, not one number.
            Some(Token::Char(c)) if c.is_ascii_digit() => {
                self.at += 1;
                c.to_string()
            }
            // A single character argument is the character alone (`x^2`);
            // a script or brace with nothing before is nothing.
            Some(Token::Char(_) | Token::Command(_)) => self.atom(depth).unwrap_or_default(),
            _ => String::new(),
        };
        if argument.is_empty() {
            "\"\"".into()
        } else {
            argument
        }
    }

    /// An optional `[...]` argument (as in `\sqrt[3]{x}`), read raw up to
    /// its closing bracket.
    fn optional(&mut self, depth: usize) -> Option<String> {
        if self.peek() != Some(&Token::Char('[')) {
            return None;
        }
        self.at += 1;
        let inner = self.sequence(depth, &[Token::Char(']')]);
        if self.peek() == Some(&Token::Char(']')) {
            self.at += 1;
        }
        Some(if inner.is_empty() {
            "\"\"".into()
        } else {
            inner
        })
    }

    /// The text of a `\text{...}` argument, as written (braces kept as
    /// written inside it), for a Typst string.
    fn raw_text(&mut self) -> String {
        if self.peek() != Some(&Token::Open) {
            return String::new();
        }
        self.at += 1;
        let mut text = String::new();
        let mut level = 0usize;
        while let Some(token) = self.next_spaced(&mut text) {
            match token {
                Token::Open => {
                    level += 1;
                    text.push('{');
                }
                Token::Close if level == 0 => break,
                Token::Close => {
                    level -= 1;
                    text.push('}');
                }
                Token::Command(name) if name.len() == 1 => text.push_str(name),
                Token::Command(name) => {
                    text.push('\\');
                    text.push_str(name);
                }
                Token::Char(c) => text.push(*c),
                Token::Sup => text.push('^'),
                Token::Sub => text.push('_'),
                Token::Align => text.push('&'),
                Token::Row => text.push(' '),
            }
        }
        text
    }

    /// Everything left, as a Typst string: what is written past the nesting
    /// guard.
    fn rest_as_text(&mut self) -> String {
        let mut text = String::new();
        while let Some(token) = self.next_spaced(&mut text) {
            match token {
                Token::Command(name) => {
                    text.push('\\');
                    text.push_str(name);
                }
                Token::Char(c) => text.push(*c),
                Token::Open => text.push('{'),
                Token::Close => text.push('}'),
                Token::Sup => text.push('^'),
                Token::Sub => text.push('_'),
                Token::Align => text.push('&'),
                Token::Row => text.push_str("\\\\"),
            }
        }
        string(&text)
    }

    /// One atom: a character, a command (with its arguments) or a group.
    /// `None` when the token was consumed and writes nothing. Every way
    /// down (a group, an argument, `\sqrt[`, `\begin`) comes back through
    /// here, so the depth guard here bounds them all: past it, the rest is
    /// text and the stack stays short.
    fn atom(&mut self, depth: usize) -> Option<String> {
        if depth > MAX_DEPTH {
            return Some(self.rest_as_text());
        }
        let token = self.next()?.clone();
        Some(match token {
            // A number is one atom: "3.14", not "3 . 1 4".
            Token::Char(c) if c.is_ascii_digit() => {
                let mut number = c.to_string();
                while let Some(&Token::Char(d)) = self.peek() {
                    let decimal_point = d == '.'
                        && matches!(self.tokens.get(self.at + 1), Some(Token::Char(n)) if n.is_ascii_digit());
                    if !(d.is_ascii_digit() || decimal_point) {
                        break;
                    }
                    number.push(d);
                    self.at += 1;
                }
                number
            }
            Token::Char(c) => char_atom(c, depth),
            Token::Open => {
                let inner = self.sequence(depth + 1, &[]);
                if self.peek() == Some(&Token::Close) {
                    self.at += 1;
                }
                // A group with a script after it stays one base (`{2^3}^4`,
                // `{a b}^2`): Typst would attach the script to its last atom.
                let grouped = inner.contains([' ', '^', '_']);
                if grouped && matches!(self.peek(), Some(Token::Sup | Token::Sub)) {
                    format!("attach({inner})")
                } else {
                    inner
                }
            }
            // A brace that closes nothing, or a script with no base handled
            // by `scripts`: nothing to write.
            Token::Close => return None,
            Token::Sup | Token::Sub => {
                self.at -= 1;
                return Some(self.scripts(String::new(), depth));
            }
            Token::Align => "&".into(),
            Token::Row => "\\".into(),
            Token::Command(name) => self.command(&name, depth),
        })
    }

    /// A command and its arguments.
    fn command(&mut self, name: &str, depth: usize) -> String {
        if let Some(symbol) = symbol(name) {
            return symbol.into();
        }
        if let Some(function) = one_argument(name) {
            if name == "sqrt"
                && let Some(index) = self.optional(depth + 1)
            {
                let radicand = self.argument(depth + 1);
                return format!("root({index}, {radicand})");
            }
            let argument = self.argument(depth + 1);
            return format!("{function}({argument})");
        }
        match name {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let top = self.argument(depth + 1);
                let bottom = self.argument(depth + 1);
                format!("frac({top}, {bottom})")
            }
            "binom" | "dbinom" | "tbinom" => {
                let top = self.argument(depth + 1);
                let bottom = self.argument(depth + 1);
                format!("binom({top}, {bottom})")
            }
            "text" | "textrm" | "mbox" | "textnormal" | "textup" => string(&self.raw_text()),
            "textbf" => format!("bold({})", string(&self.raw_text())),
            "textit" | "emph" => format!("italic({})", string(&self.raw_text())),
            // Typst sizes brackets to what they hold by itself.
            "left" | "right" | "big" | "Big" | "bigg" | "Bigg" | "bigl" | "bigr" | "Bigl"
            | "Bigr" | "biggl" | "biggr" => match self.peek() {
                Some(Token::Char('.')) => {
                    self.at += 1;
                    String::new()
                }
                _ => String::new(),
            },
            "{" | "lbrace" => "\\{".into(),
            "}" | "rbrace" => "\\}".into(),
            "|" => "bar.v.double".into(),
            // Thin negative space and alignment helpers: nothing.
            "!" | "displaystyle" | "textstyle" | "nonumber" | "notag" | "limits" | "nolimits" => {
                String::new()
            }
            "%" | "&" | "#" | "$" | "_" => format!("\\{name}"),
            "begin" => self.environment(depth),
            _ => string(&format!("\\{name}")),
        }
    }

    /// `\begin{name} ... \end{name}`: matrices, cases and aligned lines.
    fn environment(&mut self, depth: usize) -> String {
        let name = self.raw_text();
        let name = name.trim_end_matches('*');
        // An array's column spec (`{cc}`) says nothing Typst needs.
        if name == "array" && self.peek() == Some(&Token::Open) {
            self.raw_text();
        }
        let rows = self.rows(depth + 1);
        let delim = match name {
            "pmatrix" => Some("\"(\""),
            "bmatrix" => Some("\"[\""),
            "Bmatrix" => Some("\"{\""),
            "vmatrix" => Some("\"|\""),
            "Vmatrix" => Some("\"||\""),
            "matrix" | "smallmatrix" | "array" => Some("#none"),
            _ => None,
        };
        if let Some(delim) = delim {
            let body = rows
                .iter()
                .map(|cells| cells.join(", "))
                .collect::<Vec<_>>()
                .join("; ");
            return format!("mat(delim: {delim}, {body})");
        }
        if name == "cases" {
            let body = rows
                .iter()
                .map(|cells| cells.join(" & "))
                .collect::<Vec<_>>()
                .join(", ");
            return format!("cases({body})");
        }
        // aligned, align, gather, split, equation and the rest: Typst reads
        // `&` and `\` the same way inside an equation.
        rows.iter()
            .map(|cells| cells.join(" & "))
            .collect::<Vec<_>>()
            .join(" \\ ")
    }

    /// The rows and cells of an environment, up to its `\end{...}`.
    fn rows(&mut self, depth: usize) -> Vec<Vec<String>> {
        let end = Token::Command("end".into());
        let mut rows = vec![Vec::new()];
        loop {
            let cell = self.sequence(depth, &[Token::Align, Token::Row, end.clone()]);
            let row = rows.last_mut().expect("a row is always open");
            row.push(if cell.is_empty() { "\"\"".into() } else { cell });
            match self.next() {
                Some(Token::Align) => {}
                Some(Token::Row) => rows.push(Vec::new()),
                Some(Token::Command(name)) if name == "end" => {
                    self.raw_text();
                    break;
                }
                // A stray closing brace or the end of the text: done.
                _ => break,
            }
        }
        // A `\\` right before `\end` leaves an empty last row.
        if rows.len() > 1 && rows.last().is_some_and(|r| r.len() == 1 && r[0] == "\"\"") {
            rows.pop();
        }
        rows
    }
}

/// One plain character in Typst math. Inside an argument the brackets and
/// separators of the note are escaped so they cannot end the argument.
fn char_atom(c: char, depth: usize) -> String {
    match c {
        // Special in Typst math everywhere (`'` is a prime in both).
        // Braces too, which Typst math would read as a group.
        '"' | '#' | '$' | '/' | '\\' | '@' | '{' | '}' => format!("\\{c}"),
        '~' => "space".into(),
        '(' | ')' | '[' | ']' | ',' | ';' | ':' if depth > 0 => format!("\\{c}"),
        c if c.is_alphanumeric() || c.is_ascii_punctuation() || !c.is_control() => c.to_string(),
        _ => String::new(),
    }
}

/// `text` as a Typst string literal.
pub fn string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' | '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_formulas_read_as_typst() {
        let cases = [
            ("x^2", "x^(2)"),
            ("x^{2n}", "x^(2 n)"),
            ("ab", "a b"),
            ("\\frac{a}{b}", "frac(a, b)"),
            ("\\sqrt[3]{x}", "root(3, x)"),
            ("\\alpha + \\beta", "alpha + beta"),
            ("\\sum_{i=1}^{n} i", "sum_(i = 1)^(n) i"),
            ("a \\leq b", "a <= b"),
            ("\\text{se } x", "\"se \" x"),
            ("\\mathbf{v}", "bold(v)"),
            ("3.14 + 2", "3.14 + 2"),
            ("x2", "x 2"),
        ];
        for (tex, typst) in cases {
            assert_eq!(to_typst(tex), typst, "{tex}");
        }
    }

    #[test]
    fn an_unbraced_argument_is_one_character_as_in_tex() {
        assert_eq!(to_typst("\\frac12"), "frac(1, 2)");
        assert_eq!(to_typst("x^23"), "x^(2) 3");
        assert_eq!(to_typst("x^{23}"), "x^(23)");
        assert_eq!(to_typst("\\sqrt2"), "sqrt(2)");
    }

    #[test]
    fn a_group_with_a_script_stays_one_base() {
        assert_eq!(to_typst("{2^3}^4"), "attach(2^(3))^(4)");
        assert_eq!(to_typst("{a b}_1"), "attach(a b)_(1)");
        // A one-atom group needs nothing around it.
        assert_eq!(to_typst("{x}^2"), "x^(2)");
    }

    #[test]
    fn brackets_inside_an_argument_cannot_close_it() {
        assert_eq!(to_typst("\\frac{[0, 1)}{2}"), "frac(\\[ 0 \\, 1 \\), 2)");
        assert_eq!(to_typst("x_{f(a,b)}"), "x_(f \\( a \\, b \\))");
    }

    #[test]
    fn unknown_commands_and_specials_are_text() {
        assert_eq!(to_typst("\\foo"), "\"\\\\foo\"");
        assert_eq!(to_typst("a/b"), "a \\/ b");
        assert_eq!(to_typst("\\text{a\"b}"), "\"a\\\"b\"");
        assert_eq!(to_typst(""), "\"\"");
        assert_eq!(to_typst("^2"), "\"\"^(2)");
        // A row break at the end of a group would escape what closes it.
        assert_eq!(to_typst("a \\\\"), "a");
        assert_eq!(to_typst("\\frac{a \\\\}{b}"), "frac(a, b)");
    }

    #[test]
    fn matrices_cases_and_lines() {
        assert_eq!(
            to_typst("\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix}"),
            "mat(delim: \"(\", a, b; c, d)"
        );
        assert_eq!(
            to_typst("\\begin{cases} 1 & x > 0 \\\\ 0 & \\text{senão} \\end{cases}"),
            "cases(1 & x > 0, 0 & \"senão\")"
        );
        assert_eq!(
            to_typst("\\begin{aligned} a &= b \\\\ c &= d \\\\ \\end{aligned}"),
            "a & = b \\ c & = d"
        );
    }

    #[test]
    fn deep_nesting_stops_at_the_guard() {
        let tex = "{".repeat(10_000) + "x" + &"}".repeat(10_000);
        assert!(!to_typst(&tex).is_empty());
        // The other ways down are bounded too: an optional argument and
        // an environment, each inside the next.
        assert!(!to_typst(&"\\sqrt[".repeat(20_000)).is_empty());
        assert!(!to_typst(&"\\begin{matrix}".repeat(20_000)).is_empty());
        assert!(!to_typst(&"\\frac{".repeat(20_000)).is_empty());
    }

    #[test]
    fn empty_arguments_are_empty_strings() {
        assert_eq!(to_typst("\\sqrt{}"), "sqrt(\"\")");
        assert_eq!(to_typst("\\hat"), "hat(\"\")");
        assert_eq!(to_typst("\\frac{}{x}"), "frac(\"\", x)");
        assert_eq!(to_typst("\\sqrt[]{x}"), "root(\"\", x)");
    }
}
