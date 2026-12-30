# capture-deck

capture-deck is a screen you open locally while developing Web Capture. It runs on Rust and WebAssembly and draws on a single canvas with [egui](https://github.com/emilk/egui).

After signing in, it shows capture-ledger's crawls in three views.

| View | What you see |
|---|---|
| Table | The list of crawls and the details of one crawl. Archives, validation, search, schedules and other detailed screens all open in the table view |
| Deck | One watched crawl as depth rings, gauges and a feed of events. You can start a crawl from the command line |
| Space | The link structure of the watched crawl, placed in 3D, which you can rotate |

[Three views](views.md) describes how the views differ, and [Table screens](screens.md) lists the screens that open in the table view.

## Things to know

- **It runs on this machine only.** The server listens on 127.0.0.1 and cannot be opened from outside.
- **Without sign-in settings, it shows sample data.** It does not ask capture-ledger; it draws made-up crawls of example hosts (the screen says so). Every screenshot in this book shows this sample data.
- **Moving pictures and sound can be turned off.** The switches are in the top bar, and the choice stays in the URL ([Settings](settings.md)).
- Changes in each version are listed in the [CHANGELOG](https://github.com/uraitakahito/capture-deck/blob/main/CHANGELOG.md).

## Getting started

Start with [Run](run.md).
