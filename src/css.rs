//! CSS parsing, selector matching and computed styles.

use crate::html::{Dom, Id};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Len {
    Auto,
    Px(f32),
    Pct(f32),
}

impl Len {
    /// Turn the length into pixels; `None` means auto.
    pub fn px(self, base: f32) -> Option<f32> {
        match self {
            Len::Auto => None,
            Len::Px(v) => Some(v),
            Len::Pct(p) => Some(base * p / 100.0),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Display {
    None,
    Inline,
    Block,
    ListItem,
    Table,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Sides are always ordered top, right, bottom, left.
#[derive(Clone, Debug)]
pub struct Style {
    // Inherited
    pub color: u32,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
    pub underline: bool,
    pub align: Align,
    pub pre: bool,
    pub nowrap: bool,
    pub line_height: f32,
    pub bullets: bool,
    pub hidden: bool,
    // Not inherited
    pub display: Display,
    pub bg: Option<u32>,
    pub margin: [Len; 4],
    pub padding: [Len; 4],
    pub border: [f32; 4],
    pub border_color: Option<u32>,
    pub width: Len,
    pub max_width: Len,
    pub border_box: bool,
}

impl Style {
    pub fn root() -> Style {
        Style {
            color: 0x1b1b1f,
            size: 16.0,
            bold: false,
            italic: false,
            mono: false,
            underline: false,
            align: Align::Left,
            pre: false,
            nowrap: false,
            line_height: 1.4,
            bullets: true,
            hidden: false,
            display: Display::Block,
            bg: None,
            margin: [Len::Px(0.0); 4],
            padding: [Len::Px(0.0); 4],
            border: [0.0; 4],
            border_color: None,
            width: Len::Auto,
            max_width: Len::Auto,
            border_box: false,
        }
    }

    fn child(&self) -> Style {
        Style {
            display: Display::Inline,
            bg: None,
            margin: [Len::Px(0.0); 4],
            padding: [Len::Px(0.0); 4],
            border: [0.0; 4],
            border_color: None,
            width: Len::Auto,
            max_width: Len::Auto,
            border_box: false,
            ..self.clone()
        }
    }
}

/// The browser's built-in styles.
const DEFAULTS: &str = "
html,body,div,p,h1,h2,h3,h4,h5,h6,ul,ol,dl,dt,dd,pre,blockquote,hr,form,fieldset,legend,address,
article,aside,footer,header,main,nav,section,figure,figcaption,details,summary,center,tr,td,th,
tbody,thead,tfoot,caption{display:block}
head,script,style,template,title,meta,link,svg,canvas,video,audio,iframe,object,datalist,
noembed,option{display:none}
li{display:list-item} table{display:table;text-align:left}
body{margin:8px} p,dl,ul,ol{margin:1em 0} ul,ol{padding-left:40px} dd{margin-left:40px}
li ul,li ol{margin:0}
h1{font-size:2em;margin:.67em 0} h2{font-size:1.5em;margin:.83em 0}
h3{font-size:1.17em;margin:1em 0} h4{margin:1.33em 0}
h5{font-size:.83em;margin:1.67em 0} h6{font-size:.67em;margin:2em 0}
h1,h2,h3,h4,h5,h6,b,strong,th,dt{font-weight:bold} i,em,cite,var,dfn,address{font-style:italic}
pre,code,kbd,samp,tt{font-family:monospace} pre{white-space:pre;margin:1em 0}
blockquote,figure{margin:1em 40px} small,sub,sup{font-size:.83em}
a{color:#0b57d0;text-decoration:underline} u,ins{text-decoration:underline}
hr{border-top:1px solid #b8b8c0;margin:.5em 0} center{text-align:center}
td,th{padding:1px} th,caption{text-align:center} fieldset{border:1px solid #b8b8c0;padding:8px}
";

#[derive(Default, Debug)]
struct Simple {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
}

struct Selector {
    /// Each part, and whether it must be a direct child of the part before it.
    parts: Vec<(Simple, bool)>,
    specificity: u32,
    rule: usize,
}

struct Decl {
    name: String,
    value: String,
    important: bool,
}

struct Rule {
    decls: Vec<Decl>,
    author: bool,
}

pub struct Sheet {
    rules: Vec<Rule>,
    selectors: Vec<Selector>,
    /// Selectors grouped by the last part, so each element only checks likely matches.
    index: HashMap<String, Vec<usize>>,
    vars: HashMap<String, String>,
    vw: f32,
    vh: f32,
}

impl Sheet {
    pub fn new(sources: &[String], vw: f32, vh: f32) -> Sheet {
        let mut s = Sheet {
            rules: Vec::new(),
            selectors: Vec::new(),
            index: HashMap::new(),
            vars: HashMap::new(),
            vw,
            vh,
        };
        s.parse(DEFAULTS, false, 0);
        for src in sources {
            s.parse(&strip_comments(src), true, 0);
        }
        s
    }

    fn parse(&mut self, src: &str, author: bool, depth: u32) {
        let mut rest = src;
        while let Some(p) = rest.find(|c| matches!(c, '{' | ';' | '}')) {
            let prelude = rest[..p].trim();
            let open = rest.as_bytes()[p] == b'{';
            rest = &rest[p + 1..];
            if !open {
                continue; // such as @import or a stray bracket
            }
            let end = block_end(rest);
            let body = &rest[..end];
            rest = rest.get(end + 1..).unwrap_or("");

            if let Some(at) = prelude.strip_prefix('@') {
                let at = at.to_ascii_lowercase();
                let include = match at.strip_prefix("media") {
                    Some(query) => media_matches(query, self.vw),
                    None => at.starts_with("layer"),
                };
                if include && depth < 8 {
                    self.parse(body, author, depth + 1);
                }
                continue;
            }
            let decls = parse_decls(body);
            let rule = self.rules.len();
            for text in prelude.split(',') {
                let Some((parts, specificity)) = parse_selector(text) else { continue };
                let last = &parts[parts.len() - 1].0;
                if parts.len() == 1 && matches!(last.tag.as_deref(), Some("html" | "body")) {
                    for d in decls.iter().filter(|d| d.name.starts_with("--")) {
                        self.vars.insert(d.name.clone(), d.value.clone());
                    }
                }
                let key = if let Some(id) = &last.id {
                    format!("#{id}")
                } else if let Some(c) = last.classes.first() {
                    format!(".{c}")
                } else {
                    last.tag.clone().unwrap_or_else(|| "*".into())
                };
                self.index.entry(key).or_default().push(self.selectors.len());
                self.selectors.push(Selector { parts, specificity, rule });
            }
            self.rules.push(Rule { decls, author });
        }
    }

    /// Work out an element's final style from its parent's style and all matching rules.
    pub fn compute(&self, dom: &Dom, id: Id, parent: &Style) -> Style {
        let mut st = parent.child();
        let tag = dom.tag(id);
        apply_attributes(dom, id, tag, &mut st);

        let mut keys = vec!["*".to_string(), tag.to_string()];
        if let Some(v) = dom.attr(id, "id") {
            keys.push(format!("#{v}"));
        }
        for c in dom.attr(id, "class").unwrap_or("").split_whitespace() {
            keys.push(format!(".{c}"));
        }
        // (important, author, specificity, order) decides which declaration wins.
        let mut found: Vec<((bool, bool, u32, usize), &Decl)> = Vec::new();
        for list in keys.iter().filter_map(|k| self.index.get(k)) {
            for &si in list {
                let sel = &self.selectors[si];
                if matches(dom, id, &sel.parts) {
                    let rule = &self.rules[sel.rule];
                    for d in &rule.decls {
                        found.push(((d.important, rule.author, sel.specificity, sel.rule), d));
                    }
                }
            }
        }
        let inline = dom.attr(id, "style").map(parse_decls).unwrap_or_default();
        for d in &inline {
            found.push(((d.important, true, u32::MAX, usize::MAX), d));
        }
        found.sort_by_key(|f| f.0);

        // Font size goes first because em units depend on it.
        for (_, d) in found.iter().filter(|f| f.1.name == "font-size" || f.1.name == "font") {
            let value = self.resolve_vars(&d.value);
            let size = if d.name == "font" {
                split_spaces(&value).iter().find_map(|t| {
                    let t = t.split('/').next().unwrap_or("");
                    t.starts_with(|c: char| c.is_ascii_digit() || c == '.')
                        .then(|| self.font_size(t, parent.size))
                        .flatten()
                        .filter(|_| t.parse::<f32>().is_err())
                })
            } else {
                self.font_size(&value, parent.size)
            };
            if let Some(v) = size {
                st.size = v;
            }
        }
        for (key, d) in &found {
            // Page-wide attribute hints such as bgcolor beat built-in styles only.
            let value = self.resolve_vars(&d.value);
            self.apply(&mut st, parent, &d.name, &value);
            if !key.1 {
                apply_attributes(dom, id, tag, &mut st);
            }
        }
        if dom.attr(id, "hidden").is_some() {
            st.display = Display::None;
        } else if tag == "table" && st.display != Display::None {
            st.display = Display::Table;
        }
        st
    }

    fn resolve_vars(&self, value: &str) -> String {
        let mut v = value.to_string();
        // Limits stop variables that refer to themselves from growing forever.
        for _ in 0..8 {
            let Some(start) = v.find("var(") else { break };
            let inner = &v[start + 4..];
            let mut depth = 1;
            let Some(end) = inner.bytes().position(|c| {
                depth += (c == b'(') as i32 - (c == b')') as i32;
                depth == 0
            }) else {
                break;
            };
            let (name, fallback) = inner[..end].split_once(',').unwrap_or((&inner[..end], ""));
            let new = self.vars.get(name.trim()).map_or(fallback.trim(), |s| s.as_str());
            v = format!("{}{}{}", &v[..start], new, &inner[end + 1..]);
            if v.len() > 2000 {
                return String::new();
            }
        }
        v
    }

    fn font_size(&self, v: &str, parent: f32) -> Option<f32> {
        let px = match v.trim() {
            "xx-small" => 9.0,
            "x-small" => 10.0,
            "small" => 13.0,
            "medium" => 16.0,
            "large" => 18.0,
            "x-large" => 24.0,
            "xx-large" => 32.0,
            "smaller" => parent * 0.83,
            "larger" => parent * 1.2,
            v => self.len(v, parent)?.px(parent)?,
        };
        Some(px.clamp(1.0, 200.0))
    }

    fn len(&self, v: &str, em: f32) -> Option<Len> {
        let v = v.trim().to_ascii_lowercase();
        if v == "auto" || v == "none" {
            return Some(Len::Auto);
        }
        let split = v
            .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+')))
            .unwrap_or(v.len());
        let n: f32 = v[..split].parse().ok()?;
        if !n.is_finite() {
            return None;
        }
        let px = match &v[split..] {
            "" if n == 0.0 => 0.0,
            "px" => n,
            "em" => n * em,
            "rem" => n * 16.0,
            "pt" => n * 4.0 / 3.0,
            "ch" | "ex" => n * em * 0.5,
            "vw" => n * self.vw / 100.0,
            "vh" => n * self.vh / 100.0,
            "%" => return Some(Len::Pct(n.clamp(-1000.0, 1000.0))),
            _ => return None,
        };
        Some(Len::Px(px.clamp(-10_000.0, 10_000.0)))
    }

    fn sides(&self, v: &str, em: f32) -> Option<[Len; 4]> {
        let l: Option<Vec<Len>> = split_spaces(v).iter().map(|t| self.len(t, em)).collect();
        let l = l?;
        Some(match l.len() {
            1 => [l[0]; 4],
            2 => [l[0], l[1], l[0], l[1]],
            3 => [l[0], l[1], l[2], l[1]],
            4 => [l[0], l[1], l[2], l[3]],
            _ => return None,
        })
    }

    fn apply(&self, st: &mut Style, parent: &Style, name: &str, value: &str) {
        let em = st.size;
        let v = value.trim();
        let low = v.to_ascii_lowercase();
        match name {
            "color" => {
                if low == "inherit" {
                    st.color = parent.color;
                } else if let Some(Some(c)) = color(&low) {
                    st.color = c;
                }
            }
            "background-color" | "background" => {
                if let Some(c) = color(&low) {
                    st.bg = c;
                } else if let Some(c) = split_spaces(&low).iter().find_map(|t| color(t)) {
                    st.bg = c;
                } else if low == "none" {
                    st.bg = None;
                }
            }
            "font-weight" => {
                st.bold = match low.as_str() {
                    "bold" | "bolder" => true,
                    "normal" | "lighter" => false,
                    n => n.parse::<f32>().map_or(st.bold, |n| n >= 600.0),
                }
            }
            "font-style" => st.italic = low == "italic" || low == "oblique",
            "font-family" => st.mono = low.contains("mono") || low.contains("courier"),
            "font" => {
                let words = split_spaces(&low);
                st.bold = words.iter().any(|w| w == "bold" || w == "700");
                st.italic = words.iter().any(|w| w == "italic");
                st.mono = low.contains("mono");
            }
            "text-decoration" | "text-decoration-line" => {
                if low.contains("underline") {
                    st.underline = true;
                } else if low.contains("none") {
                    st.underline = false;
                }
            }
            "text-align" => {
                st.align = match low.as_str() {
                    "center" | "-webkit-center" => Align::Center,
                    "right" | "end" => Align::Right,
                    "inherit" => parent.align,
                    _ => Align::Left,
                }
            }
            "white-space" => {
                st.pre = low.starts_with("pre") && low != "pre-line";
                st.nowrap = low == "nowrap" || low == "pre";
            }
            "line-height" => {
                let lh = match low.parse::<f32>() {
                    Ok(n) => Some(n),
                    Err(_) if low == "normal" => Some(1.4),
                    Err(_) => self.len(&low, em).and_then(|l| l.px(em)).map(|p| p / em),
                };
                if let Some(n) = lh.filter(|n| n.is_finite()) {
                    // Very small values hide text, so keep lines readable.
                    st.line_height = n.clamp(0.9, 5.0);
                }
            }
            "list-style" | "list-style-type" => st.bullets = !low.contains("none"),
            "visibility" => st.hidden = low == "hidden" || low == "collapse",
            "display" => {
                st.display = match low.as_str() {
                    "none" => Display::None,
                    "block" | "flex" | "grid" | "flow-root" => Display::Block,
                    "list-item" => Display::ListItem,
                    "table" | "table-row" | "table-cell" => Display::Block,
                    "inline" | "inline-block" | "inline-flex" | "contents" => Display::Inline,
                    _ => st.display,
                }
            }
            "margin" => {
                if let Some(s) = self.sides(&low, em) {
                    st.margin = s;
                }
            }
            "padding" => {
                if let Some(s) = self.sides(&low, em) {
                    st.padding = s;
                }
            }
            "width" => set(&mut st.width, self.len(&low, em)),
            "max-width" => set(&mut st.max_width, self.len(&low, em)),
            "box-sizing" => st.border_box = low == "border-box",
            "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => {
                let words = split_spaces(&low);
                let none = words.iter().any(|w| w == "none" || w == "hidden");
                let width = words.iter().find_map(|w| self.len(w, em)?.px(0.0)).unwrap_or(1.0);
                let width = if none || words.is_empty() { 0.0 } else { width.clamp(0.0, 100.0) };
                match side(name) {
                    Some(i) => st.border[i] = width,
                    None => st.border = [width; 4],
                }
                if let Some(c) = words.iter().find_map(|w| color(w)) {
                    st.border_color = c;
                }
            }
            "border-color" => {
                if let Some(c) = color(&low) {
                    st.border_color = c;
                }
            }
            _ => {
                if let Some(i) = side(name) {
                    if name.starts_with("margin-") {
                        set(&mut st.margin[i], self.len(&low, em));
                    } else if name.starts_with("padding-") {
                        set(&mut st.padding[i], self.len(&low, em));
                    }
                }
            }
        }
    }
}

fn set(target: &mut Len, value: Option<Len>) {
    if let Some(v) = value {
        *target = v;
    }
}

fn side(name: &str) -> Option<usize> {
    ["-top", "-right", "-bottom", "-left"].iter().position(|s| name.ends_with(s))
}

/// Old HTML attributes that still set colours and sizes, such as bgcolor.
fn apply_attributes(dom: &Dom, id: Id, tag: &str, st: &mut Style) {
    if let Some(Some(c)) = dom.attr(id, "bgcolor").and_then(attr_color) {
        st.bg = Some(c);
    }
    if tag == "font" {
        if let Some(Some(c)) = dom.attr(id, "color").and_then(attr_color) {
            st.color = c;
        }
    }
    if matches!(tag, "table" | "td" | "th") {
        if let Some(w) = dom.attr(id, "width") {
            let number = |s: &str| s.trim().parse::<f32>().ok().filter(|n| (0.0..=10_000.0).contains(n));
            match w.strip_suffix('%') {
                Some(p) => set(&mut st.width, number(p).map(Len::Pct)),
                None => set(&mut st.width, number(w).map(Len::Px)),
            }
        }
    }
    match (tag, dom.attr(id, "align")) {
        ("table", Some("center")) => {
            st.margin[1] = Len::Auto;
            st.margin[3] = Len::Auto;
        }
        ("table" | "img", _) => {}
        (_, Some("center")) => st.align = Align::Center,
        (_, Some("right")) => st.align = Align::Right,
        _ => {}
    }
    // <center> also centres tables placed directly inside it.
    if tag == "table" && dom.nodes[id].parent.is_some_and(|p| dom.tag(p) == "center") {
        st.margin[1] = Len::Auto;
        st.margin[3] = Len::Auto;
    }
}

fn attr_color(v: &str) -> Option<Option<u32>> {
    let v = v.trim().to_ascii_lowercase();
    color(&v).or_else(|| color(&format!("#{v}")))
}

fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find("/*") {
        out.push_str(&rest[..p]);
        rest = rest[p + 2..].find("*/").map_or("", |e| &rest[p + 2 + e + 2..]);
    }
    out.push_str(rest);
    out
}

/// Find the `}` that closes a block, skipping nested blocks and quoted text.
fn block_end(s: &str) -> usize {
    let (mut depth, mut quote, mut skip) = (0, 0u8, false);
    for (i, c) in s.bytes().enumerate() {
        if skip {
            skip = false;
        } else if c == b'\\' {
            skip = true;
        } else if quote != 0 {
            if c == quote || c == b'\n' {
                quote = 0;
            }
        } else {
            match c {
                b'"' | b'\'' => quote = c,
                b'{' => depth += 1,
                b'}' if depth == 0 => return i,
                b'}' => depth -= 1,
                _ => {}
            }
        }
    }
    s.len()
}

fn media_matches(query: &str, vw: f32) -> bool {
    let term = |t: &str| {
        let t = t.trim().trim_start_matches("only ").trim();
        if matches!(t, "" | "all" | "screen") {
            return true;
        }
        let t = t.trim_start_matches('(').trim_end_matches(')');
        let Some((name, value)) = t.split_once(':') else { return false };
        let value = value.trim();
        let size = || {
            if let Some(v) = value.strip_suffix("px") {
                v.parse::<f32>().ok()
            } else {
                let v = value.strip_suffix("rem").or(value.strip_suffix("em"))?;
                v.parse::<f32>().ok().map(|n| n * 16.0)
            }
        };
        match name.trim() {
            "max-width" => size().is_some_and(|n| vw <= n),
            "min-width" => size().is_some_and(|n| vw >= n),
            "prefers-color-scheme" => value == "light",
            _ => false,
        }
    };
    query.split(',').any(|q| q.split(" and ").all(term))
}

fn parse_decls(body: &str) -> Vec<Decl> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0i32, 0);
    let mut add = |text: &str| {
        let Some((name, value)) = text.split_once(':') else { return };
        let name = name.trim();
        let (value, important) = match value.trim().strip_suffix("!important") {
            Some(v) => (v.trim(), true),
            None => (value.trim(), false),
        };
        // Custom property names are case-sensitive; normal ones are not.
        let name =
            if name.starts_with("--") { name.to_string() } else { name.to_ascii_lowercase() };
        out.push(Decl { name, value: value.to_string(), important });
    };
    // Semicolons inside brackets, such as in url(data:...;...), do not end a value.
    for (i, c) in body.bytes().enumerate() {
        match c {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b';' if depth <= 0 => {
                add(&body[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    add(&body[start..]);
    out
}

/// Parse one selector. Returns `None` if it uses something unsupported.
fn parse_selector(text: &str) -> Option<(Vec<(Simple, bool)>, u32)> {
    let spaced = text.replace('>', " > ");
    let mut parts = Vec::new();
    let (mut child, mut specificity) = (false, 0);
    for word in spaced.split_whitespace() {
        if word == ">" {
            child = true;
            continue;
        }
        let word = match word {
            ":root" => "html",
            w => w.strip_suffix(":link").unwrap_or(w),
        };
        if word.is_empty() || word.contains(|c| matches!(c, ':' | '[' | ']' | '+' | '~' | '(' | ')' | '\\' | '&')) {
            return None;
        }
        let mut simple = Simple::default();
        let mut rest = word;
        while !rest.is_empty() {
            let kind = rest.as_bytes()[0];
            let from = matches!(kind, b'.' | b'#' | b'*') as usize;
            let len = rest[from..].find(|c| matches!(c, '.' | '#')).map_or(rest.len(), |p| p + from);
            let name = rest[from..len].to_string();
            if name.is_empty() && kind != b'*' {
                return None;
            }
            match kind {
                b'.' => {
                    simple.classes.push(name);
                    specificity += 1_000;
                }
                b'#' => {
                    simple.id = Some(name);
                    specificity += 1_000_000;
                }
                b'*' => {}
                _ => {
                    simple.tag = Some(name.to_ascii_lowercase());
                    specificity += 1;
                }
            }
            rest = &rest[len..];
        }
        parts.push((simple, child));
        child = false;
    }
    (!parts.is_empty() && !child && parts.len() <= 12).then_some((parts, specificity))
}

fn matches_simple(dom: &Dom, id: Id, s: &Simple) -> bool {
    s.tag.as_ref().is_none_or(|t| t == dom.tag(id))
        && s.id.as_ref().is_none_or(|v| Some(v.as_str()) == dom.attr(id, "id"))
        && (s.classes.is_empty() || {
            let have = dom.attr(id, "class").unwrap_or("");
            s.classes.iter().all(|c| have.split_whitespace().any(|h| h == c))
        })
}

fn matches(dom: &Dom, id: Id, parts: &[(Simple, bool)]) -> bool {
    let Some(((simple, direct), before)) = parts.split_last() else { return true };
    if !matches_simple(dom, id, simple) {
        return false;
    }
    if before.is_empty() {
        return true;
    }
    // Walk up greedily. A direct-child step must match the very next parent.
    let mut at = dom.nodes[id].parent;
    let mut need_direct = *direct;
    let mut left = before;
    while let (Some(p), Some(((s, d), rest))) = (at, left.split_last()) {
        if matches_simple(dom, p, s) {
            left = rest;
            need_direct = *d;
        } else if need_direct {
            return false;
        }
        at = dom.nodes[p].parent;
    }
    left.is_empty()
}

/// Split on spaces that are not inside brackets.
fn split_spaces(s: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut depth = 0;
    for c in s.chars() {
        depth += (c == '(') as i32 - (c == ')') as i32;
        if c.is_whitespace() && depth <= 0 {
            out.push(String::new());
        } else if let Some(last) = out.last_mut() {
            last.push(c);
        }
    }
    out.retain(|w| !w.is_empty());
    out
}

/// Parse a colour. `Some(None)` means transparent; `None` means it isn't a colour.
pub fn color(v: &str) -> Option<Option<u32>> {
    let v = v.trim();
    // light-dark(a, b): pages always use their light colours here.
    if let Some(args) = v.strip_prefix("light-dark(").and_then(|a| a.strip_suffix(')')) {
        let mut depth = 0;
        let end = args.bytes().position(|c| {
            depth += (c == b'(') as i32 - (c == b')') as i32;
            c == b',' && depth == 0
        })?;
        let light = &args[..end];
        return if light.contains("light-dark") { None } else { color(light) };
    }
    if let Some(h) = v.strip_prefix('#') {
        if !h.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let full: String = match h.len() {
            3 | 4 => h.chars().flat_map(|c| [c, c]).collect(),
            6 | 8 => h.to_string(),
            _ => return None,
        };
        if full.len() == 8 && u8::from_str_radix(&full[6..], 16).ok()? < 26 {
            return Some(None);
        }
        return u32::from_str_radix(&full[..6], 16).ok().map(Some);
    }
    if let Some(args) = v.strip_prefix("rgba(").or(v.strip_prefix("rgb(")) {
        let args = args.strip_suffix(')')?;
        let n: Vec<f32> = args
            .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .enumerate()
            .map(|(i, s)| match s.strip_suffix('%') {
                Some(p) => p.parse::<f32>().map(|p| p / 100.0 * if i < 3 { 255.0 } else { 1.0 }),
                None => s.parse::<f32>(),
            })
            .collect::<Result<_, _>>()
            .ok()?;
        if n.len() < 3 {
            return None;
        }
        if n.get(3).is_some_and(|&a| a < 0.1) {
            return Some(None);
        }
        let byte = |f: f32| f.clamp(0.0, 255.0) as u32;
        return Some(Some(byte(n[0]) << 16 | byte(n[1]) << 8 | byte(n[2])));
    }
    Some(Some(match v {
        "transparent" => return Some(None),
        "black" => 0x000000,
        "white" => 0xffffff,
        "red" => 0xff0000,
        "green" => 0x008000,
        "lime" => 0x00ff00,
        "blue" => 0x0000ff,
        "yellow" => 0xffff00,
        "orange" => 0xffa500,
        "purple" => 0x800080,
        "pink" => 0xffc0cb,
        "gray" | "grey" => 0x808080,
        "lightgray" | "lightgrey" => 0xd3d3d3,
        "darkgray" | "darkgrey" => 0xa9a9a9,
        "silver" => 0xc0c0c0,
        "maroon" => 0x800000,
        "navy" => 0x000080,
        "teal" => 0x008080,
        "olive" => 0x808000,
        "aqua" | "cyan" => 0x00ffff,
        "fuchsia" | "magenta" => 0xff00ff,
        "brown" => 0xa52a2a,
        "gold" => 0xffd700,
        "whitesmoke" => 0xf5f5f5,
        "beige" => 0xf5f5dc,
        "tomato" => 0xff6347,
        "crimson" => 0xdc143c,
        "darkblue" => 0x00008b,
        "lightblue" => 0xadd8e6,
        "darkgreen" => 0x006400,
        "lightgreen" => 0x90ee90,
        _ => return None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::parse;

    fn style(css: &str, html: &str, tag: &str) -> Style {
        let dom = parse(html);
        let sheet = Sheet::new(&[css.to_string()], 1000.0, 700.0);
        sheet.compute(&dom, dom.find(tag).unwrap(), &Style::root())
    }

    #[test]
    fn specificity_and_important() {
        let css = "#x{color:red} .c{color:blue} p{color:lime}";
        assert_eq!(style(css, "<p id=x class=c>", "p").color, 0xff0000);
        let css = "#x{color:red} p{color:lime!important}";
        assert_eq!(style(css, "<p id=x>", "p").color, 0x00ff00);
    }

    #[test]
    fn combinators() {
        let html = "<div class=a><section><p>";
        assert_eq!(style(".a p{color:red}", html, "p").color, 0xff0000);
        assert_ne!(style(".a>p{color:red}", html, "p").color, 0xff0000);
        assert_eq!(style(".a > section > p{color:red}", html, "p").color, 0xff0000);
    }

    #[test]
    fn media_variables_and_lengths() {
        assert_ne!(style("@media (max-width:700px){p{color:red}}", "<p>", "p").color, 0xff0000);
        assert_eq!(style("@media screen and (min-width:700px){p{color:red}}", "<p>", "p").color, 0xff0000);
        assert_eq!(style(":root{--c:#f00} p{color:var(--c)}", "<p>", "p").color, 0xff0000);
        assert_eq!(style("p{color:var(--no, blue)}", "<p>", "p").color, 0x0000ff);
        style(":root{--a:var(--a) var(--a)} p{color:var(--a)}", "<p>", "p");
        let s = style("p{font-size:20px;margin:1em auto}", "<p>", "p");
        assert_eq!(s.margin, [Len::Px(20.0), Len::Auto, Len::Px(20.0), Len::Auto]);
        assert_eq!(style("p{font:bold 14px/1.5 Arial}", "<p>", "p").size, 14.0);
    }

    #[test]
    fn tables_and_light_dark() {
        assert_eq!(style("", "<table><tr><td>x", "table").display, Display::Table);
        assert_eq!(style("table{display:none}", "<table>", "table").display, Display::None);
        assert_eq!(style("p{background:light-dark(#eee,#222)}", "<p>", "p").bg, Some(0xeeeeee));
        assert_eq!(style("p{color:light-dark(rgb(255,0,0), #222)}", "<p>", "p").color, 0xff0000);
    }

    #[test]
    fn survives_broken_input() {
        for s in ["{", "}", "a{", "@media", "a{b:c", "é{é:é}", "/*", "a{color:#é}", "..a{}", "*{}", "a{width:NaNpx}", "a{x:var(}"] {
            style(s, "<p style='é;:;color:rgb(1,2'>", "p");
        }
    }
}
