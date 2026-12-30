# Settings

Settings are decided with the switches in the top bar and with the `?…` part of the URL. **Settings stay in the URL** (nothing is remembered on the device). To open the screen again with the same settings, use that URL as it is.

## The top bar

On the left: the name and the view switch (in the table view, followed by the screen tabs). At the right end: Motion, Sound and, when signed in, the name menu (it opens to the groups, Licenses and Sign out), or the Licenses link when not signed in. When the screen could not reach the server, the reason (such as "Signed out") shows to the left of Motion.

| Switch | What it decides | At first |
|---|---|---|
| Table, Deck, Space | The view | Deck |
| Motion | Whether to show moving pictures (the auto-rotation of the space, the sweep line of the deck, flashes, pulses, transitions, the ripple on what you choose, the boot sequence) | On (off if the device asks for reduced motion) |
| Sound | Whether to also tell events with short sounds | Off |

### Motion

When it is off, the screen redraws only when something changes (it uses no battery or CPU otherwise). Colours and text stay the same, so you can read the same things without the moving pictures.

If the device's "reduce motion" setting (an accessibility setting of the OS) is on, motion starts off. You can still turn it on in the top bar.

### Sound

When it is on, the screen plays one short sound at each of these moments (all shorter than 0.5 s; nothing keeps sounding).

| When | Sound |
|---|---|
| You switch the view or the table screen | One short note |
| You choose a crawl or a page | One short, high note |
| A crawl you asked for starts | Two rising notes |
| A running crawl ends with no failed pages | Two rising notes |
| A running crawl fails, or ends leaving failed pages | Two falling notes |
| A request to start a crawl is refused | One low note |

Nothing sounds for crawls that had already ended when you opened the screen.

> Browsers block sound until you have pressed something on the page. Right after opening a URL with sound on, nothing plays until you press the screen once or hit a key.

## URL parameters

| Parameter | Values | What it decides |
|---|---|---|
| `view` | `table`, `deck`, `space` | The view |
| `motion` | `on`, `off` | Whether to show moving pictures. Without it, the device's preference decides |
| `sound` | `on`, `off` | Whether to play sounds. Without it, no sound |
| `boot` | `off` | Do not show the boot sequence (it matters only once, when the screen opens) |
| `sample` | A number (up to 5000) | The number of pages in the sample data (only without sign-in settings) |

Example: open the table with no moving pictures and no boot sequence.

```text
http://127.0.0.1:7090/crawls?view=table&motion=off&boot=off
```

## The boot sequence

When the screen opens, the brand (CAPTURE//DECK) and the names of the three views light up in turn, once (1.4 s). **A press or a key ends it at once.** It is not shown when motion is off or when the URL has `boot=off`.
