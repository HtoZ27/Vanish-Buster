# The VanishBuster website

The static site in this directory is published with GitHub Pages at
<https://htoz27.github.io/Vanish-Buster/>.

## Preview

From this directory:

```sh
python3 -m http.server 8080
```

Then open <http://localhost:8080/>. The pages work from `file://` as well,
except the release list, which needs the GitHub API and therefore a server or
the published site.

## What is here

| Path | Purpose |
|---|---|
| `index.html` | English landing page. |
| `docs.html` | English documentation hub with a client-side filter. |
| `ar/index.html` | Arabic landing page, right to left. |
| `ar/docs.html` | Arabic documentation hub. |
| `es/`, `fr/`, `de/`, `ru/`, `zh-CN/` | Spanish, French, German, Russian and Simplified Chinese landing pages and documentation hubs. |
| `404.html` | The page GitHub Pages serves for a missing address. |
| `styles.css` | The shared stylesheet. |
| `rtl.css` | The right-to-left adjustments loaded by the Arabic pages. |
| `app.js` | Navigation, copy buttons, the release list, the docs filter and the lightbox. |
| `assets/shots/` | Theme-reference screenshots (0.5.0 build), as WebP. |
| `assets/og.png` | The 1200×630 social card. |
| `assets/brand-mark.webp` | The mark used in the header and the footer. |

## Rules

- **Self-contained.** No external font, script, stylesheet, analytics or
  image. The only network request is the GitHub API call for the release
  list; the CSP allows exactly that origin and nothing else.
- **The repository is the source of truth.** Documentation links point at the
  Markdown files on GitHub. Do not copy a page here that also lives in
  `docs/`.
- **Screenshots come from a release build.** Every image in `assets/shots/`
  is captured from a release binary and the caption names the version, date
  and theme. The images currently published are the 0.5.0 theme reference and
  say so; recapturing them from 1.0.1 is on the desktop checklist. A mockup is
  never labelled as a screenshot.
- **Every language moves together.** A change to `index.html` or `docs.html`
  is mirrored in every language folder. The `hreflang` links, the canonical
  URL and the language menu on all seven landing pages and documentation hubs
  stay in sync.
- **No inline styles or scripts.** The CSP is `style-src 'self'` and
  `script-src 'self'`; an inline attribute would be blocked.

## Deploy

The workflow in `.github/workflows/pages.yml` uploads this directory as the
Pages artifact on every push to `main` that touches `site/`. In the repository
settings, **Pages → Build and deployment → Source** must be set to
**GitHub Actions** once. The workflow then deploys the site without a build
step.

## Regenerating the social card

The card is built with Python/Pillow from the icon in `assets/icons/` and a
water texture supplied by the maintainer. The texture is cropped to its clean
lower-right water — caustics and light rays, without the objects in the
example — and the icon is cropped inside its square backdrop and masked to the
rounded tile, so no square frame appears. Keep the 1200×630 size: the Open
Graph and Twitter tags declare it. The source example images are kept outside
the repository; only the finished card is published.
