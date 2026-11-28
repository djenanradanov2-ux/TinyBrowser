TinyBrowser 0.1.0 for Linux (x86_64)

A small web browser with its own engine, written in Rust.

INSTALL
  Open a terminal in this folder and run:
    sh install.sh
  Don't use sudo. TinyBrowser is installed only for you, in ~/.local.

USE WITHOUT INSTALLING
    ./tinybrowser

REMOVE
    sh install.sh --uninstall

NEEDS
  glibc 2.34 or newer (Ubuntu 22.04, Debian 12 and Fedora 35 or newer), SDL2, FreeType,
  libcurl, fontconfig and a font. The installer tells you if something is missing.

GOOD TO KNOW
  This is an early version. It has no JavaScript, images, forms, logins, tabs or downloads,
  and it doesn't update itself. Don't use it for passwords, banking or private accounts.
  Searches are sent to DuckDuckGo. It doesn't save cookies, or your history after you close it.

LICENCES
  TinyBrowser uses the MIT licence (see LICENSE). The notices for Rust's standard library,
  which is built into the app, are in RUST-LICENSES.html.
