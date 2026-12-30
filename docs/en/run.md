# Run

## What you need

- Rust (the repository's `rust-toolchain.toml` fixes the version and adds the `wasm32-unknown-unknown` target)
- `curl`, `tar` and `gzip` (the script that builds the screen uses them to fetch the `wasm-bindgen` CLI)

## Browsers

The screen draws on a single canvas with WebGPU or WebGL2. **In a browser that has neither, the screen does not start and says "Cannot start the screen" with the reason.**

| Browser | What the tests saw |
|---|---|
| Chrome (Chromium) | In the tests it starts and draws when launched with flags that make it draw WebGL2 without a GPU. Whether Chrome without those flags draws on a machine with no GPU has not been tested |
| Firefox | Starts and draws wherever WebGL2 works (on a machine with a GPU, and without one when WebGL is drawn in software). **Where Firefox has WebGL turned off (headless on a machine with no GPU, for example), it does not start** |
| Safari | The test build of the same engine (WebKit) starts and draws. Safari itself has not been tested |

Browsers block sound until you have pressed something on the page, so right after opening a URL with sound on ([Settings](settings.md)), nothing plays until you press the screen once or hit a key.

## Start

Run these at the root of the repository.

```sh
ci/build-web.sh                         # build the screen as WebAssembly
cargo run --release -p capture-deck     # listens on http://127.0.0.1:7090/
```

Open `http://127.0.0.1:7090/` in a browser. Without sign-in settings, the screen opens with sample data.

## Environment variables

| Name | What it decides | Default |
|---|---|---|
| `DECK_LISTEN` | Where to listen (`127.0.0.1:<port>`). The server does not start on any other address | `127.0.0.1:7090` |
| `DECK_OIDC_ISSUER` | The issuer URL of the IdP used for sign-in (http on this machine only) | none |
| `DECK_OIDC_CLIENT_ID` | The client ID registered with the IdP (there is no secret) | none |
| `DECK_SESSION_FILE` | A file (absolute path) that mirrors the sessions. With it, sign-in survives a restart of the server. **Set it together with the two sign-in settings above** (with a relative path, or without the sign-in settings, the server does not start) | none (memory only) |
| `DECK_LEDGER_URL` | Where capture-ledger is (an http origin on this machine only) | `http://127.0.0.1:7070` |
| `DECK_VALIDATOR_URL` | Where the daemon that validates WACZ files is (an http origin on this machine only) | `http://127.0.0.1:7180` |

## Sign-in

Setting both `DECK_OIDC_ISSUER` and `DECK_OIDC_CLIENT_ID` turns sign-in on, and the screen is served only to signed-in people. With only one of them the server does not start. With neither, it runs without sign-in (sample data).

Register these two redirect URLs with the IdP.

| Redirect after | URL |
|---|---|
| Sign-in | `http://127.0.0.1:<port>/callback` |
| Sign-out | `http://127.0.0.1:<port>/login` |

When sign-in is on, the server relays the screen's `/api/*` requests to capture-ledger with that person's token. **The token is never handed to the browser.**

### From sign-in to use

Authentication (who you are) and authorization (what you may do) are handled in different places.

- **Authentication**: the IdP checks who the person is. The capture-deck server keeps the tokens it receives from the IdP and gives the browser only a cookie with the session ID.
- **Authorization**: capture-ledger verifies the token and decides what the person may see and do. capture-deck makes no permission decisions.

<figure data-archify="sign-in-en"></figure>

Figure: signing in with the OpenID Connect authorization code flow (with PKCE), then using `/api/*`. Solid lines are requests, dashed lines are responses and redirects, and red is the 401 for an expired token.

When the access token has expired, the server uses the refresh token to get new tokens and sends the same request once more. If the IdP refuses, the server deletes the session and the screen starts again from sign-in.

## The session file

Sessions (the tokens of signed-in people) live in the server's memory. With `DECK_SESSION_FILE`, they are also mirrored to that file.

> **This file holds cookie values and tokens.** Its mode is 0600. Do not open it, copy it, or put it inside the repository.

## Looking at sample data

Started without sign-in settings, the three views and the table screens open even without capture-ledger. To see how drawing behaves with many pages, add `sample=<count>` to the URL, as in `/crawls?view=deck&sample=1500` (up to 5000).
