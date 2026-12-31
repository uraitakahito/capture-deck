# Table screens

Detailed screens all open in the table view. Opening one of the URLs below while the deck or the space is shown switches to the table. The tabs in the top bar (Crawls, New crawl, Archives, Schedules, Changes, Capture scripts, Search, Exemptions) lead to the main ones; the others open from links in rows. When the window is too narrow for all the tabs, the last ones go into "More ▾" in the bar (it lights when it holds the current screen's tab, and reads "More ●" when it holds a tab with a count).

The URLs have the same shape as the same screens of capture-workbench, so the same thing opens at the same URL.

| Screen | URL | What you see |
|---|---|---|
| Crawls | `/crawls`, `/crawls/<crawl id>` | The list of crawls and the details of the chosen one (counts, the table of captured pages, the decisions from rules and robots.txt, the capture scripts that ran) |
| New crawl | `/start` | Decide the seed, depth, follow rules, User-Agent, the capture scripts to run and whether to record random values, and start a crawl. It can also become a schedule |
| Archives | `/archives`, `/archives/<archive id>` | The list of captured archives (with filters) and one archive |
| Check | `/check/<archive id>` | The validation report of a WACZ (the conclusion and the findings) |
| Inside a WACZ | `/archive/<archive id>` | The tree of files in a WACZ, their lines, and WARC records |
| Search | `/search` | Full-text search over captured text |
| Exemptions | `/exemptions` | The list of robots.txt exemptions, with registering and revoking |
| Schedules | `/schedules` | The list of schedules and their actions (run now, pause, resume, pin again, delete, close a run left running). A schedule is created from "Make it a schedule" on New crawl |
| Changes | `/changes`, `/changes/<crawl id>` | For each scheduled run, what changed since the previous run |
| URL history | `/history/<URL>` | The history of captures of one URL, and the diff between two of them |
| Link structure | `/links/<crawl id>` | The tree of links a crawl followed |
| Capture scripts | `/capture-scripts` | The list of registered capture scripts and their source |
| Trace | `/trace/<crawl id>/<page id>` | One capture laid out on a single timeline (steps, requests, logs, milestone screenshots) |

## What depends on your rights

What appears depends on the rights of the signed-in person.

- People who cannot start crawls cannot press the start button on New crawl (the screen says why), and cannot use the filters of the archive list.
- The Exemptions tab is hidden from people once it is known that there is no organisation they may see (until then, it is shown).

## Replay checks

When capture-ledger replays archives and compares them with the screenshots taken at capture time, the screens show the results. capture-ledger does the comparing; these screens only read the results.

| Mark | What it says |
|---|---|
| Replay: Same | The replayed picture matches the one taken at capture time |
| Replay: Differs | Something is different. Pages that look different on every visit get this mark even when the archive is fine |
| Replay: Undetermined | There is not enough to compare (no picture from capture time, for example) |
| Replay: Pending | Waiting for its check |
| Replay: Failed | The check was tried several times and could not finish |

- Marks appear on the rows of the archive list and of a crawl's page table. Pressing one opens that archive. Archives that are not checked have no mark.
- The number of pages per mark is shown above the page table. It counts the rows the screen has loaded, and says so (for example "(of the 100 rows loaded)") while there are more.
- The number of pending and failed checks is shown above the archive list (only for people who can start crawls).
- While a row is pending, the page table reloads every 30 seconds, even after the crawl has ended. If the number does not change 10 times in a row, reloading stops and a Reload button appears.

The screen for one archive shows the details.

- The result and its reason, the number and share of different pixels, the share that could be compared, failed requests, when the check ran, and the version of the check.
- The pictures that were compared: the one from capture time, the replayed one, and one that marks the differences. Press a picture to open it at full size in a new tab.
- When a newer version of the check is out, an older result says that a new check is pending.

![The screen for one archive: the result of its replay check and the three pictures that were compared (sample data)](images/replay.webp)

## How long the screen waits

The screen puts a limit on how long it waits for each request to the server. Past the limit it cuts the request.

| Request | Limit | What the screen says past the limit |
|---|---|---|
| Reads | 60 s | Cannot reach the server (or no answer came) |
| Reads of the schedule state (done in the background on every screen) | 15 s | no answer after 15 seconds |
| Reads inside a WACZ | 120 s | Cannot reach the server (or no answer came) |
| Writes (starting a crawl, schedules, exemptions, asking for a fix, and others) | 660 s | **"It may or may not have arrived"** (for starting a crawl: "Not sure it started"), with the reason |
| Validation | 1,260 s | Cannot reach the server (or no answer came) |

A read can simply be opened again. **When a write says it may or may not have arrived, do not send it again at once; check the reloaded list to see whether it was written, then send again** (only a request to start a crawl can be sent again from the same line without doubling).

Writes have a long limit so that the screen gives up only after the server's relay has. If the screen gave up first, the server could still complete the write after the screen says it is not sure the request arrived, and sending it again would double it. Normally the relay's refusal arrives first.
