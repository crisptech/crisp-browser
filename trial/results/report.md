# Engine viability trial: results

Date: 2026-12-13. Machine: Windows 11 Pro, 16 logical CPUs, 31.8 GB RAM.
Engines: WebKit (Playwright's build of the WebKit Windows port, rev 2405), Servo 0.9.0
(released 2026-12-11), and Brave 158.1.100.62 as the control. Every number below comes from the
JSON files in this folder; nothing is estimated unless it says so.

## Verdict: no-go, as specified

Neither candidate meets the bar. Both pass the privacy test and fail on safety, video and speed;
WebKit also passes the RAM test, Servo does not.

| Criterion (pass mark) | WebKit | Servo | Brave (control) |
|---|---|---|---|
| Sites really work (all 4 categories) | 25/29, **fail** | 20/29, **fail** | 29/29 |
| YouTube plays | **fail** (no Media Source Extensions) | **fail** (no Media Source Extensions) | pass |
| Video and voice calls possible (WebRTC) | **fail** | **fail** | pass |
| Content process sandboxed (below Medium integrity) | **fail**: Medium | **fail**: Medium, sandbox "not supported on Windows" | pass: Untrusted |
| Zero self-initiated connections, 5 min idle | **pass**: 0 | **pass**: 0 | fail: 9 hosts, 40 requests |
| 20 tabs open, 3 live, under 1 GB | **pass**: 417 MB | **fail**: 1,496 MB | pass: 689 MB |
| Runs nice (Speedometer 3.1, higher is better) | 5.66, **37% of Brave** | 3.91, **26% of Brave** | 15.1 |

Two clear wins: both independent engines made zero connections in five minutes, and WebKit with
only 3 live tabs used 417 MB, 39% less than Brave. Everything else that makes a browser safe and
pleasant to use is missing or measurably worse.

## 1. Site compatibility

30 fixed sites in four categories, one tab at a time, each with an automated check, then every
screenshot reviewed by eye (`contact-<engine>.png`). Grades in `visual-grades.json`, scores in
`compat-graded.json`. PayPal is excluded because it blocked every automated browser, Brave included.

| Category | WebKit | Servo | Brave |
|---|---|---|---|
| Reading (news, docs, search, shopping, forum) | 10/11 | 8/11 | 11/11 |
| Sign-in pages (GitHub, Microsoft, Chase, ING, Reddit, Amazon) | 6/6 | 6/6 | 6/6 |
| Video | 2/5 | 3/5 | 5/5 |
| Web apps (Discord, Proton, Excalidraw, CodePen, OpenStreetMap, Figma, Notion) | 7/7 | 3/7 | 7/7 |
| **Total** | **25/29 (86%)** | **20/29 (69%)** | **29/29** |

The automated checks alone scored Servo 24; the screenshot review took 4 off, where the title
loaded but the page rendered blank or showed an error.

What failed:
- WebKit: both YouTube pages ("Your browser can't play this video"), the VP9 WebM file (never
  loads even though the engine claims it can play VP9), eBay (served an error page).
- Servo: NPR froze the entire browser (every tab, until restart), The Guardian timed out,
  both YouTube pages, eBay error page, Discord (blank), Proton ("Unsupported browser"),
  Figma ("temporary technical issue"), Notion ("an error occurred"). The speed test also saw
  BBC News freeze Servo.

Crisp itself, measured the same way on 2026-12-16 (`node run-compat.js crisp`, grades under
`crisp` in `visual-grades.json`): 26/29, one more than WebKit above (reading 10/11, sign-in 6/6,
video 3/5, web apps 7/7). It failed on the same four sites as WebKit until WebKit patch 0021 let
the page sandbox use the Store's VP9 decoder; the VP9 WebM file now plays. Still failing: both
YouTube pages and eBay's error page.

A pass means the page rendered and its main element appeared. It does not prove that signing in,
paying or posting works. Those need a human (checklist at the end).

## 2. Web platform features

Measured in each engine (`media-probe.txt`):

| Feature | WebKit | Servo | Brave | What breaks without it |
|---|---|---|---|---|
| Media Source Extensions | no | no | yes | YouTube, Twitch, most streaming |
| WebRTC | no | no | yes | video and voice calls (Discord voice, Meet, Zoom web) |
| IndexedDB | yes | no | yes | storage for many web apps |
| Service workers | yes | no | yes | offline mode, push notifications |
| WebAuthn | yes | no | yes | passkeys, security keys |
| WebGL2 | yes | no | yes | 3D, some maps and editors |

## 3. RAM (Task Manager's "Memory" figure: private working set)

Same 20 pages, opened one at a time, measured after a 20 s settle. The last row closes the 17
oldest tabs and keeps 3 live: that is the planned RAM-cap design, where a sleeping tab costs only
its title and URL.

| | WebKit | Servo | Brave |
|---|---|---|---|
| Blank tab | 40 MB (40 to 40) | 194 MB (193 to 195) | 87 MB (87 to 88) |
| 1 live tab | 141 MB (133 to 150) | 286 MB (269 to 303) | 166 MB (164 to 168) |
| 5 live tabs | 1,144 MB (1,072 to 1,217) | 1,711 MB (1,357 to 2,064) | 719 MB (708 to 730) |
| 10 live tabs | 1,995 MB (1,750 to 2,241) | 2,306 MB (1,942 to 2,670) | 1,289 MB (1,245 to 1,333) |
| 20 live tabs | 4,022 MB (3,882 to 4,161) | 3,486 MB (3,157 to 3,814) | 2,647 MB (2,415 to 2,880) |
| **20 open, 3 live (RAM-cap design)** | 417 MB (410 to 423) | 1,496 MB (1,424 to 1,567) | 689 MB (656 to 722) |

Mean of 2 runs, range in brackets. Pass mark: under 1,000 MB in the last row.

The finding that matters: **from 5 live tabs up, both candidate engines use more memory than
Brave** (WebKit 59% more at 5 tabs, 52% more at 20). The saving comes from putting tabs to sleep, not from the engine. Servo also keeps most
of its memory after tabs close (single process), so it misses the 1 GB mark even with 17 tabs
asleep.

## 4. Self-initiated network traffic (5 minutes idle on a blank page)

Logged through a recording proxy, plus a sampler of every TCP connection owned by the browser's
processes, so traffic that ignores the proxy is caught too (`traffic-<engine>.json`).

| | WebKit | Servo | Brave |
|---|---|---|---|
| Servers contacted through proxy | **0** | **0** | 9 (40 requests) |
| Direct connections | **0** | **0** | 1 (a device on the local network, port 8009, cast discovery) |
| UDP sockets | **0** | **0** | 1 (port 5353, mDNS) |

Brave's 9 hosts: variations, go-updater, componentupdater, brave-core-ext.s3, redirector,
usage-ping, star-randsrv.bsg, collector.bsg and safebrowsing, all on brave.com.

## 5. Sandbox

The token of every process in the browser's tree was read with a page loaded (`sandbox-<engine>.json`).
A sandboxed page process runs below Medium integrity, so a page that exploits an engine bug
cannot touch your files.

| | Page process integrity | Restricted token | Verdict |
|---|---|---|---|
| WebKit | Medium (WebKitWebProcess, also network and GPU) | no | not sandboxed |
| Servo, default | Medium, single process | no | not sandboxed |
| Servo, `-M` (multiprocess) | Medium, 4 processes | no | not sandboxed |
| Servo, `-M -S` (sandbox flag) | never starts a page process; Servo logs "Sandboxing is not supported on Windows" | n/a | not available |
| Brave | Untrusted (3 renderers), Low (1 utility) | yes | sandboxed |

Medium is the same level as you. In both candidates a malicious page that finds an engine bug
gets your full user rights.

## 6. Speed ("runs nice")

`speed-<engine>.json`. Startup includes the automation connection for every engine.

| | WebKit | Servo | Brave |
|---|---|---|---|
| Speedometer 3.1 (higher is better) | 5.66 ± 0.84 | 3.91 ± 0.43 | 15.1 ± 0.66 |
| Warm page load, median of 8 sites | 939 ms | 405 ms | 251 ms |
| Cold page load, median | 866 ms | 775 ms | 665 ms |
| CPU time for the page-load phase | 48.4 s | 24.9 s | 12.0 s |
| Page loads that timed out (of 24) | 4 | 1 (froze, restarted) | 0 |
| Startup, median of 3 | 288 ms | 552 ms | 355 ms |

WebKit starts fastest, but loads pages slower and uses 4 times Brave's CPU for the same pages,
which means more fan noise and battery drain on a laptop.

## What it would take to make each candidate pass

No measured estimate is possible here, so these are the known gaps, not a schedule.

- **WebKit on Windows:** write a Windows sandbox for its page process (none exists), add Media
  Source Extensions and WebRTC to the Windows port, and keep the port building and patched
  against upstream security fixes every week. Kagi, a funded company, stopped exactly this in
  October 2026.
- **Servo:** IndexedDB, service workers, WebAuthn, WebGL2, Media Source Extensions, WebRTC and a
  Windows sandbox (it says it has none), plus fixing the freezes seen on NPR and BBC News. Servo
  is improving every month, so this gap shrinks on its own.

## Options

1. **Pause the browser and re-test on a schedule (recommended).** This harness is reusable:
   download the next Servo release, rerun four commands, compare. Go when the pass marks are met.
   Add Ladybird when it ships for Windows (planned stable 2028).
2. **Build the privacy dashboard first, as a standalone app.** The "tells you how safe you really
   are" idea does not need our own engine. This harness already measures what a browser sends,
   whether its page processes are sandboxed and how much memory it uses. A Win95-style Crisp Tech
   app could run those checks against whatever browser someone uses today and grade it with real
   numbers. It ships now and becomes the dashboard of our own browser later.
3. **Build on WebKit anyway.** Possible today, but it would ship with no YouTube or streaming, no
   calls, no sandbox and about a third of Brave's speed. The dashboard would have to show its own
   sandbox in red, so it could not honestly be called safe. Not recommended for public release.

## Hand-test checklist (only you can do these)

For whichever engine is chosen, signed in with your own accounts:
- [ ] Sign in to your bank, then view a statement.
- [ ] Sign in to PayPal (blocked all automated browsers in this trial).
- [ ] Sign in to an account protected by a passkey or security key.
- [ ] Sign in to Discord and send a message.
- [ ] Play a YouTube video while signed in.

## Method notes and caveats

- WebKit here is Playwright's build of the WebKit Windows port, which stands in for the engine
  we would embed. It reports a Mac Safari user agent; a few sites may treat that differently.
- Brave was started through Playwright with its sandbox switched back on (Playwright turns it off
  by default) and with fresh throwaway profiles. Your own Brave profile was never opened.
- The idle-traffic run started Brave directly, without automation flags, so its background
  traffic is what a fresh install really does.
- Harness bugs found and fixed during the trial (each re-run afterwards): a WebDriver tab-switch
  bug, a dead WebM link, a 5-second clip shorter than the check, YouTube needing a real click,
  sites that block automated browsers, and screenshots taken before pages finished rendering.
- Runs per measurement: compatibility 1 final run per engine (plus earlier runs while fixing the
  harness); RAM 2 runs; speed 3 startups, 3 rounds of 8 page loads, 1 Speedometer run (which
  itself averages 10 iterations).

## Reproduce

```powershell
npm install
node run-compat.js webkit
node run-sandbox.js webkit
node run-traffic.js webkit --seconds 300
node run-ram.js webkit
node run-speed.js webkit
node merge-compat.js; node grade-compat.js
```
