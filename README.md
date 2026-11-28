# TinyBrowser

A small web browser for Linux with its own engine, written in Rust. It doesn't use Chromium,
Firefox or WebKit, or any extra Rust packages. The app is about 550 KB.

> **This is an early version. Don't use it for passwords, banking or private accounts.**

## Install

You need 64-bit Linux on an Intel or AMD processor, with glibc 2.34 or newer, such as
Ubuntu 22.04, Debian 12, Fedora 35 or newer, or an up-to-date Arch-based system.
So far, it has only been tested on CachyOS.

1. Download the `.tar.xz` file from this project's **Releases** page and extract it.
2. Open a terminal in the extracted folder and run this without `sudo`:

   ```sh
   sh install.sh
   ```

If something is missing, the installer lists the packages you need. To remove TinyBrowser, run
`sh install.sh --uninstall`. To use it without installing it, run `./tinybrowser`.

## What works

- Basic HTML and CSS, including colours, boxes, lists, links and tables
- An address bar, DuckDuckGo search, back, forward, reload and scrolling
- HTTPS with certificate checks, and a "Not secure" label on `http://` pages
- Websites can't use links or redirects to open files on your computer
- Cookies aren't saved, and history is cleared when you close the app

## What doesn't work yet

JavaScript, images, forms, logins, tabs, bookmarks and downloads. Most modern web apps won't
work. Emoji and some languages may show up as boxes. Very complex pages can freeze the window
for a while. TinyBrowser doesn't update itself.

## Build it

You need Rust 1.82 or newer, a C compiler, `pkg-config`, `fontconfig`, and the development files
for SDL2, FreeType and libcurl.

```sh
bash build.sh     # runs the tests and builds ./tinybrowser
bash package.sh   # also makes the download in dist/
```

Temporary files go in `/tmp`. `package.sh` also needs `binutils`, `xz`, and Rust's
`COPYRIGHT-library.html` file, which comes with the official Rust downloads.

| File | What it does |
|---|---|
| `src/html.rs` | Reads HTML and builds the page tree |
| `src/css.rs` | Reads CSS and works out each element's style |
| `src/layout.rs` | Arranges text, boxes and tables |
| `src/gfx.rs` | Draws text and shapes |
| `src/net.rs` | Handles URLs and loads pages |
| `src/sdl.rs` | Handles the window, keyboard, mouse and clipboard |
| `src/main.rs` | Runs the browser and its controls |

## Licence

TinyBrowser uses the [MIT licence](LICENSE). Releases also include the licence notices for
Rust's standard library. SDL2, FreeType and libcurl come from your system and aren't included.

TinyBrowser was made with help from Claude.
