# Web example

A page that shows a skin with the `walkit-web` package: one canvas per window, laid out apart as
on a desktop, a small player of its own, and the pointer passed to the engine. It follows the
[Web](https://mattijsf.github.io/walkit/web/) guide and is hosted live at
<https://mattijsf.github.io/walkit/demo/>.

```bash
tools/web-pack.sh examples/web/walkit-web   # from the repository root
python3 -m http.server -d examples 8000
# then open http://127.0.0.1:8000/web/
```

The page opens Winamp Modern, downloaded from the Winamp Skin Museum; "Winamp classic" downloads
Winamp's base skin (pass `?skin=classic`, `?skin=modern`, `?skin=walkit-classic`,
`?skin=walkit-modern`, or `?skin=<url>` to pick on load). When a download fails, the page shows
the original skin of the same kind in [`../skins`](../skins); "walkit classic" and "walkit modern"
open those directly. The page also hands the engine the stand-in fonts in `../skins/fonts`, which
is why the server serves `examples/` as a whole.

Winamp's base skin (or the original classic skin when the download fails) also lies under every
classic skin the page opens, as its [base skin](https://mattijsf.github.io/walkit/base-skin/):
a skin that draws only its main window shows Winamp's equalizer and playlist.

"Skin" opens a `.wsz` or `.wal` of your own, as does dropping one on the page. "Wasabi base"
takes a zip of Winamp's `wasabi` folder (or drop the `wasabi` folder / zip directly on the page,
or pass `?wasabi=<url>`), remembers it in IndexedDB, and reloads the current modern skin; the
guide's [wasabi base](https://mattijsf.github.io/walkit/wasabi-base/) page shows how to get it.

Any static server works; the page needs no build step.
