//! Text (using the system's FreeType library) and simple software drawing.

use std::collections::HashMap;
use std::ffi::{c_int, c_long, c_void, CString};
use std::process::Command;
use std::rc::Rc;

// These match the start of FreeType's public structs. build.sh checks the offsets.
#[repr(C)]
struct Generic {
    data: *mut c_void,
    finalizer: *mut c_void,
}

#[repr(C)]
pub struct Face {
    longs: [c_long; 5],
    names: [*mut c_void; 2],
    num_sizes: c_int,
    sizes: *mut c_void,
    num_charmaps: c_int,
    charmaps: *mut c_void,
    generic: Generic,
    bbox: [c_long; 4],
    shorts: [i16; 8],
    pub glyph: *mut Slot,
}

#[repr(C)]
pub struct Slot {
    library: *mut c_void,
    face: *mut c_void,
    next: *mut c_void,
    glyph_index: u32,
    generic: Generic,
    metrics: [c_long; 8],
    linear: [c_long; 2],
    pub advance: [c_long; 2],
    format: u32,
    /// FT_Bitmap holds pointers, so C aligns it to 8 bytes.
    padding: u32,
    pub rows: u32,
    pub width: u32,
    pub pitch: c_int,
    pub buffer: *const u8,
    num_grays: u16,
    pub pixel_mode: u8,
    palette_mode: u8,
    palette: *mut c_void,
    pub left: c_int,
    pub top: c_int,
}

/// (name, offset) pairs that build.sh compares with the real FreeType headers.
pub fn offsets() -> [usize; 6] {
    use std::mem::offset_of;
    [
        offset_of!(Face, glyph),
        offset_of!(Slot, advance),
        offset_of!(Slot, rows),
        offset_of!(Slot, buffer),
        offset_of!(Slot, pixel_mode),
        offset_of!(Slot, left),
    ]
}

#[link(name = "freetype")]
extern "C" {
    fn FT_Init_FreeType(lib: *mut *mut c_void) -> c_int;
    fn FT_New_Face(lib: *mut c_void, path: *const i8, index: c_long, face: *mut *mut Face) -> c_int;
    fn FT_Set_Pixel_Sizes(face: *mut Face, w: u32, h: u32) -> c_int;
    fn FT_Get_Char_Index(face: *mut Face, code: std::ffi::c_ulong) -> u32;
    fn FT_Load_Glyph(face: *mut Face, glyph: u32, flags: i32) -> c_int;
}

const LOAD_RENDER: i32 = 1 << 2;
const TARGET_LIGHT: i32 = 1 << 16;
const PIXEL_MODE_GRAY: u8 = 2;

pub const REGULAR: usize = 0;
pub const BOLD: usize = 1;
pub const ITALIC: usize = 2;
pub const MONO: usize = 3;

pub struct Glyph {
    w: usize,
    h: usize,
    left: i32,
    top: i32,
    advance: f32,
    data: Vec<u8>,
}

pub struct Fonts {
    faces: Vec<*mut Face>,
    cache: HashMap<(usize, u16, char), Rc<Glyph>>,
}

impl Fonts {
    pub fn new() -> Result<Fonts, String> {
        let mut lib = std::ptr::null_mut();
        // SAFETY: FreeType fills in `lib`, which stays alive until the program exits.
        if unsafe { FT_Init_FreeType(&mut lib) } != 0 {
            return Err("FreeType could not start".into());
        }
        let mut faces = Vec::new();
        for pattern in ["sans-serif", "sans-serif:bold", "sans-serif:italic", "monospace"] {
            let out = Command::new("fc-match")
                .args(["-f", "%{file}", pattern])
                .output()
                .map_err(|e| format!("Could not run fc-match: {e}"))?;
            let path = CString::new(out.stdout).map_err(|_| "Bad font path")?;
            let mut face = std::ptr::null_mut();
            // SAFETY: `lib` is valid, and `path` is a C string that outlives the call.
            if unsafe { FT_New_Face(lib, path.as_ptr().cast(), 0, &mut face) } != 0 {
                return Err(format!("Could not open the {pattern} font"));
            }
            faces.push(face);
        }
        Ok(Fonts { faces, cache: HashMap::new() })
    }

    fn glyph(&mut self, face: usize, size: u16, c: char) -> Rc<Glyph> {
        if let Some(g) = self.cache.get(&(face, size, c)) {
            return g.clone();
        }
        if self.cache.len() > 8_000 {
            self.cache.clear();
        }
        let g = Rc::new(self.load(face, size, c));
        self.cache.insert((face, size, c), g.clone());
        g
    }

    fn load(&self, face: usize, size: u16, c: char) -> Glyph {
        let empty =
            Glyph { w: 0, h: 0, left: 0, top: 0, advance: size as f32 * 0.5, data: Vec::new() };
        // SAFETY: the faces are valid for the whole program. After a successful load, the
        // glyph slot and its bitmap stay valid until the next load on the same face, and
        // the bitmap is copied before that. Only positive-pitch gray bitmaps are read.
        unsafe {
            let mut f = self.faces[face];
            let mut index = FT_Get_Char_Index(f, c as u32 as _);
            if index == 0 {
                f = self.faces[REGULAR];
                index = FT_Get_Char_Index(f, c as u32 as _);
            }
            if FT_Set_Pixel_Sizes(f, 0, size.max(1) as u32) != 0
                || FT_Load_Glyph(f, index, LOAD_RENDER | TARGET_LIGHT) != 0
            {
                return empty;
            }
            let s = &*(*f).glyph;
            let advance = (s.advance[0] >> 6) as f32;
            let (w, h) = (s.width as usize, s.rows as usize);
            if s.buffer.is_null() || s.pixel_mode != PIXEL_MODE_GRAY || s.pitch < w as c_int {
                return Glyph { advance, ..empty };
            }
            let mut data = Vec::with_capacity(w * h);
            for y in 0..h {
                let row = s.buffer.add(y * s.pitch as usize);
                data.extend_from_slice(std::slice::from_raw_parts(row, w));
            }
            Glyph { w, h, left: s.left, top: s.top, advance, data }
        }
    }

    pub fn measure(&mut self, text: &str, face: usize, size: u16) -> f32 {
        text.chars().map(|c| self.glyph(face, size, c).advance).sum()
    }
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
    /// Left, top, right, bottom. Nothing is drawn outside this area.
    clip: [i32; 4],
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas {
        let (w, h) = (w.clamp(1, 16_384), h.clamp(1, 16_384));
        Canvas { w, h, px: vec![0; w as usize * h as usize], clip: [0, 0, w, h] }
    }

    pub fn clip(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        self.clip = [x0.max(0), y0.max(0), x1.min(self.w), y1.min(self.h)];
    }

    pub fn no_clip(&mut self) {
        self.clip = [0, 0, self.w, self.h];
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: u32) {
        let x0 = (x.round() as i32).max(self.clip[0]);
        let y0 = (y.round() as i32).max(self.clip[1]);
        let x1 = ((x + w).round() as i32).min(self.clip[2]);
        let y1 = ((y + h).round() as i32).min(self.clip[3]);
        if x0 >= x1 {
            return;
        }
        for row in y0..y1 {
            let start = row as usize * self.w as usize;
            self.px[start + x0 as usize..start + x1 as usize].fill(c);
        }
    }

    /// Draw text with its baseline at `y`.
    pub fn text(&mut self, fonts: &mut Fonts, t: &str, x: f32, y: f32, face: usize, size: u16, c: u32) {
        let (mut x, y) = (x.round(), y.round() as i32);
        for ch in t.chars() {
            if x as i32 >= self.clip[2] {
                break;
            }
            let g = fonts.glyph(face, size, ch);
            for gy in 0..g.h {
                let py = y.saturating_sub(g.top).saturating_add(gy as i32);
                if py < self.clip[1] || py >= self.clip[3] {
                    continue;
                }
                for gx in 0..g.w {
                    let px = (x as i32).saturating_add(g.left).saturating_add(gx as i32);
                    if px >= self.clip[0] && px < self.clip[2] {
                        let p = &mut self.px[py as usize * self.w as usize + px as usize];
                        *p = blend(*p, c, g.data[gy * g.w + gx] as u32);
                    }
                }
            }
            x += g.advance;
        }
    }
}

fn blend(back: u32, front: u32, a: u32) -> u32 {
    let mix = |shift: u32| {
        let (b, f) = (back >> shift & 255, front >> shift & 255);
        ((b * (255 - a) + f * a + 127) / 255) << shift
    };
    mix(16) | mix(8) | mix(0)
}
