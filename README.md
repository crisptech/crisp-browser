# Crisp browser

A low-memory, zero-telemetry browser for Windows by Crisp Tech, with a built-in privacy
dashboard that shows how safe the browser really is, measured rather than claimed.

No Google, no Chromium and no Firefox code or services. Status: early development. The engine
trial (below) found no engine that meets every goal yet; the first build uses WebKit (with Cairo instead of Skia), and the
dashboard shows its gaps in red until they are fixed.

## Security status (read before use)

**Do not sign in to real accounts with this release.** Do not enter passwords, bank or card
details, or anything you would not want another program on your PC to read. Use it for
public pages and test accounts only. This is a developer preview, measured on 2026-12-13
(v0.1.0, WebKit commit 7340174b9):

| Check | Result | Brave, for comparison |
|---|---|---|
| Page processes sandboxed | **No.** 0 of 3 WebKit processes are below Medium integrity or in an AppContainer (crisp-guard). A page that exploits a WebKit bug runs with your full user rights: your files, other programs' data and this browser's cookies. | 4 of 6 (renderers at Untrusted integrity) |
| Exploit protections | 8 of 16: DEP and ASLR on; Control Flow Guard and Arbitrary Code Guard off in all 4 processes. | 22 of 28 |
| crisp-guard score | 50 of 100 (sandbox 0/30, protections 10/20, Google contact 15/15, memory 15/15) | 66 of 100 |
| Broken HTTPS refused | 9 of 9 refused (expired, wrong host, self-signed, untrusted root, TLS 1.0, RC4, DH-512 on badssl.com; `trial\tls-shell.ps1`). | Yes |
| Error shown when HTTPS is refused | **No.** The page stays blank and the status bar says "Done". | Warning page |
| Revoked certificates | **Not checked.** revoked.badssl.com loads. | Partly checked |
| HTTP vs HTTPS indicator | **None** beyond the address text. | Yes |
| Phishing and malware warnings | **None** (Safe Browsing is a Google service; no replacement yet). | Yes |
| Cookies on disk | **Unencrypted.** Login sessions are stored in plain SQLite (`Cookies.db` in the profile), readable by any program running as you. | Encrypted |
| Security updates | **None.** WebKit is built from a development snapshot and nothing updates it, or the bundled curl 8.23.0, LibreSSL, SQLite 3.53.4 and libxml2 2.15.4. Filter lists do not update either. | Automatic |
| Contact with Google | 0 connections (crisp-guard) | 0 in the same check |
| Connections when idle | 0 in 5 minutes (engine trial, our WebKit build) | 10 servers |

What would change this verdict: a sandbox for WebKit's page process, Control Flow Guard and
Arbitrary Code Guard on, encrypted cookies, visible certificate errors and an HTTPS indicator,
and a way to ship security updates. These are on the roadmap below (stages 3 and 5). Brave
cells without a number are its documented behaviour, not measured here.

## Layout

| Path | What it is |
|---|---|
| `crates/crisp-guard` | The privacy and safety monitor behind the dashboard. Built. |
| `crates/crisp-shell` | The browser window: classic Win32 toolbar, tabs, address bar and status bar around WebKit. v0 works; see below. |
| `crates/crisp-engine` | The single plug-in point for the page engine (planned). |
| `crates/crisp-dashboard` | The dashboard panel inside the browser (planned). |
| `crates/crisp-tabs` | The RAM cap that puts least-used tabs to sleep (planned). |
| `crates/crisp-block` | Ad and tracker blocking: network, cosmetic and scriptlet filtering from standard filter lists, measured against Brave. Network blocking works in crisp-shell; element hiding and scriptlets are not wired in yet. |
| `trial/` | The engine trial harness, rerun on every build as proof. |

## crisp-guard

Watches the browser from its own process, using Windows' own records, so a compromised page
engine cannot fake a good result. It sends no network traffic of its own (server names come
from the Windows DNS cache only) and never reads page content, history, cookies or passwords.
It has no third-party dependencies.

What it measures:

- **Sandbox:** integrity level, AppContainer and restricted token of every browser process.
- **Exploit protections:** DEP, ASLR, Control Flow Guard and Arbitrary Code Guard per process.
- **Memory:** private working set (Task Manager's figure) against your RAM cap.
- **Connections:** every server each process is connected to, flagging Google-owned ones.
- **Idle traffic:** every server the browser contacts by itself while sitting on a blank page.

Limit: browsers that resolve names themselves (DNS over HTTPS, as Brave and Chrome do) bypass
the Windows DNS cache, so their connections show an address but no server name.

Score (0 to 100): sandbox 30, exploit protections 20, idle traffic 20 (minus 5 per server),
Google contact 15, memory 15. Categories that were not measured are left out of the total.

```powershell
cargo build --release
target\release\crisp-guard.exe inspect --pid <PID> [--ram-cap-mb 1000] [--json report.json]
target\release\crisp-guard.exe idle --exe <browser.exe> --seconds 300 --json report.json -- <browser args>
target\release\crisp-guard.exe --help
```

### Requirements

- Windows, 64-bit. Tested on Windows 11 Pro (build 26200); older builds are not yet tested.
- Rust 1.85 or newer (2024 edition) to build.

## crisp-block

The ad and tracker filter engine, written from scratch with no dependencies (no Brave code).
It parses Adblock Plus and uBlock Origin syntax, decides whether a request is blocked, looks
up element hiding selectors and exports network rules as a WebKit content rule list, which
crisp-shell uses for network blocking (see crisp-shell below).

- Network rules: substrings, `|` and `||` anchors, `^`, `*`, exceptions (`@@`), and the options
  `$script`, `image`, `stylesheet`, `xmlhttprequest`, `subdocument`, `font`, `media`,
  `websocket`, `ping`, `other`, `document` (each with `~`), `third-party`/`first-party`,
  `domain=`, `match-case` and `important`. A rule with an unknown option is skipped and counted.
- Cosmetic rules (`##`, `#@#`) are stored and looked up per hostname. Scriptlets
  (`##+js(...)`) are parsed and stored but not run.
- Matching uses a token index, so a check only tests the few rules that share a token with
  the URL.

Run `cargo test -p crisp-block` (29 tests) and the benchmark with
`cargo test -p crisp-block --release bench -- --ignored --nocapture`. Measured on 50,000
synthetic rules and 100,000 synthetic requests: parse and index 20 ms, average check
0.56 microseconds, p99 1.10 microseconds. On the real EasyList plus EasyPrivacy (version
202612132033, 141,753 lines): 113,054 network rules parsed in 110 ms and 112,715 exported to
WebKit in 142 ms (13.3 MB of JSON, 0 skipped, under WebKit's 150,000-rule limit); 3,317 rules
use options crisp-block does not support yet.

Known limits: regex rules (`/.../` with metacharacters) are counted as unsupported; the
third-party test uses a simple last-two-labels domain heuristic with a short built-in list of
suffixes such as `co.uk` and `github.io`, not the full Public Suffix List; procedural cosmetic
filters (`:has-text`) are unsupported; the WebKit export cannot express rules that mix
included and excluded domains.

## crisp-shell

The browser window, `crisp.exe`. Written in Rust with no outside dependencies: classic Win32 controls
(no visual styles, so buttons and tabs draw in the Win95 style) around one WebKit page view
per tab. WebKit2.dll is loaded at run time, so the rest of the workspace builds and tests on
machines without a WebKit build.

```powershell
cargo build --release -p crisp-shell
target\release\crisp.exe en.wikipedia.org
```

Filter lists are not part of this repository. For ad and tracker blocking, put EasyList and
EasyPrivacy (GPLv3 or CC BY-SA 3.0, from easylist.to) in a `filters` folder next to `crisp.exe`:

```powershell
New-Item -ItemType Directory -Force target\release\filters
Invoke-WebRequest https://easylist.to/easylist/easylist.txt -OutFile target\release\filters\easylist.txt
Invoke-WebRequest https://easylist.to/easylist/easyprivacy.txt -OutFile target\release\filters\easyprivacy.txt
```

Without them the status bar says "Ad blocking off" and pages load unfiltered.

`crisp [URL] [--profile DIR] [--filters FILE]... [--no-block] [--compositing]`

- `URL`: a web address or search words, the same as the address bar.
- `--profile DIR`: where cookies, cache and site data are kept. Default
  `%LOCALAPPDATA%\Crisp\Profile`.
- `--filters FILE`: a filter list (Adblock Plus or uBlock Origin syntax) for ad and tracker
  blocking. Repeat it for more lists. Default: every `*.txt` file in the `filters\` folder next
  to `crisp.exe`.
- `--no-block`: turn ad and tracker blocking off.
- `--compositing`: turn GPU compositing on. It is off by default because it shows a black page
  in the current WebKit build.
- WebKit2.dll is found through the `CRISP_WEBKIT_BIN` folder, next to `crisp.exe`, or in this
  repo's `third_party\WebKit\WebKitBuild\Release\bin`.

What works: tabs (New Tab, Close Tab, click a tab, middle-click to close), links that open a
new tab, Back, Forward, Reload and Stop, the address bar (a web address gets `https://`; other
text searches DuckDuckGo), page alerts and confirm boxes, page titles in tabs and the window,
load progress in the status bar, and per-monitor DPI scaling. Network ad and tracker blocking:
crisp-block turns the filter lists into one WebKit content rule list, which WebKit compiles
once and keeps in the profile (`ContentRules`); later starts reuse it until a list changes.
Tabs wait for the rules before loading, so no page is fetched unfiltered, and the status bar
shows how many rules are active. Background tabs are taken out of
WebKit's "in window" state.

Keys: Ctrl+T new tab, Ctrl+W or Ctrl+F4 close tab, Ctrl+Tab and Ctrl+Shift+Tab switch tabs,
Ctrl+L, Alt+D or F6 address bar, Enter go, Esc undo typing, F5 or Ctrl+R reload,
Alt+Left and Alt+Right back and forward.

Not yet: page text prompts (answered as Cancel), downloads, file pickers, right-click menu,
find in page, zoom, element hiding and scriptlets (only network blocking is wired in), tab
sleeping and the dashboard.

Measured (one run each; `trial\smoke-shell.ps1`, `trial\tabs-shell.ps1`, `trial\ram-shell.ps1`):

- Window on screen 48 to 67 ms after launch (3 runs). Showing the window before starting
  WebKit took this from 585 ms.
- Scripted test: 6 of 6 checks pass (local page, alert box, link to a new tab, close tab, New
  Tab plus address bar, switching tabs).
- RAM on the trial's 20 pages, against the trial's WebKit and Brave:

| | Crisp shell | Trial WebKit | Brave |
|---|---|---|---|
| Blank | 38 MB | 40 MB | 87 MB |
| 1 tab | 133 MB | 141 MB | 166 MB |
| 5 tabs | 1,057 MB | 1,144 MB | 719 MB |
| 10 tabs | 1,496 MB | 1,995 MB | 1,289 MB |
| 20 tabs | 3,038 MB | 4,022 MB | 2,647 MB |
| 20 opened, 17 closed | 645 MB | 417 MB | 689 MB |

With every tab live, Brave still uses less memory from 5 tabs up. The under-1 GB goal depends
on tab sleeping (crisp-tabs), which is not built yet.

Ad and tracker blocking with EasyList plus EasyPrivacy (one run each, 20 seconds per page,
11 "reading" sites from `trial\sites.json`, `node trial\run-block.js <crisp|crisp-noblock|brave>`).
Counts are what reached the network through a logging proxy. Brave's own background traffic
(46 connections, 179 kB to `*.brave.com`) is left out of its page numbers; Crisp made none.

| 11 sites | Crisp, no blocking | Crisp | Brave (Shields default) |
|---|---|---|---|
| Connections | 742 | 60 | 104 |
| Distinct hosts | 455 | 49 | 56 |
| Known ad and tracker hosts | 327 | 2 | 5 |
| Data received | 19,441 kB | 8,556 kB | 10,657 kB |

"Known ad and tracker hosts" are hosts on the lists' plain `||host^` rules, which favours
Crisp because it blocks from the same lists; the other rows do not depend on any list. The
2 that Crisp let through (on bbc.com) are allowed on purpose by the lists' own exceptions.
Pages change between runs (Crisp without blocking measured 1,249 connections in an earlier
run), so treat these as one sample, not a final result. Not measured yet: visible ads and
YouTube ads.

- The first start compiles the rules in 3.7 seconds (2 runs: 3,745 and 3,791 ms) while tabs
  wait; later starts reuse them and are ready in 21 to 23 ms. The compiled list takes 40.1 MB
  in the profile.
- Memory on theguardian.com after 20 seconds: 285 MB with blocking against 517 and 586 MB
  without (2 runs each).
- `trial\block-shell.ps1` checks blocking on a local page: a script matched by the list is
  blocked, one that is not still loads, and both load with `--no-block`.

## Building WebKit

The browser engine is WebKit's Windows port, built from source with Cairo (an independent
graphics library) instead of Google's Skia. Our fixes to WebKit live in `patches/webkit/` and are
applied automatically. They also turn on WebKit's content rule lists (off by default on Windows),
which crisp-block uses for network blocking.

Requirements: Visual Studio 2026 with "Desktop development with C++" (includes vcpkg), LLVM
(clang-cl), CMake, Ninja, Strawberry Perl, Ruby, gperf (GnuWin32), Python 3.11, Git, and Windows
Developer Mode. About 20 GB of disk.

```powershell
git clone --depth 1 https://github.com/WebKit/WebKit.git third_party/WebKit
powershell -File scripts\build-webkit.ps1        # uses 12 threads at below-normal priority
powershell -File trial\smoke-minibrowser.ps1 -NoCompositing   # opens a page, screenshots it
```

The build script turns vcpkg's usage reporting off and keeps every download and cache inside
`third_party/`. Tested with WebKit commit 7340174b9 (2026-12-12): about 45 minutes of build time
on a 16-thread machine, 13 GB build folder, 3.1 GB library cache.

Known issues in the Cairo build: GPU compositing shows a black page, so run with it off
(`-NoCompositing`). Text, fonts, SVG, CSS and PNG, JPEG and WebP images all draw.

## Engine trial

Measures candidate engines against Brave as a control: site compatibility (graded by eye from
screenshots), RAM, idle network traffic, sandbox and speed. Results and verdict:
[trial/results/report.md](trial/results/report.md).

Requirements: Node.js 20 or newer, PowerShell 5.1. Engines are downloaded into
`trial/engines/` (not tracked): Playwright's WebKit build (`npm install` then
`npx playwright install webkit` with `PLAYWRIGHT_BROWSERS_PATH` set to `engines\pw`), the Servo
Windows release zip, and an installed Brave run only with throwaway profiles.

```powershell
cd trial
node run-compat.js <brave|webkit|servo>    # site compatibility and screenshots
node run-sandbox.js <engine>               # process integrity and tokens
node run-traffic.js <engine> --seconds 300 # idle network traffic
node run-ram.js <engine>                   # memory with 1 to 20 tabs
node run-speed.js <engine>                 # startup, page loads, Speedometer 3.1
node merge-compat.js; node grade-compat.js # merge reruns, apply visual grades
python contact-sheet.py <engine>           # screenshot contact sheet (needs Pillow)
node tools/media-probe.js brave webkit servo
powershell -File verify-guard.ps1          # cross-check crisp-guard against the PowerShell tools
```

## Roadmap

Each stage ends with measured pass marks, checked by crisp-guard and the trial harness.

1. **Foundation** (done): crisp-guard monitor (done), engine trial (done), WebKit built
   from source with Cairo instead of Google's Skia (done).
2. **First testable build** (in progress; the window with tabs and address bar works): a window with tabs and an address bar in the Win95-inspired look,
   the privacy dashboard panel, and a zip you can unpack and run. Pass marks: loads the trial
   site list at least as well as the trial's WebKit, 0 self-initiated connections, 0 Google
   contact.
3. **Daily use:** RAM cap with tab sleeping (under 1 GB with 20 tabs), ad blocking that beats
   Brave on measured counts, local-only bookmarks, history, downloads and settings,
   themes (the classic Win95-style look, a dark mode and others), and the basics for safe
   sign-in: a certificate error page, an HTTPS indicator, encrypted cookies, Control Flow
   Guard and Arbitrary Code Guard, and a way to ship security updates.
4. **Public alpha:** public repository, contribution guide, automated builds, and a Crisp Tech
   home page.
5. **Closing engine gaps:** a sandbox for page processes, YouTube playback (Media Source
   Extensions), video calls (WebRTC), speed.
6. **De-Google over time:** zero Google contact from day one. Google-written libraries still
   inside (ANGLE for GPU graphics; libwebp, brotli, woff2, highway and libjxl for image, font
   and compression formats) get replaced by Crisp Tech libraries one at a time, with the count
   shown on the dashboard.

## License

MIT, see [LICENSE](LICENSE). Copyright (c) 2026 Crisp Tech.

WebKit and the libraries it is built with keep their own licenses (mostly BSD and LGPL).
They are fetched separately into `third_party/` and are not part of this repository.
