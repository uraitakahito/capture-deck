# Development

## Layout

| Place | Contents |
|---|---|
| `crates/server` | The server that serves the screen (`capture-deck-server`). It listens on 127.0.0.1 only and holds sign-in and the relay to capture-ledger |
| `crates/app` | The screen (egui). Built as WebAssembly and served by the server |
| `crates/core` | Types and calculations used by both the server and the screen (screen paths, views, the shape of answers) |
| `e2e/` | Tests that look at the screen in real browsers (Playwright) |
| `ci/` | Build and check scripts |
| `docs/` | This book |

## Checks

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
ci/check-hygiene.sh        # forbidden strings (home paths, mail addresses, keys) and a secret scan
```

The tests in `crates/app` (egui_kittest) look at what the screen draws by finding widgets by name. They need no browser.

### Tests against capture-workbench

capture-deck is a rebuild of the capture-workbench screens. Some tests compare the server's answers to the same requests, and the screen's decisions (number formats, ordering, URL shapes), with capture-workbench's code. They run only when you pass the location of a capture-workbench checkout (`node` is required).

```sh
DECK_COMPARE_WORKBENCH=../capture-workbench cargo test --locked -p capture-deck --test compare
```

### Browser tests

The tests in `e2e/` start the screen in Chromium, Firefox and WebKit and check what can differ between browsers: the screen starts, the three views draw, the table screens open, keys arrive, and the console has no errors. The server is started without sign-in settings, so capture-ledger is not needed.

```sh
ci/build-web.sh                          # build the screen as WebAssembly
cargo build --locked -p capture-deck     # the server with that screen embedded (e2e starts it)
cd e2e && pnpm install --frozen-lockfile && pnpm exec playwright install chromium firefox webkit
pnpm test                                # for one engine only: pnpm test --project firefox
```

The tests record the time one frame took (the screen writes it to `data-frame-ms` on `<body>`) and the drawing path (WebGPU or WebGL2).

> WebKit is the engine Safari uses, but it is not Safari itself. Where there is no GPU (a CI runner, for example) drawing falls back to a path that does not use one, so the measured times are not the speed of a real machine.

## Adding or updating dependencies

Rebuild the list of third-party licenses for the crates and fonts that go into the screen (`licenses/web.third-party.txt`). "Licenses" at the right end of the top bar (inside the name menu when signed in) opens this list.

```sh
ci/licenses.sh             # needs cargo-about; the CI job licenses watches for drift
```

## Editing this book

Chapters are written in Japanese under `docs/src/` and in English under `docs/en/`, with the same file names. Do not edit only one of them.

```sh
ci/docs-build.sh           # needs mdbook (the version is in the env of .github/workflows/docs.yml)
```

Before and after building, the script checks:

- that both books have the same chapter file names
- that relative links in chapters point to existing files in the same book
- that images in the book are not too heavy (150 KiB each, 1 MiB in total)
- that the SVG figures match their source files
- that mdbook prints no warnings or errors
- that no Japanese is left in the English book

The book is published to GitHub Pages when a version tag (`v*`) is pushed.

The Japanese CHANGELOG page takes in `CHANGELOG.md` from the root of the repository when the book is built, so write changes only there. Write links in it from `https://` so that they also open in the book. The English page only links to `CHANGELOG.md` on GitHub.

### Figures

Figures are SVGs drawn with [Archify](https://github.com/tt-a1i/archify), through the `roster figure` command of [roster](https://github.com/uraitakahito/roster). Each figure has three files in `docs/figures/`. English figures have `-en` at the end of the name.

| File | What it is |
|---|---|
| `<name>.draft` | The draft. This is the only one you write and edit |
| `<name>.json` | The input for Archify, made from the draft |
| `<name>.svg` | The drawn figure that goes into the book |

In a chapter, write `<figure data-archify="<name>"></figure>` on one line. `ci/docs-build.sh` puts the SVG there. For a sequence figure, it also trims the empty sides, widens the figure to the text column, and widens the section frames past the boxes (`ci/docs-figures.pl`). To change a figure, edit both the Japanese and the English draft, redraw each one, and commit all three files.

```sh
roster figure setup                                  # only the first time (downloads Archify)
roster figure draft docs/figures/sign-in-en.draft    # makes the .json
roster figure svg docs/figures/sign-in-en.draft --out docs/figures/sign-in-en.svg
```

Each SVG carries a hash of its source files, so `ci/docs-build.sh` fails if you forget to redraw. Building the book needs neither Archify nor roster.

### Screenshots

**Screenshots show the sample-data screen only.** A screen served by a server without sign-in settings does not ask capture-ledger and can show nothing but made-up crawls of example hosts. Never capture a signed-in screen (it shows real crawls, people's names and organisation names).

1. Start the server without the sign-in settings (`DECK_OIDC_*`, `DECK_SESSION_FILE`)
2. Check that the screen shows the sample-data note
3. Look at every captured image before adding it
4. Shrink it to WebP and put it in `docs/src/images/` and `docs/en/images/`

This repository is public. Do not add secrets, local paths, or screenshots of real data.
