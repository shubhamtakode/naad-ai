# Naad brand assets

| File | Use |
|------|-----|
| `logo-mark.svg` | App icon, favicon, tray (square mark) |
| `logo.svg` | Horizontal lockup (mark + wordmark) |

Colors: background `#1a222c`, accent `#5ec4a8`, text `#e7ecf2`.

The GitHub Pages site copies `logo-mark.svg` to `website/assets/`. Regenerate `desktop/src-tauri/icons/icon.png` after mark changes:

```bash
rsvg-convert -w 256 -h 256 brand/logo-mark.svg -o desktop/src-tauri/icons/icon.png
```