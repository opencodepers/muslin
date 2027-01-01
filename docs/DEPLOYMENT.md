# Deployment channels

Muslin has two separate browser channels: the stable GitHub Pages build and a
preview build for approved changes. They do not share a deployment.

## Stable channel (GitHub Pages)

- Workflow: `.github/workflows/pages.yml` (unchanged by the preview work).
- Trigger: push to `main` that touches `web/**`, `crates/muslin-web/**`,
  `crates/muslin-core/**`, `Cargo.toml`, `Cargo.lock` or `pages.yml`, or a
  manual `workflow_dispatch` on `main`.
- Build: `cargo build --release --locked -p muslin-web --target wasm32-unknown-unknown`,
  then `node web/scripts/build-web.mjs` into `web/dist`, uploaded as the Pages
  artifact and deployed to `https://opencodepers.github.io/muslin/`.
- Only `main` reaches this channel. No preview branch or pull request triggers
  it, and the preview workflow never calls `actions/deploy-pages`.

## Preview channel (separate workflow artifact, own folder and page)

GitHub Pages serves one deployment per repository. This repository's stable
channel owns that deployment, so a second independent Pages deployment
(`https://opencodepers.github.io/muslin-preview/`) is not possible on this
setup, and deploying a preview through the same Pages site would replace the
stable build. The preview channel is therefore a separate workflow artifact
that contains a `preview/` folder with its own small page and the built app:

```
preview/
  index.html        own small preview page: "PREVIEW BUILD" banner, source ref,
                    commit, trigger, build time, app version, file count/size,
                    links to ./app/index.html and the stable site, and why this
                    is a folder and not a second Pages site
  build-info.json   measured metadata and SHA-256 of the app wasm
  app/...           the browser app built from the approved ref
```

How it is made:

1. `.github/workflows/preview.yml` runs only for approved changes: a
   maintainer adds the `preview` label to a pull request, or starts the
   workflow by hand with `workflow_dispatch` and a `ref` input (branch, tag or
   commit).
2. It builds the WebAssembly core and `web/dist` with the same commands as the
   stable build.
3. `node web/scripts/build-preview.mjs` copies `web/dist` into
   `web/dist-preview/preview/app`, writes `preview/index.html` and
   `preview/build-info.json`, checks that `web/dist` has the same file hashes
   before and after, and fails if anything in the stable folder changed.
4. The workflow uploads the `preview/` folder as artifact
   `muslin-preview-<run id>` (kept 14 days) and writes the ref, commit, artifact
   name and stable URL to the run summary. It does not deploy to Pages.

How to open a preview:

- Download the `muslin-preview-<run id>` artifact from the workflow run.
- Unzip it and open `preview/index.html` in a browser. The page links to
  `preview/app/index.html`, which is the preview app. Serve the unzipped folder
  with any static file server if a browser blocks local file fetches for the
  wasm module.

Local check of the preview folder:

```
node web/scripts/build-web.mjs
PREVIEW_REF=local-test PREVIEW_SHA=$(git rev-parse --short HEAD) \
  node web/scripts/build-preview.mjs
```

This writes `web/dist-preview/preview/` and leaves `web/dist` untouched.

## What each channel is for

- Stable: the public app served at `https://opencodepers.github.io/muslin/`.
  It changes only from `main` through `pages.yml`.
- Preview: an approved change that is not on `main` yet, or a release
  candidate. Anyone can download the artifact and open the preview page; the
  page says "PREVIEW BUILD — this is not the stable Muslin Web release." at the
  top and links to the stable app.

A preview artifact is a static snapshot, not a long-lived URL. If a public
preview URL is needed later, host the unzipped `preview/` folder on a separate
static host or a separate repository; do not point the stable Pages site at it.

## v3.0.0 round (2027-01-01): hosted preview URL check

- Asked for: a hosted preview URL on GitHub Pages for the web build, not only a
  workflow artifact, with the "not stable" banner kept.
- Measured answer: Pages cannot host it for this repository. The Pages API
  returns one site (`https://opencodepers.github.io/muslin/`, `build_type:
  workflow`, source `main`); `https://opencodepers.github.io/muslin/preview/`
  returns HTTP 404; `https://opencodepers.github.io/muslin-preview/` returns
  HTTP 404; a second deployment on the same site would replace the stable
  build.
- What exists instead: `preview.yml` run
  <https://github.com/opencodepers/muslin/actions/runs/53166561004>
  (success, `main` `1910624`) and its artifact
  `muslin-preview-53166561004` (1,245,148 bytes zip, 20 app files, wasm
  2,959,727 bytes, SHA-256 `5f8e8b29...`), whose `preview/index.html` keeps the
  banner "PREVIEW BUILD — this is not the stable Muslin Web release." The
  artifact download needs a GitHub login (HTTP 401 without a token); the run
  page is public (HTTP 200). The stable site `build.json` stayed at `45d89f1`.
- Full numbers: `docs/measurements/v3.0.0-item5.md`. A public preview URL needs
  a separate static host or a separate repository.

## v2.9.0 round (2027-01-01)

- Stable site: <https://opencodepers.github.io/muslin/> is rebuilt and deployed
  by `.github/workflows/pages.yml` from `main` whenever `web/**`,
  `crates/muslin-web/**`, `crates/muslin-core/**`, `Cargo.toml`, `Cargo.lock`
  or the workflow change. After the v2.9.0 items merged into `main`, the Pages
  workflow runs on that push; the stable site is the only hosted URL for this
  round.
- Preview channel: unchanged. GitHub Pages allows one deployment per
  repository, so there is no second hosted preview URL. `preview.yml` uploads
  the `muslin-preview-<run id>` artifact whose `preview/index.html` carries the
  **PREVIEW BUILD** banner, names the source ref and says it is not the stable
  site and not deployment-ready. No preview branch or pull request deploys to
  Pages.
