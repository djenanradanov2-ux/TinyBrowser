//! URLs and page loading. HTTPS uses the system's libcurl, which checks certificates.

use crate::html::{self, Dom, Kind};
use std::ffi::{c_char, c_int, c_long, c_void, CStr, CString};
use std::io::Read;

#[link(name = "curl")]
extern "C" {
    fn curl_global_init(flags: c_long) -> c_int;
    fn curl_easy_init() -> *mut c_void;
    fn curl_easy_setopt(h: *mut c_void, option: c_int, ...) -> c_int;
    fn curl_easy_perform(h: *mut c_void) -> c_int;
    fn curl_easy_getinfo(h: *mut c_void, info: c_int, ...) -> c_int;
    fn curl_easy_cleanup(h: *mut c_void);
    fn curl_easy_strerror(code: c_int) -> *const c_char;
}

const MAX_PAGE: usize = 8 << 20;
const MAX_CSS: usize = 1 << 20;
const MAX_SHEETS: usize = 8;
const SEARCH: &str = "https://lite.duckduckgo.com/lite/?q=";

pub const HOME: &str = "about:home";
const HOME_PAGE: &str = include_str!("home.html");

/// Must run once, before any threads start.
pub fn init() {
    // SAFETY: called once from main() before other threads exist. 3 = CURL_GLOBAL_ALL.
    unsafe { curl_global_init(3) };
}

struct Response {
    body: Vec<u8>,
    kind: String,
    url: String,
}

pub struct Loaded {
    pub url: String,
    pub base: String,
    pub title: String,
    pub dom: Dom,
    pub css: Vec<String>,
}

struct Sink {
    data: Vec<u8>,
    max: usize,
}

extern "C" fn receive(p: *const u8, size: usize, n: usize, user: *mut c_void) -> usize {
    let len = size.saturating_mul(n);
    // SAFETY: curl passes `len` readable bytes and the Sink pointer given to it in http(),
    // which outlives the transfer.
    unsafe {
        let sink = &mut *(user as *mut Sink);
        if sink.data.len().saturating_add(len) > sink.max {
            return 0; // tells curl to stop
        }
        if len > 0 {
            sink.data.extend_from_slice(std::slice::from_raw_parts(p, len));
        }
    }
    len
}

fn http(url: &str, max: usize, https_only: bool) -> Result<Response, String> {
    let c_url = CString::new(url).map_err(|_| "That address isn't valid.")?;
    let allowed = if https_only { c"https" } else { c"http,https" };
    let mut sink = Sink { data: Vec::new(), max };
    // SAFETY: every pointer passed to curl lives until curl_easy_cleanup, and each option
    // gets the type curl expects (a long, a pointer or a function). The strings returned
    // by getinfo are copied before cleanup.
    unsafe {
        let h = curl_easy_init();
        if h.is_null() {
            return Err("curl could not start.".into());
        }
        let write: extern "C" fn(*const u8, usize, usize, *mut c_void) -> usize = receive;
        let text = |option: c_int, s: &CStr| curl_easy_setopt(h, option, s.as_ptr());
        let number = |option: c_int, n: c_long| curl_easy_setopt(h, option, n);
        // Only web addresses are allowed, including after a redirect.
        // curl older than 7.85 only has the number versions (1 = HTTP, 2 = HTTPS).
        let bits = if https_only { 2 } else { 3 };
        let mut safe = text(10318, allowed) == 0 || number(181, bits) == 0; // PROTOCOLS
        safe &= text(10319, allowed) == 0 || number(182, bits) == 0; // REDIR_PROTOCOLS
        safe &= text(10002, &c_url) == 0; // URL
        safe &= curl_easy_setopt(h, 20011, write) == 0; // WRITEFUNCTION
        safe &= curl_easy_setopt(h, 10001, &mut sink as *mut Sink as *mut c_void) == 0; // WRITEDATA
        if !safe {
            curl_easy_cleanup(h);
            return Err("The connection could not be set up safely.".into());
        }
        number(52, 1); // FOLLOWLOCATION
        number(68, 10); // MAXREDIRS
        number(78, 10); // CONNECTTIMEOUT
        number(13, 30); // TIMEOUT
        number(99, 1); // NOSIGNAL, needed when using threads
        text(10018, c"TinyBrowser/0.1"); // USERAGENT
        text(10102, c""); // ACCEPT_ENCODING: everything curl supports

        let code = curl_easy_perform(h);
        let info = |id: c_int| {
            let mut p: *const c_char = std::ptr::null();
            if curl_easy_getinfo(h, id, &mut p as *mut *const c_char) != 0 || p.is_null() {
                return String::new();
            }
            CStr::from_ptr(p).to_string_lossy().into_owned()
        };
        let (final_url, kind) = (info(0x100001), info(0x100012)); // EFFECTIVE_URL, CONTENT_TYPE
        curl_easy_cleanup(h);
        match code {
            0 => Ok(Response { body: sink.data, kind: kind.to_ascii_lowercase(), url: final_url }),
            23 => Err("This page is too big for TinyBrowser.".into()),
            _ => Err(CStr::from_ptr(curl_easy_strerror(code)).to_string_lossy().into_owned()),
        }
    }
}

fn file(url: &str, max: usize) -> Result<Response, String> {
    let path = percent_decode(url.strip_prefix("file://").unwrap_or(url));
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("That isn't a normal file.".into());
    }
    let mut body = Vec::new();
    let f = std::fs::File::open(&path).map_err(|e| e.to_string())?;
    f.take(max as u64).read_to_end(&mut body).map_err(|e| e.to_string())?;
    let lower = path.to_ascii_lowercase();
    let is_html = lower.ends_with(".html") || lower.ends_with(".htm");
    let kind = if is_html { "text/html" } else { "text/plain" };
    Ok(Response { body, kind: kind.into(), url: url.into() })
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |i: usize| b.get(i).and_then(|&c| (c as char).to_digit(16));
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Escape characters that can't be in a URL, leaving existing escapes alone.
fn clean(url: &str) -> String {
    let mut out = String::new();
    for c in url.trim().chars().filter(|c| !c.is_control()) {
        if c.is_ascii() && !matches!(c, ' ' | '"' | '<' | '>') {
            out.push(c);
        } else {
            for b in c.encode_utf8(&mut [0; 4]).bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

/// Turn what was typed in the address bar into a URL or a search.
pub fn from_input(text: &str) -> String {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    if t.is_empty() {
        return HOME.into();
    }
    if ["http://", "https://", "file://", "about:"].iter().any(|p| lower.starts_with(p)) {
        return clean(t);
    }
    if t.starts_with('/') {
        return clean(&format!("file://{}", t.replace('%', "%25")));
    }
    if lower.starts_with("localhost") || lower.starts_with("127.0.0.1") {
        return clean(&format!("http://{t}"));
    }
    if t.contains('.') && !t.contains(char::is_whitespace) && !t.ends_with('.') {
        return clean(&format!("https://{t}"));
    }
    let mut query = String::new();
    for b in t.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => query.push(b as char),
            b' ' => query.push('+'),
            _ => query.push_str(&format!("%{b:02X}")),
        }
    }
    format!("{SEARCH}{query}")
}

fn scheme(url: &str) -> Option<&str> {
    let end = url.find(|c| matches!(c, ':' | '/' | '?' | '#'))?;
    let s = &url[..end];
    let valid = s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.'));
    (url.as_bytes()[end] == b':' && valid).then_some(s)
}

/// Work out where a link goes. Returns `None` if the link isn't allowed.
pub fn join(base: &str, link: &str) -> Option<String> {
    let link = clean(link);
    let base_scheme = scheme(base)?.to_ascii_lowercase();
    if let Some(s) = scheme(&link) {
        let s = s.to_ascii_lowercase();
        // Websites must not be able to open files on this computer.
        let allowed = match s.as_str() {
            "http" | "https" => link[s.len()..].starts_with("://"),
            "file" => base_scheme == "file" && link[s.len()..].starts_with("://"),
            _ => false,
        };
        return allowed.then(|| format!("{s}{}", &link[s.len()..]));
    }
    let no_fragment = base.split('#').next().unwrap_or(base);
    if link.is_empty() || link.starts_with('#') {
        return Some(format!("{no_fragment}{link}"));
    }
    if base_scheme == "about" {
        return None;
    }
    if link.starts_with("//") {
        return (base_scheme != "file").then(|| format!("{base_scheme}:{link}"));
    }
    let no_query = no_fragment.split('?').next().unwrap_or(no_fragment);
    if link.starts_with('?') {
        return Some(format!("{no_query}{link}"));
    }
    let host_start = no_query.find("://")? + 3;
    let path_start = no_query[host_start..].find('/').map_or(no_query.len(), |p| p + host_start);
    let (origin, base_path) = no_query.split_at(path_start);
    let split = link.find(|c| matches!(c, '?' | '#')).unwrap_or(link.len());
    let (link_path, tail) = link.split_at(split);
    let full = if link_path.starts_with('/') {
        link_path.to_string()
    } else {
        let folder = base_path.rfind('/').map_or("", |p| &base_path[..p]);
        format!("{folder}/{link_path}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in full.split('/').skip(1) {
        match part {
            "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    if matches!(full.rsplit('/').next(), Some("." | "..")) {
        parts.push("");
    }
    Some(format!("{origin}/{}{tail}", parts.join("/")))
}

fn to_text(body: &[u8], kind: &str) -> String {
    let start = String::from_utf8_lossy(&body[..body.len().min(1024)]).to_ascii_lowercase();
    let latin = |s: &str| s.contains("iso-8859-1") || s.contains("windows-1252");
    if latin(kind) || (!kind.contains("charset") && latin(&start)) {
        return body.iter().map(|&b| b as char).collect();
    }
    let text = String::from_utf8_lossy(body);
    text.strip_prefix('\u{feff}').unwrap_or(&text).to_string()
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn load_page(url: &str) -> Result<Loaded, String> {
    let page = match scheme(url).unwrap_or("").to_ascii_lowercase().as_str() {
        "about" => {
            Response { body: HOME_PAGE.into(), kind: "text/html".into(), url: HOME.into() }
        }
        "file" => file(url.split('#').next().unwrap_or(url), MAX_PAGE)?,
        "http" | "https" => http(url, MAX_PAGE, false)?,
        _ => return Err("TinyBrowser can't open this kind of address.".into()),
    };
    let text = to_text(&page.body, &page.kind);
    let is_html = page.kind.is_empty() || page.kind.contains("html");
    let dom = if is_html {
        html::parse(&text)
    } else if ["text/", "json", "xml", "javascript"].iter().any(|k| page.kind.contains(k)) {
        html::parse(&format!("<body><pre>{}</pre>", escape(&text)))
    } else {
        return Err(format!("TinyBrowser can't show this type of file ({}).", page.kind));
    };

    // Redirects drop the part after #, so put it back.
    let mut final_url = page.url;
    if let Some((_, fragment)) = url.split_once('#').filter(|_| !final_url.contains('#')) {
        final_url = format!("{final_url}#{fragment}");
    }
    let base_tag = dom.find("base").and_then(|b| dom.attr(b, "href"));
    let base = base_tag.and_then(|b| join(&final_url, b)).unwrap_or_else(|| final_url.clone());
    let css = load_css(&dom, &base, final_url.starts_with("https:"));
    let title = dom.find("title").map(|t| dom.text(t)).unwrap_or_default();
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok(Loaded { url: final_url, base, title, dom, css })
}

/// Collect the page's styles in order, downloading linked stylesheets.
fn load_css(dom: &Dom, base: &str, secure: bool) -> Vec<String> {
    let mut css = Vec::new();
    let mut downloads = 0;
    for id in 0..dom.nodes.len() {
        if !matches!(dom.nodes[id].kind, Kind::Elem { .. }) {
            continue;
        }
        if dom.attr(id, "media").is_some_and(|m| m.trim().eq_ignore_ascii_case("print")) {
            continue;
        }
        let rel = dom.attr(id, "rel").unwrap_or("").to_ascii_lowercase();
        if dom.tag(id) == "style" {
            css.push(dom.text(id));
        } else if dom.tag(id) == "link"
            && rel.split_whitespace().any(|r| r == "stylesheet")
            && !rel.contains("alternate")
            && downloads < MAX_SHEETS
        {
            let Some(url) = dom.attr(id, "href").and_then(|h| join(base, h)) else { continue };
            downloads += 1;
            let sheet = match url.starts_with("file:") {
                true => file(&url, MAX_CSS),
                // Secure pages may only use secure stylesheets.
                false => http(&url, MAX_CSS, secure),
            };
            if let Ok(r) = sheet.map(|r| to_text(&r.body, &r.kind)) {
                css.push(r);
            }
        }
    }
    css
}

/// Load a page, or an error page if something goes wrong.
pub fn load(url: &str) -> Loaded {
    load_page(url).unwrap_or_else(|error| {
        let page = format!(
            "<title>Can't open page</title><body style='max-width:600px;margin:60px auto'>\
             <h1>Can't open this page</h1><p>{}</p><p style='color:#666'>{}</p>",
            escape(&error),
            escape(url)
        );
        Loaded {
            url: url.into(),
            base: url.into(),
            title: "Can't open page".into(),
            dom: html::parse(&page),
            css: Vec::new(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_links() {
        let j = |l: &str| join("https://a.com/x/y?q=1#z", l).unwrap_or_default();
        assert_eq!(j("b"), "https://a.com/x/b");
        assert_eq!(j("../b/./c?d=/../e"), "https://a.com/b/c?d=/../e");
        assert_eq!(j("/b/"), "https://a.com/b/");
        assert_eq!(j("//b.com/c"), "https://b.com/c");
        assert_eq!(j("?p=2"), "https://a.com/x/y?p=2");
        assert_eq!(j("#top"), "https://a.com/x/y?q=1#top");
        assert_eq!(j("HTTP://b.com"), "http://b.com");
        assert_eq!(join("https://a.com", "b").unwrap(), "https://a.com/b");
    }

    #[test]
    fn websites_cannot_open_local_files_or_scripts() {
        for link in ["file:///etc/passwd", "FILE:///etc/passwd", " file:///x", "fi\nle:///x", "javascript:alert(1)", "data:text/html,x", "ftp://a.com"] {
            assert_eq!(join("https://a.com/", link), None, "{link}");
        }
        assert!(join("file:///home/a.html", "b.html").is_some());
    }

    #[test]
    fn address_bar() {
        assert_eq!(from_input("example.com"), "https://example.com");
        assert_eq!(from_input("localhost:80/a"), "http://localhost:80/a");
        assert_eq!(from_input("/tmp/a b.html"), "file:///tmp/a%20b.html");
        assert!(from_input("rust & c++").ends_with("?q=rust+%26+c%2B%2B"));
        assert_eq!(percent_decode("/a%20b%"), "/a b%");
    }
}
