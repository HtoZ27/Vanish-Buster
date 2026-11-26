# The VanishBuster website

The static site in this directory is published with GitHub Pages at
<https://htoz27.github.io/vanish-buster/>.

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
| `404.html` | The page GitHub Pages serves for a missing address. |
| `styles.css` | The shared stylesheet. |
| `rtl.css` | The right-to-left adjustments loaded by the Arabic pages. |
| `app.js` | Navigation, copy buttons, the release list, the docs filter and the lightbox. |
| `assets/shots/` | Screenshots of the current build, as WebP. |
| `assets/og.png` | The 1200×630 social card. |
| `assets/brand-mark.webp` | The mark used in the header and the footer. |

## Rules

- **Self-contained.** No external font, script, stylesheet, analytics or
  image. The only network request is the GitHub API call for the release
  list; the CSP allows exactly that origin and nothing else.
- **The repository is the source of truth.** Documentation links point at the
  Markdown files on GitHub. Do not copy a page here that also lives in
  `docs/`.
- **Screenshots must be current.** Every image in `assets/shots/` is captured
  from the release binary of the build that is being published. The date and
  the theme are written in the caption. A mockup is never labelled as a
  screenshot.
- **Both languages move together.** A change to `index.html` is mirrored in
  `ar/index.html`, and a change to `docs.html` in `ar/docs.html`.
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
