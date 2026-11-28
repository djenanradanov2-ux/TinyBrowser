//! The window, keyboard, mouse and clipboard, using the system's SDL2 library.

use crate::gfx::Canvas;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr::{null, null_mut};

#[link(name = "SDL2")]
extern "C" {
    fn SDL_Init(flags: u32) -> c_int;
    fn SDL_Quit();
    fn SDL_GetError() -> *const c_char;
    fn SDL_CreateWindow(t: *const c_char, x: c_int, y: c_int, w: c_int, h: c_int, f: u32) -> *mut c_void;
    fn SDL_SetWindowMinimumSize(win: *mut c_void, w: c_int, h: c_int);
    fn SDL_SetWindowTitle(win: *mut c_void, title: *const c_char);
    fn SDL_GetWindowSize(win: *mut c_void, w: *mut c_int, h: *mut c_int);
    fn SDL_CreateRenderer(win: *mut c_void, index: c_int, flags: u32) -> *mut c_void;
    fn SDL_CreateTexture(r: *mut c_void, format: u32, access: c_int, w: c_int, h: c_int) -> *mut c_void;
    fn SDL_DestroyTexture(t: *mut c_void);
    fn SDL_UpdateTexture(t: *mut c_void, rect: *const c_void, px: *const c_void, pitch: c_int) -> c_int;
    fn SDL_RenderCopy(r: *mut c_void, t: *mut c_void, from: *const c_void, to: *const c_void) -> c_int;
    fn SDL_RenderPresent(r: *mut c_void);
    fn SDL_WaitEventTimeout(e: *mut RawEvent, ms: c_int) -> c_int;
    fn SDL_PollEvent(e: *mut RawEvent) -> c_int;
    fn SDL_StartTextInput();
    fn SDL_CreateSystemCursor(id: c_int) -> *mut c_void;
    fn SDL_SetCursor(c: *mut c_void);
    fn SDL_GetClipboardText() -> *mut c_char;
    fn SDL_SetClipboardText(t: *const c_char) -> c_int;
    fn SDL_free(p: *mut c_void);
}

const INIT_VIDEO: u32 = 0x20;
const CENTERED: c_int = 0x2FFF_0000;
const RESIZABLE: u32 = 0x20;
const RGB888: u32 = 0x1616_1804;
const STREAMING: c_int = 1;

pub const RETURN: i32 = 13;
pub const ESCAPE: i32 = 27;
pub const BACKSPACE: i32 = 8;
pub const SPACE: i32 = 32;
pub const DELETE: i32 = 127;
pub const F5: i32 = 0x4000_003E;
pub const HOME: i32 = 0x4000_004A;
pub const PAGE_UP: i32 = 0x4000_004B;
pub const END: i32 = 0x4000_004D;
pub const PAGE_DOWN: i32 = 0x4000_004E;
pub const RIGHT: i32 = 0x4000_004F;
pub const LEFT: i32 = 0x4000_0050;
pub const DOWN: i32 = 0x4000_0051;
pub const UP: i32 = 0x4000_0052;
pub const KP_ENTER: i32 = 0x4000_0058;

pub enum Event {
    Quit,
    Window,
    Key { key: i32, ctrl: bool, alt: bool },
    Text(String),
    Move(i32, i32),
    Down(u8),
    Up,
    Wheel(i32),
    Other,
}

/// SDL_Event is a 56-byte union. This is larger in case it grows.
#[repr(C, align(8))]
struct RawEvent([u8; 128]);

impl RawEvent {
    fn int(&self, at: usize) -> i32 {
        i32::from_ne_bytes([self.0[at], self.0[at + 1], self.0[at + 2], self.0[at + 3]])
    }

    /// Field positions come from SDL_events.h.
    fn read(&self) -> Event {
        match self.int(0) {
            0x100 => Event::Quit,
            0x200 => Event::Window,
            0x300 => {
                let mods = u16::from_ne_bytes([self.0[24], self.0[25]]);
                Event::Key { key: self.int(20), ctrl: mods & 0xC0 != 0, alt: mods & 0x100 != 0 }
            }
            0x303 => {
                let text = &self.0[12..44];
                let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
                Event::Text(String::from_utf8_lossy(&text[..end]).into_owned())
            }
            0x400 => Event::Move(self.int(20), self.int(24)),
            0x401 => Event::Down(self.0[16]),
            0x402 => Event::Up,
            0x403 => Event::Wheel(self.int(20)),
            _ => Event::Other,
        }
    }
}

pub struct Window {
    window: *mut c_void,
    renderer: *mut c_void,
    texture: *mut c_void,
    texture_size: (i32, i32),
    cursors: [*mut c_void; 2],
    hand: bool,
}

fn error() -> String {
    // SAFETY: SDL always returns a valid C string, which is copied straight away.
    unsafe { CStr::from_ptr(SDL_GetError()).to_string_lossy().into_owned() }
}

fn c_string(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

// SAFETY (whole file): SDL is only used from the main thread. Window pointers are checked
// when they're created and stay valid until Window is dropped. Text passed to SDL outlives
// each call, and SDL copies it.
impl Window {
    pub fn new(title: &str, w: i32, h: i32) -> Result<Window, String> {
        unsafe {
            if SDL_Init(INIT_VIDEO) != 0 {
                return Err(error());
            }
            let title = c_string(title);
            let window = SDL_CreateWindow(title.as_ptr(), CENTERED, CENTERED, w, h, RESIZABLE);
            if window.is_null() {
                return Err(error());
            }
            SDL_SetWindowMinimumSize(window, 400, 300);
            let renderer = SDL_CreateRenderer(window, -1, 0);
            if renderer.is_null() {
                return Err(error());
            }
            SDL_StartTextInput();
            let cursors = [SDL_CreateSystemCursor(0), SDL_CreateSystemCursor(11)];
            Ok(Window {
                window,
                renderer,
                texture: null_mut(),
                texture_size: (0, 0),
                cursors,
                hand: false,
            })
        }
    }

    pub fn size(&self) -> (i32, i32) {
        let (mut w, mut h) = (0, 0);
        unsafe { SDL_GetWindowSize(self.window, &mut w, &mut h) };
        (w.max(1), h.max(1))
    }

    pub fn set_title(&mut self, title: &str) {
        let title = c_string(title);
        unsafe { SDL_SetWindowTitle(self.window, title.as_ptr()) };
    }

    pub fn set_hand(&mut self, hand: bool) {
        let cursor = self.cursors[hand as usize];
        if hand != self.hand && !cursor.is_null() {
            unsafe { SDL_SetCursor(cursor) };
            self.hand = hand;
        }
    }

    /// Wait up to `ms` milliseconds for something to happen.
    pub fn wait(&mut self, ms: i32) -> Option<Event> {
        let mut e = RawEvent([0; 128]);
        let found = unsafe {
            if ms == 0 {
                SDL_PollEvent(&mut e)
            } else {
                SDL_WaitEventTimeout(&mut e, ms)
            }
        };
        (found != 0).then(|| e.read())
    }

    pub fn show(&mut self, canvas: &Canvas) {
        unsafe {
            if self.texture_size != (canvas.w, canvas.h) || self.texture.is_null() {
                if !self.texture.is_null() {
                    SDL_DestroyTexture(self.texture);
                }
                self.texture =
                    SDL_CreateTexture(self.renderer, RGB888, STREAMING, canvas.w, canvas.h);
                self.texture_size = (canvas.w, canvas.h);
            }
            if !self.texture.is_null() {
                SDL_UpdateTexture(self.texture, null(), canvas.px.as_ptr().cast(), canvas.w * 4);
                SDL_RenderCopy(self.renderer, self.texture, null(), null());
                SDL_RenderPresent(self.renderer);
            }
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe { SDL_Quit() };
    }
}

pub fn copy(text: &str) {
    let text = c_string(text);
    unsafe { SDL_SetClipboardText(text.as_ptr()) };
}

pub fn paste() -> String {
    unsafe {
        let p = SDL_GetClipboardText();
        if p.is_null() {
            return String::new();
        }
        let text = CStr::from_ptr(p).to_string_lossy().into_owned();
        SDL_free(p.cast());
        text
    }
}
