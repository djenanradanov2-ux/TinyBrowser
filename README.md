# TinyBrowser

A small web browser for Linux. It's started by Rust, and uses your system's Qt WebEngine, which
is based on Chromium. The app is about 300 KB because Qt WebEngine isn't included.

## Install

You need 64-bit Linux on an Intel or AMD processor, glibc 2.34 or newer, and Qt 6 WebEngine.
So far, it has only been tested with Qt 6.12 on CachyOS.

1. Download the `.tar.xz` file from this project's **Releases** page and extract it.
2. Open a terminal in the extracted folder and run this without `sudo`:

   ```sh
   sh install.sh
   ```

The installer checks that TinyBrowser works, and lists the packages you may need. To remove it, run
`sh install.sh --uninstall`. To use it without installing it, run `./tinybrowser`.

## Good to know

- Cookies, logins, history and cached files are cleared when you close it.
- Searches go to DuckDuckGo.
- There are no tabs, bookmarks or downloads. Links that open a new window replace the current
  page, so some login pop-ups don't work.
- Copy-protected video, such as Netflix, may not work.
- Install your system's updates, because they include Chromium security fixes.

Version 0.1.0 used its own engine. Its code is still available under the `v0.1.0` tag.

## Build it

You need Rust, a C++17 compiler, `pkg-config` and the Qt 6 WebEngine development files.

```sh
bash build.sh     # builds and checks ./tinybrowser
bash package.sh   # also makes the download in dist/
```

`package.sh` also needs `binutils`, `xz`, and Rust's `COPYRIGHT-library.html` file, which comes
with the official Rust downloads.

| File | What it does |
|---|---|
| `src/main.rs` | Starts the app |
| `src/qt.cpp` | Connects Rust to Qt, which only has a C++ interface |
| `src/browser.qml` | The window, controls and web page |

## Licence

TinyBrowser uses the [MIT licence](LICENSE). Releases also include the licence notices for
Rust's standard library. Qt WebEngine comes from your system and isn't included.

TinyBrowser was made with help from Claude.
