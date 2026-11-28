TinyBrowser 0.2.0 for Linux (x86_64)

A small web browser that uses your system's Qt WebEngine, which is based on Chromium.

INSTALL
  Extract the download, open a terminal in this folder and run:
    sh install.sh
  Don't use sudo. TinyBrowser is installed only for you, in ~/.local.

USE WITHOUT INSTALLING
    ./tinybrowser

REMOVE
    sh install.sh --uninstall

NEEDS
  glibc 2.34 or newer and Qt 6 WebEngine. It has only been tested with Qt 6.12 on CachyOS.
  The installer checks that it works and lists the packages you may need.

GOOD TO KNOW
  Cookies, logins, history and cached files are cleared when you close the app. There are no
  tabs, bookmarks or downloads, and some login pop-ups don't work. Searches go to DuckDuckGo.
  Install your system's updates, because they include Chromium security fixes.

LICENCES
  TinyBrowser uses the MIT licence (see LICENSE). The notices for Rust's standard library,
  which is built into the app, are in RUST-LICENSES.html. Qt isn't included.
