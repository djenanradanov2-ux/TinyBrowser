//! TinyBrowser: a small web browser with its own engine.

mod css;
mod gfx;
mod html;
mod layout;
mod net;
mod sdl;

use gfx::{Canvas, Fonts, BOLD, REGULAR};
use layout::{Item, Output};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Instant;

const BAR: i32 = 48;
const FIELD_X: i32 = 136;
const SCROLLBAR: i32 = 12;
const ACCENT: u32 = 0x6c8cff;

/// Where a finished page goes in the history.
#[derive(Clone, Copy)]
enum Nav {
    New,
    Go(usize),
}

struct Loading {
    rx: Receiver<net::Loaded>,
    nav: Nav,
    url: String,
    started: Instant,
}

struct Browser {
    fonts: Fonts,
    canvas: Canvas,
    page: Option<net::Loaded>,
    out: Output,
    scroll: f32,
    history: Vec<(String, f32)>,
    at: usize,
    loading: Option<Loading>,
    input: String,
    /// Byte position in `input`, always between characters.
    cursor: usize,
    focused: bool,
    selected: bool,
    mouse: (i32, i32),
    hover: Option<Rc<str>>,
    dragging: bool,
}

impl Browser {
    fn new(w: i32, h: i32) -> Result<Browser, String> {
        Ok(Browser {
            fonts: Fonts::new()?,
            canvas: Canvas::new(w, h),
            page: None,
            out: Output::default(),
            scroll: 0.0,
            history: Vec::new(),
            at: 0,
            loading: None,
            input: String::new(),
            cursor: 0,
            focused: false,
            selected: false,
            mouse: (0, 0),
            hover: None,
            dragging: false,
        })
    }

    fn view_height(&self) -> f32 {
        (self.canvas.h - BAR).max(1) as f32
    }

    fn scroll_to(&mut self, y: f32) {
        let max = (self.out.height - self.view_height()).max(0.0);
        self.scroll = y.clamp(0.0, max);
        self.update_hover();
    }

    fn relayout(&mut self) {
        if let Some(page) = &self.page {
            let width = (self.canvas.w - SCROLLBAR).max(50) as f32;
            let sheet = css::Sheet::new(&page.css, width, self.view_height());
            self.out = layout::layout(&page.dom, &sheet, &mut self.fonts, width);
        }
        self.scroll_to(self.scroll);
    }

    fn resize(&mut self, w: i32, h: i32) {
        if (w, h) != (self.canvas.w, self.canvas.h) {
            self.canvas = Canvas::new(w, h);
            self.relayout();
        }
    }

    fn set_input(&mut self, text: &str) {
        self.input = text.to_string();
        self.cursor = self.input.len();
        self.selected = false;
    }

    /// Show the current page's address again.
    fn reset_input(&mut self) {
        let url = self.page.as_ref().map_or("", |p| p.url.as_str());
        let text = if url == net::HOME { String::new() } else { url.to_string() };
        self.set_input(&text);
        self.focused = false;
    }

    fn open(&mut self, url: &str, nav: Nav) {
        if let Some(entry) = self.history.get_mut(self.at) {
            entry.1 = self.scroll;
        }
        self.focused = false;
        // A link to another part of this page doesn't need a reload.
        if let (Some(page), Nav::New, Some((start, name))) =
            (&mut self.page, nav, url.split_once('#'))
        {
            if page.url.split('#').next() == Some(start) {
                page.url = url.to_string();
                self.loading = None;
                self.record(url, nav);
                self.scroll = 0.0;
                self.jump(name.to_string());
                self.reset_input();
                return;
            }
        }
        let (tx, rx) = channel();
        let target = url.to_string();
        std::thread::spawn(move || {
            // Sending fails harmlessly if loading was cancelled.
            let _ = tx.send(net::load(&target));
        });
        self.set_input(if url == net::HOME { "" } else { url });
        self.loading = Some(Loading { rx, nav, url: url.to_string(), started: Instant::now() });
    }

    fn record(&mut self, url: &str, nav: Nav) {
        match nav {
            Nav::New => {
                self.history.truncate(self.at + 1);
                self.history.push((url.to_string(), 0.0));
                if self.history.len() > 200 {
                    self.history.remove(0);
                }
                self.at = self.history.len() - 1;
            }
            Nav::Go(i) if i < self.history.len() => {
                self.at = i;
                self.history[i].0 = url.to_string();
            }
            Nav::Go(_) => {}
        }
    }

    fn jump(&mut self, name: String) {
        if let Some(&y) = self.out.anchors.get(&name) {
            self.scroll_to(y);
        } else {
            self.scroll_to(self.scroll);
        }
    }

    fn show(&mut self, page: net::Loaded, nav: Nav) {
        let typing = self.focused.then(|| (self.input.clone(), self.cursor, self.selected));
        self.record(&page.url, nav);
        let fragment = page.url.split_once('#').map(|(_, f)| f.to_string());
        self.page = Some(page);
        self.scroll = 0.0;
        self.relayout();
        match (nav, fragment) {
            (Nav::Go(_), _) => self.scroll_to(self.history.get(self.at).map_or(0.0, |h| h.1)),
            (Nav::New, Some(f)) => self.jump(f),
            _ => {}
        }
        self.reset_input();
        // Don't wipe out what's being typed when a page finishes loading.
        if let Some((text, cursor, selected)) = typing {
            (self.input, self.cursor, self.selected) = (text, cursor, selected);
            self.focused = true;
        }
    }

    /// Check for a finished page. Returns true if one is now showing.
    fn poll(&mut self) -> bool {
        let Some(l) = &self.loading else { return false };
        match l.rx.try_recv() {
            Ok(page) => {
                let nav = l.nav;
                self.loading = None;
                self.show(page, nav);
                true
            }
            Err(TryRecvError::Disconnected) => {
                self.loading = None;
                true
            }
            Err(TryRecvError::Empty) => false,
        }
    }

    fn go(&mut self, step: isize) {
        if let Some(i) = self.at.checked_add_signed(step).filter(|&i| i < self.history.len()) {
            let url = self.history[i].0.clone();
            self.open(&url, Nav::Go(i));
        }
    }

    fn reload(&mut self) {
        self.go(0);
    }

    fn stop(&mut self) {
        self.loading = None;
        self.reset_input();
    }

    fn update_hover(&mut self) {
        let (x, y) = (self.mouse.0 as f32, (self.mouse.1 - BAR) as f32 + self.scroll);
        let hit = |l: &&layout::Link| x >= l.x && x < l.x + l.w && y >= l.y && y < l.y + l.h;
        self.hover = match self.mouse.1 >= BAR {
            true => self.out.links.iter().rev().find(hit).map(|l| l.href.clone()),
            false => None,
        };
    }

    fn drag_scrollbar(&mut self) {
        let part = (self.mouse.1 - BAR) as f32 / self.view_height();
        self.scroll_to(part * self.out.height - self.view_height() / 2.0);
    }

    fn click(&mut self) {
        let (x, y) = self.mouse;
        if y >= BAR {
            if self.focused {
                self.reset_input();
            }
            if x >= self.canvas.w - SCROLLBAR {
                self.dragging = true;
                self.drag_scrollbar();
            } else if let (Some(href), Some(page)) = (&self.hover, &self.page) {
                if let Some(url) = net::join(&page.base, href) {
                    self.open(&url, Nav::New);
                }
            }
        } else if x >= FIELD_X {
            self.selected = !self.focused;
            self.focused = true;
            self.cursor = self.input.len();
        } else if x < 48 {
            self.go(-1);
        } else if x < 88 {
            self.go(1);
        } else if self.loading.is_some() {
            self.stop();
        } else {
            self.reload();
        }
    }

    fn insert(&mut self, text: &str) {
        if self.selected {
            self.set_input("");
        }
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if self.input.len() + text.len() <= 8_000 {
            self.input.insert_str(self.cursor, &text);
            self.cursor += text.len();
        }
    }

    fn edit_key(&mut self, key: i32) {
        let before = self.input[..self.cursor].char_indices().last().map(|(i, _)| i);
        let after = self.input[self.cursor..].chars().next().map(|c| self.cursor + c.len_utf8());
        match key {
            sdl::RETURN | sdl::KP_ENTER => {
                let url = net::from_input(&self.input);
                self.open(&url, Nav::New);
            }
            sdl::BACKSPACE | sdl::DELETE if self.selected => self.set_input(""),
            sdl::BACKSPACE => {
                if let Some(i) = before {
                    self.input.remove(i);
                    self.cursor = i;
                }
            }
            sdl::DELETE => {
                if after.is_some() {
                    self.input.remove(self.cursor);
                }
            }
            sdl::LEFT => self.cursor = if self.selected { 0 } else { before.unwrap_or(0) },
            sdl::RIGHT => self.cursor = after.unwrap_or(self.input.len()),
            sdl::HOME => self.cursor = 0,
            sdl::END => self.cursor = self.input.len(),
            _ => return,
        }
        self.selected = false;
    }

    fn key(&mut self, key: i32, ctrl: bool, alt: bool) {
        let page = self.view_height() * 0.9;
        match key {
            sdl::ESCAPE => self.stop(),
            sdl::F5 => self.reload(),
            sdl::LEFT if alt => self.go(-1),
            sdl::RIGHT if alt => self.go(1),
            k if ctrl => match k as u8 as char {
                _ if !(0..128).contains(&k) => {}
                'l' => {
                    self.focused = true;
                    self.selected = true;
                    self.cursor = self.input.len();
                }
                'r' => self.reload(),
                'a' if self.focused => self.selected = true,
                'c' if self.focused && self.selected => sdl::copy(&self.input),
                'v' if self.focused => {
                    let text = sdl::paste();
                    self.insert(&text);
                }
                _ => {}
            },
            k if self.focused => self.edit_key(k),
            sdl::UP => self.scroll_to(self.scroll - 60.0),
            sdl::DOWN => self.scroll_to(self.scroll + 60.0),
            sdl::PAGE_UP => self.scroll_to(self.scroll - page),
            sdl::PAGE_DOWN | sdl::SPACE => self.scroll_to(self.scroll + page),
            sdl::HOME => self.scroll_to(0.0),
            sdl::END => self.scroll_to(f32::MAX),
            _ => {}
        }
    }

    fn draw(&mut self) {
        let (w, h) = (self.canvas.w, self.canvas.h);
        let view = self.view_height();
        let c = &mut self.canvas;
        let top = BAR as f32 - self.scroll;

        c.clip(0, BAR, w, h);
        c.rect(0.0, BAR as f32, w as f32, view, self.out.bg.unwrap_or(0xffffff));
        for item in &self.out.items {
            match item {
                Item::Rect { x, y, w, h, c: color } => c.rect(*x, y + top, *w, *h, *color),
                Item::Text { x, y, w, s, c: color, face, size, underline } => {
                    let y = y + top;
                    let reach = *size as f32 * 2.0;
                    if y + reach < BAR as f32 || y - reach > h as f32 {
                        continue;
                    }
                    c.text(&mut self.fonts, s, *x, y, *face, *size, *color);
                    if *underline {
                        c.rect(*x, y + 2.0, *w, 1.0, *color);
                    }
                }
            }
        }
        if self.out.height > view {
            let x = (w - SCROLLBAR) as f32;
            let thumb = (view * view / self.out.height).max(30.0);
            let y = self.scroll / (self.out.height - view) * (view - thumb);
            c.rect(x, BAR as f32, SCROLLBAR as f32, view, 0xe4e5ea);
            c.rect(x + 2.0, BAR as f32 + y, SCROLLBAR as f32 - 4.0, thumb, 0x9296a6);
        }

        // Show where a link really goes, or what's loading.
        let status = match (&self.hover, &self.page, &self.loading) {
            (Some(href), Some(p), _) => net::join(&p.base, href).unwrap_or("Link blocked".into()),
            (_, _, Some(l)) => format!("Loading {}", l.url),
            _ => String::new(),
        };
        if !status.is_empty() {
            let width = self.fonts.measure(&status, REGULAR, 13).min(w as f32 * 0.8) + 16.0;
            c.clip(0, h - 26, width as i32, h);
            c.rect(0.0, (h - 26) as f32, width, 26.0, 0x2b2d38);
            c.text(&mut self.fonts, &status, 8.0, (h - 8) as f32, REGULAR, 13, 0xe8e8f0);
        }

        c.no_clip();
        c.rect(0.0, 0.0, w as f32, BAR as f32, 0x1c1d24);
        let (on, off) = (0xe8e8f0, 0x555866);
        let back = if self.at > 0 { on } else { off };
        let forward = if self.at + 1 < self.history.len() { on } else { off };
        for d in -6i32..=6 {
            let (a, y) = (d.abs() as f32, (24 + d) as f32);
            c.rect(24.0 + a, y, 3.0, 1.0, back);
            c.rect(70.0 - a, y, 3.0, 1.0, forward);
            if self.loading.is_some() {
                c.rect((107 + d) as f32, y, 3.0, 1.0, on);
                c.rect((107 - d) as f32, y, 3.0, 1.0, on);
            }
        }
        if self.loading.is_none() {
            // A ring with a gap and an arrowhead.
            for y in -8i32..=8 {
                for x in -8i32..=8 {
                    let d = x * x + y * y;
                    if (36..=64).contains(&d) && !(x > 1 && y < 0) {
                        c.rect((108 + x) as f32, (24 + y) as f32, 1.0, 1.0, on);
                    }
                }
            }
            for i in 0..5 {
                c.rect(109.0 + i as f32, 13.0 + i as f32, 1.0, 9.0 - 2.0 * i as f32, on);
            }
        }

        let field = (w - FIELD_X - 12).max(10);
        if self.focused {
            c.rect((FIELD_X - 2) as f32, 6.0, (field + 4) as f32, 36.0, ACCENT);
        }
        c.rect(FIELD_X as f32, 8.0, field as f32, 32.0, 0x2b2d38);
        let mut text_x = (FIELD_X + 12) as f32;
        if !self.focused && self.input.to_ascii_lowercase().starts_with("http://") {
            c.text(&mut self.fonts, "Not secure", text_x, 29.0, BOLD, 14, 0xff8a7a);
            text_x += self.fonts.measure("Not secure", BOLD, 14) + 12.0;
        }
        c.clip(text_x as i32, 8, FIELD_X + field - 8, 40);
        if self.input.is_empty() && !self.focused {
            let hint = "Search or type an address";
            c.text(&mut self.fonts, hint, text_x, 29.0, REGULAR, 15, 0x8b8ea0);
        } else {
            let before = self.fonts.measure(&self.input[..self.cursor], REGULAR, 15);
            let room = ((FIELD_X + field - 12) as f32 - text_x).max(1.0);
            let shift = if self.focused { (before - room).max(0.0) } else { 0.0 };
            if self.focused && self.selected {
                let width = self.fonts.measure(&self.input, REGULAR, 15);
                c.rect(text_x - shift, 13.0, width, 22.0, 0x3d5bc4);
            }
            let x = text_x - shift;
            c.text(&mut self.fonts, &self.input, x, 29.0, REGULAR, 15, 0xf2f2f7);
            if self.focused && !self.selected {
                c.rect(x + before, 14.0, 1.0, 20.0, 0xffffff);
            }
        }
        c.no_clip();
        if let Some(l) = &self.loading {
            let t = l.started.elapsed().as_secs_f32() % 1.2 / 1.2;
            c.rect(w as f32 * (t * 1.3 - 0.3), (BAR - 3) as f32, w as f32 * 0.3, 3.0, ACCENT);
        }
    }
}

fn run(start: &str) -> Result<(), String> {
    let mut window = sdl::Window::new("TinyBrowser", 1100, 760)?;
    let (w, h) = window.size();
    let mut b = Browser::new(w, h)?;
    b.open(start, Nav::New);
    let mut title = String::new();
    let mut redraw = true;
    loop {
        // Wait without using the CPU unless a page is loading.
        let mut event = window.wait(if b.loading.is_some() { 30 } else { 1000 });
        // Handle everything that's waiting, then draw once. This keeps scrolling smooth.
        while let Some(e) = event {
            let mut changed = true;
            match e {
                sdl::Event::Quit => return Ok(()),
                sdl::Event::Window => {}
                sdl::Event::Key { key, ctrl, alt } => b.key(key, ctrl, alt),
                sdl::Event::Text(t) if b.focused => b.insert(&t),
                sdl::Event::Move(x, y) => {
                    let old = b.hover.take();
                    b.mouse = (x, y);
                    b.update_hover();
                    if b.dragging {
                        b.drag_scrollbar();
                    }
                    changed = b.dragging || old != b.hover;
                }
                sdl::Event::Down(1) => b.click(),
                sdl::Event::Down(4) => b.go(-1),
                sdl::Event::Down(5) => b.go(1),
                sdl::Event::Up => b.dragging = false,
                sdl::Event::Wheel(y) => b.scroll_to(b.scroll - y as f32 * 70.0),
                _ => changed = false,
            }
            redraw |= changed;
            event = window.wait(0);
        }
        let (w, h) = window.size();
        b.resize(w, h);
        redraw |= b.poll() || b.loading.is_some();

        let name = b.page.as_ref().map_or("", |p| p.title.as_str());
        let new_title = match name {
            "" | "TinyBrowser" => "TinyBrowser".to_string(),
            n => format!("{} - TinyBrowser", n.chars().take(100).collect::<String>()),
        };
        if title != new_title {
            window.set_title(&new_title);
            title = new_title;
        }
        window.set_hand(b.hover.is_some());
        if redraw {
            b.draw();
            window.show(&b.canvas);
            redraw = false;
        }
    }
}

/// Save a picture of a page without opening a window. Used for testing.
fn screenshot(path: &str, url: &str, w: i32, h: i32) -> Result<(), String> {
    let mut b = Browser::new(w, h)?;
    let start = Instant::now();
    let page = net::load(url);
    let loaded = start.elapsed();
    b.show(page, Nav::New);
    let laid_out = start.elapsed() - loaded;
    b.draw();
    let mut data = format!("P6\n{} {}\n255\n", b.canvas.w, b.canvas.h).into_bytes();
    for p in &b.canvas.px {
        data.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
    }
    let page = b.page.as_ref().unwrap();
    println!(
        "{} | {} | {} nodes, {} items, {} links, {}px tall | load {:?}, layout {:?}",
        page.url,
        page.title,
        page.dom.nodes.len(),
        b.out.items.len(),
        b.out.links.len(),
        b.out.height,
        loaded,
        laid_out
    );
    std::fs::write(path, data).map_err(|e| e.to_string())
}

fn main() {
    net::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(|s| s.as_str()) {
        Some("--offsets") => {
            println!("{:?}", gfx::offsets());
            Ok(())
        }
        Some("--shot") if args.len() >= 3 => {
            let size = |i: usize, default| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(default);
            screenshot(&args[1], &net::from_input(&args[2]), size(3, 1100), size(4, 760))
        }
        Some(url) => run(&net::from_input(url)),
        None => run(net::HOME),
    };
    if let Err(e) = result {
        eprintln!("TinyBrowser: {e}");
        std::process::exit(1);
    }
}
