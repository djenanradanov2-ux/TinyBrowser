//! Turns the page tree and its styles into a flat list of things to draw.

use crate::css::{Align, Display, Len, Sheet, Style};
use crate::gfx::{Fonts, BOLD, ITALIC, MONO, REGULAR};
use crate::html::{Dom, Id, Kind};
use std::collections::HashMap;
use std::rc::Rc;

type Href = Option<Rc<str>>;

pub enum Item {
    Rect { x: f32, y: f32, w: f32, h: f32, c: u32 },
    Text { x: f32, y: f32, w: f32, s: String, c: u32, face: usize, size: u16, underline: bool },
}

pub struct Link {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub href: Rc<str>,
}

#[derive(Default)]
pub struct Output {
    pub items: Vec<Item>,
    pub links: Vec<Link>,
    pub anchors: HashMap<String, f32>,
    pub height: f32,
    pub bg: Option<u32>,
}

#[derive(Clone)]
struct Word {
    text: String,
    w: f32,
    space: f32,
    can_break: bool,
    newline: bool,
    nowrap: bool,
    face: usize,
    size: u16,
    color: u32,
    underline: bool,
    line: f32,
    link: Href,
}

/// The area being filled, plus words waiting to be arranged into lines.
struct Flow {
    x: f32,
    y: f32,
    w: f32,
    align: Align,
    margin: f32,
    words: Vec<Word>,
    /// The width of the space before the next word, using the font it was written in.
    space: Option<f32>,
}

impl Flow {
    fn new(x: f32, y: f32, w: f32, align: Align) -> Flow {
        Flow { x, y, w, align, margin: 0.0, words: Vec::new(), space: None }
    }
}

struct Cell {
    id: Id,
    st: Style,
    span: usize,
}

struct Table {
    rows: Vec<(Style, Vec<Cell>)>,
    min: Vec<f32>,
    max: Vec<f32>,
    gap: f32,
}

struct Layout<'a> {
    dom: &'a Dom,
    sheet: &'a Sheet,
    fonts: &'a mut Fonts,
    out: Output,
    measuring: bool,
    /// The furthest right edge seen while measuring.
    extent: f32,
    /// Cell widths already measured. This keeps nested tables fast.
    memo: HashMap<(Id, bool), f32>,
}

pub fn layout(dom: &Dom, sheet: &Sheet, fonts: &mut Fonts, width: f32) -> Output {
    let mut l = Layout {
        dom,
        sheet,
        fonts,
        out: Output::default(),
        measuring: false,
        extent: 0.0,
        memo: HashMap::new(),
    };
    let mut flow = Flow::new(0.0, 0.0, width, Align::Left);
    l.walk(0, &Style::root(), &mut flow, &None);
    l.flush(&mut flow);
    l.out.height = flow.y + flow.margin;
    l.out
}

impl Layout<'_> {
    fn walk(&mut self, id: Id, st: &Style, flow: &mut Flow, link: &Href) {
        let dom = self.dom;
        let mut number: i32 = dom.attr(id, "start").and_then(|s| s.parse().ok()).unwrap_or(1);
        for &kid in &dom.nodes[id].kids {
            if let Kind::Text(t) = &dom.nodes[kid].kind {
                self.add_text(t, st, flow, link);
                continue;
            }
            let ks = self.sheet.compute(dom, kid, st);
            if ks.display == Display::None {
                continue;
            }
            let tag = dom.tag(kid);
            if matches!(tag, "html" | "body") {
                self.out.bg = self.out.bg.or(ks.bg);
            }
            let href = match dom.attr(kid, "href") {
                Some(h) if tag == "a" => Some(Rc::from(h)),
                _ => link.clone(),
            };
            if ks.display != Display::Inline {
                self.flush(flow);
            }
            if !self.measuring {
                let name = dom.attr(kid, "id").or(dom.attr(kid, "name").filter(|_| tag == "a"));
                if let Some(name) = name {
                    let y = flow.y + flow.margin;
                    self.out.anchors.entry(name.to_string()).or_insert(y);
                }
            }
            match tag {
                "br" => {
                    let mut w = self.word(String::new(), &ks, link);
                    w.newline = true;
                    flow.words.push(w);
                    flow.space = None;
                }
                "img" => {
                    if let Some(alt) = dom.attr(kid, "alt").filter(|a| !a.trim().is_empty()) {
                        self.add_text(&format!("[{}]", alt.trim()), &ks, flow, &href);
                    }
                }
                "input" => {
                    let kind = dom.attr(kid, "type").unwrap_or("text");
                    let label = dom.attr(kid, "value").or(dom.attr(kid, "placeholder"));
                    if !matches!(kind, "hidden" | "password") {
                        let label = format!("[{}]", label.unwrap_or("____"));
                        self.add_text(&label, &ks, flow, &href);
                    }
                }
                _ if ks.display == Display::Inline => self.walk(kid, &ks, flow, &href),
                _ => {
                    let marker = (ks.display == Display::ListItem && ks.bullets).then(|| {
                        if tag == "li" && dom.tag(id) == "ol" {
                            format!("{number}.")
                        } else {
                            "•".to_string()
                        }
                    });
                    number = number.saturating_add((tag == "li") as i32);
                    self.block(kid, &ks, flow, &href, marker);
                }
            }
        }
    }

    fn word(&mut self, text: String, st: &Style, link: &Href) -> Word {
        let face = match () {
            _ if st.mono => MONO,
            _ if st.bold => BOLD,
            _ if st.italic => ITALIC,
            _ => REGULAR,
        };
        let size = st.size.round().clamp(1.0, 200.0) as u16;
        Word {
            w: self.fonts.measure(&text, face, size),
            text,
            space: 0.0,
            can_break: false,
            newline: false,
            nowrap: st.nowrap,
            face,
            size,
            color: st.color,
            underline: st.underline,
            line: st.size * st.line_height,
            link: link.clone(),
        }
    }

    fn add_text(&mut self, text: &str, st: &Style, flow: &mut Flow, link: &Href) {
        if st.hidden {
            return;
        }
        if st.pre {
            // HTML ignores a line break straight after <pre>.
            let text = match flow.words.is_empty() {
                true => text.strip_prefix("\r\n").or(text.strip_prefix('\n')).unwrap_or(text),
                false => text,
            };
            for (i, line) in text.split('\n').enumerate() {
                if i > 0 {
                    let mut w = self.word(String::new(), st, link);
                    w.newline = true;
                    flow.words.push(w);
                }
                let line = line.trim_end_matches('\r').replace('\t', "    ");
                if !line.is_empty() {
                    let w = self.word(line, st, link);
                    flow.words.push(w);
                }
            }
            flow.space = None;
            return;
        }
        let blank = self.word(" ".into(), st, &None).w;
        let mut rest = text;
        while !rest.is_empty() {
            let end = rest.find(|c: char| c.is_ascii_whitespace()).unwrap_or(rest.len());
            if end > 0 {
                let mut w = self.word(rest[..end].to_string(), st, link);
                let space = flow.space.take();
                if let Some(s) = space.filter(|_| flow.words.last().is_some_and(|l| !l.newline)) {
                    w.space = s;
                    w.can_break = !st.nowrap;
                }
                flow.words.push(w);
            }
            if end < rest.len() {
                flow.space.get_or_insert(blank);
                rest = &rest[end + 1..];
            } else {
                rest = "";
            }
        }
    }

    /// Arrange the waiting words into lines.
    fn flush(&mut self, flow: &mut Flow) {
        flow.space = None;
        if flow.words.is_empty() {
            return;
        }
        flow.y += std::mem::take(&mut flow.margin);
        let mut words = Vec::new();
        for w in std::mem::take(&mut flow.words) {
            if !self.measuring && !w.nowrap && w.w > flow.w && flow.w > 40.0 {
                self.split_word(w, flow.w, &mut words);
            } else {
                words.push(w);
            }
        }

        let mut line: Vec<Word> = Vec::new();
        let mut used = 0.0;
        let mut words = words.into_iter().peekable();
        while let Some(first) = words.next() {
            if first.newline {
                if line.is_empty() {
                    flow.y += first.line;
                } else {
                    self.place(flow, &mut line, used);
                }
                used = 0.0;
                continue;
            }
            // Words with no gap between them, such as "<b>bold</b>.", stay together.
            let mut run = vec![first];
            while let Some(w) = words.next_if(|w| !w.newline && !w.can_break) {
                run.push(w);
            }
            let mut width: f32 = run.iter().map(|w| w.w + w.space).sum();
            if !line.is_empty() && run[0].can_break && used + width > flow.w + 0.5 {
                self.place(flow, &mut line, used);
                used = 0.0;
            }
            if line.is_empty() {
                width -= std::mem::take(&mut run[0].space);
            }
            used += width;
            line.append(&mut run);
        }
        if !line.is_empty() {
            self.place(flow, &mut line, used);
        }
    }

    /// Split a word that is wider than the whole line, such as a long URL.
    fn split_word(&mut self, word: Word, max: f32, out: &mut Vec<Word>) {
        let mut part = Word { text: String::new(), w: 0.0, ..word.clone() };
        for c in word.text.chars() {
            let w = self.fonts.measure(c.encode_utf8(&mut [0; 4]), word.face, word.size);
            if part.w + w > max && !part.text.is_empty() {
                let next =
                    Word { text: String::new(), w: 0.0, space: 0.0, can_break: true, ..word.clone() };
                out.push(std::mem::replace(&mut part, next));
            }
            part.text.push(c);
            part.w += w;
        }
        out.push(part);
    }

    fn place(&mut self, flow: &mut Flow, line: &mut Vec<Word>, used: f32) {
        let height = line.iter().map(|w| w.line).fold(0.0, f32::max);
        let size = line.iter().map(|w| w.size).max().unwrap_or(16) as f32;
        let baseline = flow.y + height / 2.0 + size * 0.36;
        let spare = (flow.w - used).max(0.0);
        let mut x = flow.x
            + match flow.align {
                _ if self.measuring => 0.0,
                Align::Left => 0.0,
                Align::Center => spare / 2.0,
                Align::Right => spare,
            };
        self.extent = self.extent.max(x + used);
        let mut previous: Option<Word> = None;
        for word in line.drain(..) {
            if self.measuring {
                continue;
            }
            let same = previous.as_ref().is_some_and(|p| {
                (p.face, p.size, p.color, p.underline, &p.link)
                    == (word.face, word.size, word.color, word.underline, &word.link)
            });
            let step = word.space + word.w;
            let mut joined = false;
            if same {
                // Join matching words so there are fewer items and underlines have no gaps.
                if let Some(Item::Text { s, w, .. }) = self.out.items.last_mut() {
                    if word.space > 0.0 {
                        s.push(' ');
                    }
                    s.push_str(&word.text);
                    *w += step;
                    joined = true;
                    if word.link.is_some() {
                        if let Some(l) = self.out.links.last_mut() {
                            l.w += step;
                        }
                    }
                }
            }
            if !joined {
                let left = x + word.space;
                self.out.items.push(Item::Text {
                    x: left,
                    y: baseline,
                    w: word.w,
                    s: word.text.clone(),
                    c: word.color,
                    face: word.face,
                    size: word.size,
                    underline: word.underline,
                });
                if let Some(href) = &word.link {
                    let href = href.clone();
                    self.out.links.push(Link { x: left, y: flow.y, w: word.w, h: height, href });
                }
            }
            x += step;
            previous = Some(word);
        }
        flow.y += height;
    }

    /// Reserve a background now so it is drawn behind the content. Its height is set later.
    fn background(&mut self, color: Option<u32>, x: f32, y: f32, w: f32) -> Option<usize> {
        let c = color.filter(|_| !self.measuring)?;
        self.out.items.push(Item::Rect { x, y, w, h: 0.0, c });
        Some(self.out.items.len() - 1)
    }

    fn set_height(&mut self, index: Option<usize>, height: f32) {
        if let Some(Item::Rect { h, .. }) = index.and_then(|i| self.out.items.get_mut(i)) {
            *h = height;
        }
    }

    fn block(&mut self, id: Id, st: &Style, flow: &mut Flow, link: &Href, marker: Option<String>) {
        // Percentages mean nothing while measuring, because the width isn't known yet.
        let base = if self.measuring { 0.0 } else { flow.w };
        let pad = st.padding.map(|p| p.px(base).unwrap_or(0.0).max(0.0));
        let [bt, br, bb, bl] = st.border;
        let sides = pad[1] + pad[3] + bl + br;
        let margin = st.margin.map(|m| m.px(base));
        let (ml, mr) = (margin[3].unwrap_or(0.0), margin[1].unwrap_or(0.0));
        let available = (flow.w - ml - mr).max(1.0);

        let table = (st.display == Display::Table).then(|| self.measure_table(id, st));
        let gaps = |t: &Table| t.gap * (t.min.len() + 1) as f32;
        let resolve = |l: Len| match l {
            Len::Pct(_) if self.measuring => None,
            Len::Pct(_) => l.px(flow.w),
            _ => l.px(0.0).map(|w| if st.border_box || table.is_some() { w } else { w + sides }),
        };
        let fixed = resolve(st.width);
        let mut w = fixed.unwrap_or_else(|| match &table {
            Some(t) => (t.max.iter().sum::<f32>() + gaps(t) + sides).min(available),
            None => available,
        });
        if let Some(max) = resolve(st.max_width) {
            w = w.min(max);
        }
        if let Some(t) = &table {
            w = w.max(t.min.iter().sum::<f32>() + gaps(t) + sides);
        } else if !self.measuring {
            // There is no sideways scrolling, so boxes must fit.
            w = w.min(available);
        }
        w = w.max(sides + 1.0);

        let spare = if self.measuring { 0.0 } else { (flow.w - w - ml - mr).max(0.0) };
        let x = flow.x
            + ml
            + match (margin[3], margin[1]) {
                (None, None) => spare / 2.0,
                (None, _) => spare,
                _ => 0.0,
            };
        flow.y += flow.margin.max(margin[0].unwrap_or(0.0));
        flow.margin = 0.0;
        let y = flow.y;
        if fixed.is_some() {
            self.extent = self.extent.max(x + w);
        }

        let bg = self.background(st.bg, x, y, w);
        let mut inner = Flow::new(x + bl + pad[3], y + bt + pad[0], w - sides, st.align);
        if let Some(text) = marker.filter(|_| !self.measuring && !st.hidden) {
            let m = self.word(text, st, &None);
            self.out.items.push(Item::Text {
                x: inner.x - m.w - 8.0,
                y: inner.y + m.line / 2.0 + m.size as f32 * 0.36,
                w: m.w,
                s: m.text,
                c: m.color,
                face: m.face,
                size: m.size,
                underline: false,
            });
        }
        match table {
            Some(t) => self.table(id, st, t, &mut inner, link),
            None => self.walk(id, st, &mut inner, link),
        }
        self.flush(&mut inner);
        let h = inner.y + inner.margin + pad[2] + bb - y;
        self.set_height(bg, h);
        if let Some(c) = st.border_color.or(Some(st.color)).filter(|_| !self.measuring) {
            let edges = [
                (x, y, w, bt),
                (x + w - br, y, br, h),
                (x, y + h - bb, w, bb),
                (x, y, bl, h),
            ];
            for (x, y, w, h) in edges {
                if w > 0.0 && h > 0.0 {
                    self.out.items.push(Item::Rect { x, y, w, h, c });
                }
            }
        }
        flow.y = y + h;
        flow.margin = margin[2].unwrap_or(0.0);
    }

    fn collect_rows(&self, id: Id, st: &Style, rows: &mut Vec<(Style, Vec<Cell>)>) {
        let dom = self.dom;
        for &kid in &dom.nodes[id].kids {
            let tag = dom.tag(kid);
            if !matches!(tag, "tr" | "tbody" | "thead" | "tfoot") {
                continue;
            }
            let ks = self.sheet.compute(dom, kid, st);
            if ks.display == Display::None {
                continue;
            }
            if tag != "tr" {
                self.collect_rows(kid, &ks, rows);
                continue;
            }
            let mut cells = Vec::new();
            for &c in &dom.nodes[kid].kids {
                if matches!(dom.tag(c), "td" | "th") {
                    let cs = self.sheet.compute(dom, c, &ks);
                    let span = dom.attr(c, "colspan").and_then(|s| s.trim().parse().ok());
                    if cs.display != Display::None {
                        let span = span.unwrap_or(1usize).clamp(1, 50);
                        cells.push(Cell { id: c, st: cs, span });
                    }
                }
            }
            rows.push((ks, cells));
        }
    }

    fn measure_table(&mut self, id: Id, st: &Style) -> Table {
        let mut rows = Vec::new();
        self.collect_rows(id, st, &mut rows);
        let count = |r: &(Style, Vec<Cell>)| r.1.iter().map(|c| c.span).sum::<usize>();
        let columns = rows.iter().map(count).max().unwrap_or(0).min(200);
        let gap = self.dom.attr(id, "cellspacing").and_then(|s| s.trim().parse::<f32>().ok());
        let gap = gap.filter(|g| (0.0..=50.0).contains(g)).unwrap_or(2.0);
        let mut min = vec![0.0f32; columns];
        let mut max = vec![0.0f32; columns];
        // Single-column cells set the widths first. Wider cells then add what's missing.
        for wide in [false, true] {
            for (_, cells) in &rows {
                let mut col = 0;
                for cell in cells {
                    let end = (col + cell.span).min(columns);
                    if col < end && (cell.span > 1) == wide {
                        let small = self.measure(cell, true);
                        let mut large = self.measure(cell, false).max(small);
                        if let Len::Px(w) = cell.st.width {
                            large = large.max(w);
                        }
                        let extra = gap * (end - col - 1) as f32;
                        for (list, need) in [(&mut min, small), (&mut max, large)] {
                            let have: f32 = list[col..end].iter().sum::<f32>() + extra;
                            list[end - 1] += (need - have).max(0.0);
                        }
                    }
                    col = end;
                }
            }
        }
        for (a, b) in min.iter().zip(&mut max) {
            *b = b.max(*a);
        }
        Table { rows, min, max, gap }
    }

    /// Find a cell's narrowest or widest useful width by doing a trial layout.
    fn measure(&mut self, cell: &Cell, narrow: bool) -> f32 {
        if let Some(&w) = self.memo.get(&(cell.id, narrow)) {
            return w;
        }
        let st = cell_style(cell);
        let was_measuring = std::mem::replace(&mut self.measuring, true);
        let old_extent = std::mem::replace(&mut self.extent, 0.0);
        let width = if narrow { 1.0 } else { 100_000.0 };
        let mut flow = Flow::new(0.0, 0.0, width, Align::Left);
        self.block(cell.id, &st, &mut flow, &None, None);
        let right = st.padding[1].px(0.0).unwrap_or(0.0) + st.border[1];
        let w = (self.extent + right).ceil().min(10_000.0);
        self.extent = old_extent;
        self.measuring = was_measuring;
        self.memo.insert((cell.id, narrow), w);
        w
    }

    fn table(&mut self, id: Id, st: &Style, t: Table, flow: &mut Flow, link: &Href) {
        let dom = self.dom;
        for &kid in &dom.nodes[id].kids {
            if dom.tag(kid) == "caption" {
                let ks = self.sheet.compute(dom, kid, st);
                if ks.display != Display::None {
                    self.block(kid, &ks, flow, link, None);
                }
            }
        }
        if t.min.is_empty() {
            return;
        }
        let target = flow.w - t.gap * (t.min.len() + 1) as f32;
        let min_sum: f32 = t.min.iter().sum();
        let max_sum: f32 = t.max.iter().sum();
        let widths: Vec<f32> = if target >= max_sum {
            // Share any extra space, giving wider columns more of it.
            let extra = target - max_sum;
            let n = t.max.len() as f32;
            let share = |m: f32| if max_sum > 0.0 { m / max_sum } else { 1.0 / n };
            t.max.iter().map(|&m| m + extra * share(m)).collect()
        } else {
            let k = ((target - min_sum) / (max_sum - min_sum).max(1.0)).clamp(0.0, 1.0);
            t.min.iter().zip(&t.max).map(|(a, b)| a + (b - a) * k).collect()
        };

        let mut y = flow.y + flow.margin + t.gap;
        for (row_style, cells) in &t.rows {
            let row_bg = self.background(row_style.bg, flow.x, y, flow.w);
            let mut x = flow.x + t.gap;
            let (mut height, mut col) = (0.0f32, 0);
            let mut backgrounds = Vec::new();
            for cell in cells {
                let end = (col + cell.span).min(widths.len());
                if col >= end {
                    break;
                }
                let w = widths[col..end].iter().sum::<f32>() + t.gap * (end - col - 1) as f32;
                backgrounds.push(self.background(cell.st.bg, x, y, w));
                let mut inner = Flow::new(x, y, w, cell.st.align);
                self.block(cell.id, &cell_style(cell), &mut inner, link, None);
                height = height.max(inner.y - y);
                x += w + t.gap;
                col = end;
            }
            self.set_height(row_bg, height);
            for bg in backgrounds {
                self.set_height(bg, height);
            }
            y += height + t.gap;
        }
        flow.y = y;
        flow.margin = 0.0;
    }
}

/// The table controls a cell's width, position and background.
fn cell_style(cell: &Cell) -> Style {
    Style {
        display: Display::Block,
        width: Len::Auto,
        max_width: Len::Auto,
        margin: [Len::Px(0.0); 4],
        bg: None,
        ..cell.st.clone()
    }
}
