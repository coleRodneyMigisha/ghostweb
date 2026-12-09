# ghostweb

A small window for local HTML files, in the same family as
[ghostmd](https://github.com/coleRodneyMigisha/ghostmd). It uses WebKit, so
JavaScript and modern layout work.

## Install

Needs a Rust toolchain and the GTK 4 and WebKitGTK headers.

```sh
sudo apt install libgtk-4-dev libwebkitgtk-6.0-dev
make install       # builds and installs under ~/.local
make set-default   # optional: open local HTML files with ghostweb
```

`make unset-default` restores the previous default. Web links keep opening in
your browser: only files are affected.

## Use

```sh
ghostweb page.html
ghostweb http://127.0.0.1:8000/    # a page served by this computer
```

| Key | Action |
|---|---|
| Ctrl+R, F5 | reload (a saved file also reloads by itself) |
| Ctrl+plus, Ctrl+minus, Ctrl+0 | zoom |
| Alt+Left, Alt+Right | back, forward |
| Ctrl+Shift+N | turn the network on or off for this window |
| Ctrl+W, Ctrl+Q | close the window |

## What a page may do

The network is off: a page loads only local files and cannot send anything out.
A window opened on an address on this computer may also reach that one port,
and no files.
A link you click to a web or mail address opens in your browser or mail program.
Camera, location and similar requests are refused, and nothing a page stores is
kept after the window closes. Turn the network on only for pages you trust.

## Licence

MIT. WebKitGTK is LGPL.
