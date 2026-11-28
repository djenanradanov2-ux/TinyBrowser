//! A small, forgiving HTML parser that builds a flat tree of nodes.

use std::collections::HashMap;

pub type Id = usize;

const MAX_NODES: usize = 200_000;
/// Layout is recursive, so nesting is capped to protect the stack.
const MAX_DEPTH: usize = 150;

pub enum Kind {
    Text(String),
    Elem { tag: String, attrs: HashMap<String, String> },
}

pub struct Node {
    pub kind: Kind,
    pub parent: Option<Id>,
    pub kids: Vec<Id>,
}

pub struct Dom {
    pub nodes: Vec<Node>,
}

impl Dom {
    pub fn tag(&self, id: Id) -> &str {
        match &self.nodes[id].kind {
            Kind::Elem { tag, .. } => tag,
            Kind::Text(_) => "",
        }
    }

    pub fn attr(&self, id: Id, name: &str) -> Option<&str> {
        match &self.nodes[id].kind {
            Kind::Elem { attrs, .. } => attrs.get(name).map(|s| s.as_str()),
            Kind::Text(_) => None,
        }
    }

    /// The text directly inside a node (used for <title> and <style>).
    pub fn text(&self, id: Id) -> String {
        let mut out = String::new();
        for &k in &self.nodes[id].kids {
            if let Kind::Text(t) = &self.nodes[k].kind {
                out.push_str(t);
            }
        }
        out
    }

    pub fn find(&self, tag: &str) -> Option<Id> {
        (0..self.nodes.len()).find(|&i| self.tag(i) == tag)
    }

    fn merge(&mut self, id: Id, new: HashMap<String, String>) {
        if let Kind::Elem { attrs, .. } = &mut self.nodes[id].kind {
            for (name, value) in new {
                attrs.entry(name).or_insert(value);
            }
        }
    }

    fn add(&mut self, parent: Id, kind: Kind) -> Id {
        let id = self.nodes.len();
        self.nodes.push(Node { kind, parent: Some(parent), kids: Vec::new() });
        self.nodes[parent].kids.push(id);
        id
    }
}

fn belongs_in_head(t: &str) -> bool {
    matches!(
        t,
        "head" | "title" | "style" | "script" | "meta" | "link" | "base" | "template" | "noscript"
    )
}

/// Close the head and open the body, if that hasn't happened yet.
fn open_body(dom: &mut Dom, stack: &mut Vec<Id>, body: &mut Option<Id>) -> Id {
    if let Some(id) = *body {
        return id;
    }
    stack.truncate(2); // keeps the root and <html>
    let id = dom.add(stack[1], Kind::Elem { tag: "body".into(), attrs: HashMap::new() });
    stack.push(id);
    *body = Some(id);
    id
}

fn is_void(t: &str) -> bool {
    matches!(
        t,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta"
            | "source" | "track" | "wbr"
    )
}

fn closes_p(t: &str) -> bool {
    matches!(
        t,
        "address" | "article" | "aside" | "blockquote" | "div" | "dl" | "fieldset" | "footer"
            | "form" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header" | "hr" | "main" | "nav"
            | "ol" | "p" | "pre" | "section" | "table" | "ul"
    )
}

/// Close the nearest open element in `targets`, unless a barrier comes first.
fn close(dom: &Dom, stack: &mut Vec<Id>, targets: &[&str], barriers: &[&str]) {
    for i in (1..stack.len()).rev() {
        let t = dom.tag(stack[i]);
        if targets.contains(&t) {
            stack.truncate(i);
            return;
        }
        if barriers.contains(&t) {
            return;
        }
    }
}

fn auto_close(dom: &Dom, stack: &mut Vec<Id>, tag: &str) {
    if closes_p(tag) {
        close(dom, stack, &["p"], &["table", "td", "th", "caption", "button"]);
    }
    match tag {
        "li" => close(dom, stack, &["li"], &["ul", "ol", "table"]),
        "dt" | "dd" => close(dom, stack, &["dt", "dd"], &["dl", "table"]),
        "tr" => close(dom, stack, &["tr"], &["table"]),
        "td" | "th" => close(dom, stack, &["td", "th"], &["tr", "table"]),
        "tbody" | "thead" | "tfoot" => {
            close(dom, stack, &["tbody", "thead", "tfoot"], &["table"])
        }
        "option" => close(dom, stack, &["option"], &["select"]),
        "a" => close(dom, stack, &["a"], &["td", "th", "table"]),
        _ => {}
    }
}

fn find_from(s: &str, from: usize, what: &str) -> Option<usize> {
    s.get(from..)?.find(what).map(|p| p + from)
}

/// Find `</tag`, ignoring case.
fn find_end_tag(b: &[u8], from: usize, tag: &str) -> usize {
    let t = tag.as_bytes();
    let mut i = from;
    while i + 2 + t.len() <= b.len() {
        if b[i] == b'<' && b[i + 1] == b'/' && b[i + 2..i + 2 + t.len()].eq_ignore_ascii_case(t) {
            return i;
        }
        i += 1;
    }
    b.len()
}

pub fn parse(s: &str) -> Dom {
    let b = s.as_bytes();
    let n = b.len();
    let root = Kind::Elem { tag: "#root".into(), attrs: HashMap::new() };
    let mut dom = Dom { nodes: vec![Node { kind: root, parent: None, kids: Vec::new() }] };
    // Pages can leave out <html> and <body>, so they're added when needed.
    let html = dom.add(0, Kind::Elem { tag: "html".into(), attrs: HashMap::new() });
    let mut stack: Vec<Id> = vec![0, html];
    let mut body = None;
    let mut i = 0;

    // Every slice below starts and ends next to an ASCII byte, so it is valid UTF-8.
    while i < n && dom.nodes.len() < MAX_NODES {
        let next = b.get(i + 1).copied().unwrap_or(0);
        if b[i] == b'<' && s[i..].starts_with("<!--") {
            i = find_from(s, i + 4, "-->").map_or(n, |p| p + 3);
        } else if b[i] == b'<' && (next == b'!' || next == b'?') {
            i = find_from(s, i, ">").map_or(n, |p| p + 1);
        } else if b[i] == b'<' && next == b'/' {
            let end = find_from(s, i, ">").unwrap_or(n);
            let name = s[i + 2..end].split_whitespace().next().unwrap_or("").to_ascii_lowercase();
            let table_tag = matches!(
                name.as_str(),
                "table" | "tr" | "td" | "th" | "tbody" | "thead" | "tfoot" | "body" | "html"
            );
            // Nothing follows </body> that needs a different parent, so it stays open.
            if name != "body" && name != "html" {
                let barriers: &[&str] = match name.as_str() {
                    "table" => &[],
                    _ if table_tag => &["table"],
                    _ => &["td", "th", "table"],
                };
                close(&dom, &mut stack, &[name.as_str()], barriers);
            }
            i = (end + 1).min(n);
        } else if b[i] == b'<' && next.is_ascii_alphabetic() {
            let mut j = i + 1;
            while j < n && !b[j].is_ascii_whitespace() && b[j] != b'>' && b[j] != b'/' {
                j += 1;
            }
            let tag = s[i + 1..j].to_ascii_lowercase();
            let mut attrs = HashMap::new();
            loop {
                while j < n && (b[j].is_ascii_whitespace() || b[j] == b'/') {
                    j += 1;
                }
                if j >= n {
                    break;
                }
                if b[j] == b'>' {
                    j += 1;
                    break;
                }
                let start = j;
                j += 1;
                while j < n && !b[j].is_ascii_whitespace() && !matches!(b[j], b'=' | b'>' | b'/') {
                    j += 1;
                }
                let name = s[start..j].to_ascii_lowercase();
                while j < n && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                let mut value = String::new();
                if j < n && b[j] == b'=' {
                    j += 1;
                    while j < n && b[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < n && (b[j] == b'"' || b[j] == b'\'') {
                        let quote = b[j];
                        let st = j + 1;
                        j = st;
                        while j < n && b[j] != quote {
                            j += 1;
                        }
                        value = decode(&s[st..j]);
                        j = (j + 1).min(n);
                    } else {
                        let st = j;
                        while j < n && !b[j].is_ascii_whitespace() && b[j] != b'>' {
                            j += 1;
                        }
                        value = decode(&s[st..j]);
                    }
                }
                attrs.entry(name).or_insert(value);
            }
            i = j;

            if tag == "html" {
                dom.merge(html, attrs);
                continue;
            }
            if !belongs_in_head(&tag) {
                let id = open_body(&mut dom, &mut stack, &mut body);
                if tag == "body" {
                    dom.merge(id, attrs);
                    continue;
                }
            }
            auto_close(&dom, &mut stack, &tag);
            let id = dom.add(*stack.last().unwrap(), Kind::Elem { tag: tag.clone(), attrs });

            if matches!(tag.as_str(), "script" | "style" | "textarea" | "title") {
                let end = find_end_tag(b, i, &tag);
                let raw = &s[i..end];
                if tag == "style" {
                    dom.add(id, Kind::Text(raw.to_string()));
                } else if tag != "script" {
                    dom.add(id, Kind::Text(decode(raw)));
                }
                i = find_from(s, end, ">").map_or(n, |p| p + 1);
            } else if !is_void(&tag) && stack.len() < MAX_DEPTH {
                stack.push(id);
            }
        } else {
            let end = find_from(s, i + 1, "<").unwrap_or_else(|| {
                // i + 1 can fall inside a multi-byte character; search bytes instead.
                b[i + 1..].iter().position(|&c| c == b'<').map_or(n, |p| p + i + 1)
            });
            let text = decode(&s[i..end]);
            if !text.trim().is_empty() {
                open_body(&mut dom, &mut stack, &mut body);
            }
            if body.is_some() {
                dom.add(*stack.last().unwrap(), Kind::Text(text));
            }
            i = end;
        }
    }
    dom
}

/// Replace entities such as `&amp;` and `&#8364;`.
pub fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        // Entity names are short ASCII, so only look a little way ahead.
        let end = rest.bytes().take(12).position(|c| c == b';');
        let found = end.and_then(|e| entity(&rest[1..e]).map(|c| (c, e)));
        match found {
            Some((c, e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    if let Some(num) = name.strip_prefix('#') {
        let code = match num.strip_prefix(|c| c == 'x' || c == 'X') {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse().ok()?,
        };
        return char::from_u32(code).filter(|&c| c != '\0');
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "euro" => '€',
        "pound" => '£',
        "mdash" => '—',
        "ndash" => '–',
        "hellip" => '…',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "laquo" => '«',
        "raquo" => '»',
        "bull" => '•',
        "middot" => '·',
        "larr" => '←',
        "rarr" => '→',
        "times" => '×',
        "eacute" => 'é',
        "euml" => 'ë',
        "iuml" => 'ï',
        "ouml" => 'ö',
        "uuml" => 'ü',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closes_paragraphs_and_list_items() {
        let d = parse("<body><p>one<p>two<ul><li>a<li>b</ul>");
        let body = d.find("body").unwrap();
        let tags: Vec<_> = d.nodes[body].kids.iter().map(|&k| d.tag(k)).collect();
        assert_eq!(tags, ["p", "p", "ul"]);
        let ul = d.find("ul").unwrap();
        assert_eq!(d.nodes[ul].kids.len(), 2);
    }

    #[test]
    fn adds_missing_html_and_body() {
        for s in ["<title>T</title><p>x", "<html><head><title>T</title></head><body class=a><p>x", "<head><title>T</title><p>x"] {
            let d = parse(s);
            let body = d.find("body").unwrap();
            assert_eq!(d.nodes[d.find("p").unwrap()].parent, Some(body), "{s}");
            assert_eq!(d.nodes[body].parent, d.find("html"), "{s}");
            assert_eq!(d.text(d.find("title").unwrap()), "T");
        }
        assert_eq!(parse("<p>x<body class=a>").nodes.iter().filter(|n| matches!(&n.kind, Kind::Elem { tag, .. } if tag == "body")).count(), 1);
    }

    #[test]
    fn decodes_entities() {
        assert_eq!(decode("a &amp; b &#8364; &#x41; &nope; &"), "a & b € A &nope; &");
        assert_eq!(decode("&ééééééé;"), "&ééééééé;");
    }

    #[test]
    fn survives_broken_input() {
        for s in ["<", "</", "<a", "<a b", "<a b='", "<!--", "é<é", "<p é=é>é", "€", "<title>x", "</é>", "<a =>"] {
            parse(s);
        }
        parse(&"<div>".repeat(5000));
    }
}
