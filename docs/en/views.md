# Three views

Switch views with "Table", "Deck" and "Space" in the top bar. Each view has its own colours. The chosen view stays in the URL as `?view=`, so you can hand the URL to someone or bookmark it as it is.

Every view has one **watched crawl**. Choosing a crawl changes the URL to `/crawls/<crawl id>`, and the same crawl stays watched when you switch views.

## Table

The list of crawls and the details of the chosen crawl, as text. This is where you read numbers, follow rows and move on to other screens.

- Top: the list of crawls (state, id, who started it, seed, page count, link count, WACZ count, time taken, start time)
- Bottom: the state of the chosen crawl and the table of captured pages. Links in the rows lead to that archive, its validation, its trace and the history of its URL

![Table: the list of crawls and the details of the chosen crawl (sample data)](images/table.webp)

The screens that open only in the table view are collected in [Table screens](screens.md).

## Deck

One watched crawl, laid out like an instrument panel. It is a view for keeping an eye on a running crawl.

| Where | What it shows |
|---|---|
| Left (QUEUE) | The column of crawls. Press one to watch it |
| Centre | Depth rings. Page dots sit on a ring for each depth, with the seed at the centre. Colours tell captured, failed and pending pages apart. Hovering over a dot shows the name of the page |
| Right (GAUGES) | The counts of captured, failed and pending pages and of links, and a feed of events (what changed between reads) |
| Bottom (`deck>`) | A command line |

![Deck: the column of crawls, the depth rings and the gauges (sample data)](images/deck.webp)

Typing a line like this starts a crawl (`help` shows the usage).

```text
crawl https://example.com/ --depth 2
```

## Space

The link structure of the watched crawl, placed in 3D. It is a view for seeing, as a shape, which page led to which.

| Action | What happens |
|---|---|
| Drag | Turns the camera |
| Wheel | Zooms in and out |
| Click a dot | Selects that page. The trail from the seed lights up and the page's details appear on the right |
| Arrow keys | Turn the camera |
| `+` `-` | Zoom in and out |
| `0` | Puts the camera back to its first direction |
| `N` `P` | Select the next or the previous page (no pointer needed) |
| `Esc` | Clears the selection |

![Space: the link structure in 3D with one page selected (sample data)](images/space.webp)

"Open in the link structure" takes the selected page to the [Link structure](screens.md) screen of the table view. While you are not touching it, the camera turns slowly (it does not when motion is off).

## Effects

The deck, the space and the list of the table also tell you about changes with moving pictures. All of them can be turned off with "Motion" in the top bar ([Settings](settings.md)).

| Effect | What it says |
|---|---|
| Flash | After a read, the dots of pages whose outcome was just decided, and crawls that moved (newly appeared, counts grew, ended), light up briefly and settle |
| Pulse | The state text of running crawls, and the glow of the seed in the space, slowly brighten and dim |
| Sweep line | A band of light turns over the rings of the deck (only while the crawl is running) |
