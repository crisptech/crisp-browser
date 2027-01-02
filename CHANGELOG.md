# Changelog

## 0.31.0 - 2027-01-02

- PDF files open in the tab. Until now Crisp only downloaded them. The bar at the top has the page number, zoom, "Fit width", "Rotate" and
  "Download"; it is light or dark like the rest of Crisp. Ctrl+F searches all pages, text can be selected, links work, and a protected
  PDF asks for its password. PDFs inside a web page show there too.
- Ctrl+S and "Download" save the file exactly as it came. Ctrl+P prints the PDF's own pages. Sites that send a PDF as a download still get one.
- The first page is there 103 ms after you ask for it (Brave: 266 ms, same file on the same PC, middle of 8), the next one while scrolling after
  28 ms. All 200,000 words of a 500-page PDF are found.
- A PDF of 100 pages takes 111 MB more memory than an empty tab, and 176 to 183 MB after rushing through all its pages.
- No program inside a PDF ever runs, and a PDF contacts nobody by itself. 11 files made to do harm were all contained while the browser kept
  answering. The reader works inside the page's sandbox and is stopped when it takes too long.
- Not perfect yet: of 350 difficult test PDFs 349 open. Their pages look like those of Windows' own reader in 76.5% of the cases; most
  of the others show more than Windows does (colour gradients, pictures), a few show thinner text or miss a rare feature.
- Not there yet: filling in forms, signing, notes, and showing a PDF while it still loads.
- Fixed: fast scrolling through long pages kept the graphics memory of everything that had scrolled away. After 80 screens the drawing process
  had grown from 362 to 1,060 MB; now it ends at 364 MB.
- Speed is the same: Speedometer 3.1 gives 1.01 times the score of 0.30.0 (both versions at the same moment in 6 rounds, 0.98 to 1.04).
- For developers: `crates\crisp-pdf` (built on hayro by Laurenz Stampfl), `scripts\build-pdf.ps1`, patches 0064 and 0065, and `trial\pdf-shell.ps1`
  (54 checks; 0.30.0 shows no PDF). Building needs Rust's `wasm32-unknown-unknown` target.

## 0.30.0 - 2027-01-01

- Sound in games and web apps. Pages that make their own sound (Web Audio) were silent or stopped with an error: games, music makers,
  metronomes, sound effects. They work now. Of the 4,616 checks in the official Web Audio tests Crisp passes 95.8%;
  0.29.0 had no Web Audio at all. Most of the rest needs a microphone or the choice of a sound device, which Crisp does not have.
- No such sound before you click or type on the page. Videos behave as before.
- The sound leaves the page 30 ms before the sound card gets it, without a gap in 60 seconds while other programs kept the PC half busy. A
  playing tone uses about 1.7% of one processor core (middle of 7 runs, 1.0 to 4.7), a page that is silent 0.3%.
- Pages can read WAV, MP3, AAC, FLAC, Ogg and WebM sound files, without the silence that encoders add, so looped music has no gap. WebM is
  the exception: a little silence stays at its end.
- Nothing about your PC: every page sees the same sound card, whatever yours is, and a typical test that trackers use gives the same
  answer on two kinds of processor. A page cannot listen to a video from another site without that site's permission.
- Fixed: a page could read the picture of a video that was sent on to another site, without that site's permission.
- Not there yet: microphone, recording and video calls.
- Speed is the same: Speedometer 3.1 gives 1.01 times the score of 0.29.0 (both versions at the same moment in 6 rounds, 0.97 to 1.06), and
  a local test page builds in 89 ms (0.29.0: 91 and 92).
- For developers: patch 0063, `trial\webaudio-shell.ps1` (31 checks, 0.29.0 passes 2), `trial\run-webaudio-tests.js`, and
  `-DENABLE_WEB_AUDIO=ON` in `scripts\build-webkit.ps1`.

## 0.29.0 - 2027-01-01

- No more ads inside YouTube's videos. Crisp renames the fields that list a video's ads before the page sees them. In 32 videos, signed out,
  0.28.0 played an ad in 4, each still running after 18 seconds; 0.29.0 played none.
- The price: most YouTube videos start about 4 seconds later (typically 5.8 seconds, before 1.6; the longest wait was 17.8). YouTube's server
  holds a video back when the ad that came with it is not watched. To have the old behaviour, take the tick off "Block ads on this site" in
  the Menu on YouTube.
- Not covered: ads sewn into the video itself (none seen), ads between Shorts, and signed-in accounts, which were not tested.
- "Check for updates" also fetches new names for these fields, from a small signed file (78 bytes), so a change at YouTube does not need a
  new version of Crisp.
- Fixed: after pressing "Save" in the password bar, what you typed went nowhere until you clicked the page.
- Speed is the same: Speedometer 3.1 gives 0.99 times the score of 0.28.0 (both versions at the same moment in 6 rounds, 0.95 to 1.04), and
  loading a large local page takes as much work as before (1.00 times).
- For developers: patch 0062, `--youtube-fields FILE`, `scripts\youtube-fields.py`, `trial\youtube-shell.ps1` (26 checks, 0.28.0 passes 8 of the
  first 24) and `trial\run-youtube.ps1`.

## 0.28.0 - 2026-12-31

- Ads that a page builds itself are hidden now: ad boxes, sponsored blocks and the empty space around them. Until now Crisp only stopped
  requests to ad servers. On 11 news and reading sites 0.27.0 left 26 ad boxes visible, 0.28.0 leaves none, and Brave leaves none either
  (counted with EasyList, the list Crisp uses). Nothing else disappeared from these pages; every one was also looked at.
- New in the Menu: "Block ads on this site". Take the tick off if a page looks broken: it loads again without any blocking, and Crisp
  remembers the site until you set the tick again. The status bar shows what is active, for example "Blocking 116,936 rules, hiding 24,524".
- The ad lists are from 2026-12-31, before from 2026-12-13.
- What it costs: Speedometer 3.1 gives the same score (1.00 times, both versions at the same moment in 6 rounds), a saved Wikipedia article
  loads as fast as before, and memory is the same. A page made to be the worst case, with 9,000 parts that all have a name or a link, loads
  10% slower (about 4 ms).
- Not yet: the ads inside YouTube's videos.
- For developers: patch 0060 shares the hiding rules between pages, patch 0061 makes rules such as `a[href^="..."]` cheaper. New tests:
  `trial\hide-shell.ps1` (18 checks, 0.27.0 passes 3) and `trial\run-ads.ps1`. Details: `docs/perf/0.28.0-hiding.md`.

## 0.27.0 - 2026-12-31

- Text shows sooner. The first text in a font takes 1 to 2 ms instead of 3 to 10, and the first special sign on a page, such as an arrow
  or a check mark, 2 ms instead of 85. That is about as fast as Brave, or faster.
- Text looks better. Letter pairs such as AV move together in Tahoma too, and pages can now turn letter pairs and ligatures off and
  ask for features of a font, such as small capitals or old-style numbers (`trial\text-shell.ps1`: 13 of 13 checks, 0.26.0 passes 8).
  Signs that a page's font lacks can come from another font than before, so a few of them look different.
- Pages are a little faster: Speedometer 3.1, both versions at the same moment in 6 rounds, gives 1.03 times the score of 0.26.0 on a calm
  PC (1.02 to 1.09) and 1.1 times on a busy one (1.00 to 1.19). Brave is now 1.09 times as fast as Crisp on a calm PC. Processor time
  of an open page is the same.
- Pages that ask where their window is no longer stop for the answer: 2,000 questions took 0.2 to 1 second, now 1 ms. The answer is still
  always zero, so that pages cannot use it to recognise you.
- Details: `docs/perf/0.27.0-speed.md`.

## 0.26.0 - 2026-12-31

- Pages are faster. Speedometer 3.1, both versions at the same moment in 4 rounds, gives 1.31 times the score of 0.25.2 (1.25 to 1.37).
  Building pages takes 34% less time and scripts 4 to 11% less in a test the engine was not tuned for, and 20 things that few pages use
  take 12% less time on average, with none of them measurably slower. Brave is now about 1.2 times as fast as Crisp, before 1.4 times.
  Memory and the processor time of an open page are the same. The download is larger: 118.2 MB, before 107.4.
- How: the engine is built from a recording of which of its code pages really use, as Brave is. The recording was made here
  with Speedometer, a local page and 15 public sites. Your copy of Crisp records nothing.
- For developers: `scripts\build-webkit.ps1 -Record` and `trial\train-webkit.ps1` make such a recording, and
  `trial\rare-speed.ps1` checks the code a recording misses. The engine trial drives Brave without Playwright now.
  Details: `docs/perf/0.26.0-speed.md`.

## 0.25.2 - 2026-12-28

- Newer WebKit: the engine that shows web pages is now from 2026-12-28, 141 changes newer than the one in 0.25.1. The titles of two sound
  like security. One is about a check Crisp relies on too: the process that keeps your cookies now turns away a page process that asks for
  cookies with an invalid address. The sandbox checks give the same results as before. Speed is the same:
  Speedometer 3.1, both versions at the same moment in 8 rounds, gives 1.006 times the score of 0.25.1 on average (0.95 to 1.06).
- It is the third WebKit update in a row that is at most a day old, so one more of the six conditions for removing the warning about real
  accounts is met. The one that is left: someone outside Crisp Tech has to look for holes.
- The list of revoked certificates is new, from 2026-12-28: 8,364,380 certificates, before 8,382,100. It catches 121 of 145 test
  sites with a revoked certificate and none of 149 with a good one.
- The list of dangerous sites is new, from 2026-12-28: 867,757 names, before 870,079. Such sites come and go, so the number can fall.
- For developers: `trial\fonts-shell.ps1` checks that fonts with many weights in one file are measured and drawn as a page asks (11 checks;
  all its numbers are the same in 0.25.1). All 55 patches still apply; the content of 54 did not change.
  The site list no longer clicks on a video that plays by itself: YouTube now pauses it then, in 0.25.1 as well. With that,
  29 of the 30 sites show their real page; PayPal asks automated browsers to prove that they are human.

## 0.25.1 - 2026-12-27

- A 1080p video shown smaller in the window no longer keeps a processor core busy. The process that draws takes 23 seconds of processor
  time per minute instead of 56, and on a busy PC the page goes on drawing 61 times per second instead of 29. Large pictures that a page
  shows at less than three quarters of their size are drawn about 8 times as fast too. The picture stays the same: no colour value in a screenshot differs by
  more than 1 of 255 (`trial\scaled-video-shell.ps1`).

## 0.25.0 - 2026-12-26

- Full screen: videos and pages that ask for it after a click fill the screen, and F11 does it for any page. Crisp says at the top whose
  page it is, in a window the page cannot cover, and Esc always ends it, even when the page wants to keep the key
  (`trial\fullscreen-shell.ps1`: 18 of 18 checks; 0.24.0 has none of this).
- Ctrl+Shift+T brings back the last 10 tabs you closed, with Back and Forward.
- "Restart now" after an update brings back all your tabs, before only the one you were looking at. After a crash Crisp asks whether to open
  the tabs from last time. "Open the tabs from last time at every start" in the Menu does it always; it is off at first. Tabs that come back load only
  when you choose them, so 20 tabs start one page process instead of 20 (`trial\session-shell.ps1`: 15 of 15). Back and Forward do not survive a restart.
- Delete browsing data (Ctrl+Shift+Del): cookies and site data, stored copies of pages, and, if you tick it, history and closed tabs.
  Before, the only way was to delete the profile folder by hand. Nothing of it is left in the page or in the profile's files afterwards
  (`trial\clear-shell.ps1`: 10 of 10). Bookmarks, saved passwords, settings and downloaded files stay.
- Fixed: after a window that a page had opened was closed, animations in that page could stay frozen for good (`trial\timer-shell.ps1`: 0 of 30
  rounds, in 0.24.0 one within 19). The page's clock stopped while the page was still waiting for it.
- Speed and memory are the same as before: the window opens after 77 ms against 79 (medians of 30 starts), a Wikipedia article takes 7.8 s of
  processor time per minute against 7.9, and closing 8 of 10 tabs frees just as much memory although Crisp remembers them. A 1080p video in full screen runs
  at 61 frames per second with 0 to 3 late frames in 1,000.

## 0.24.0 - 2026-12-25

- Import passwords: "Import..." in the Passwords window reads the passwords file (CSV) that Brave, Chrome, Edge, Firefox, Bitwarden and KeePassXC
  export. Everything in the file is saved or nothing, a damaged file is refused as a whole, and Crisp says how many lines it left out and
  why (logins for apps, sites without encryption). For a login that Crisp has with another password it asks which one to keep. 10,000 logins take 3
  seconds. Afterwards it offers to delete the file, because everyone who gets hold of it can read it.
- Export passwords: "Export..." writes such a file, so your passwords can move to another PC, Windows account or browser.
- Windows asks who is there before Crisp shows a saved password or exports them, with your Windows password or PIN. After a yes, more can be
  shown for a minute while the window stays open; an export asks each time. A tick box in the Passwords window turns the question off,
  which asks too. Filling in on a site works as before, without the question. (`trial\import-shell.ps1`: 25 of 25 checks; 0.23.4 has none of this.)

## 0.23.4 - 2026-12-25

- Other sites' cookies are blocked. A picture, script, frame or request that a page loads from another site takes no cookies along
  and can set none, so trackers cannot follow you with them. Before, all were sent except those marked SameSite
  (`trial\cross-shell.ps1 -Part cookies`: 12 of 12 checks, before 1 of 11). A few embedded sign-ins, comment boxes and players will not know you
  any more. Pages you go to yourself keep their cookies.
- Fixed: a page's process that was taken over could get another site's data by asking the network process for it. A frame got the local
  storage, the names of the databases and the private pages of the site around it; any page got the private pages and local
  storage of any site. Now neither gets anything (`trial\cross-shell.ps1`: 37 of 37). An attacker would first have had to break into WebKit.
- Fixed: a tab in which you had opened a local file could still get other files of that drive after you went on to a web page. Now that ends
  when the file is closed (`trial\file-shell.ps1 -Part ask`: 8 of 8, before 7).
- Someone who can answer for github.com could keep Crisp from hearing about updates by sending an old signed file again. Crisp now
  remembers the newest one it has seen and refuses older ones, for updates and for both lists. It says so when it cannot confirm that a
  version is the newest. A copy that was signed in the last 30 days and is not older than the last one seen is still not noticed.
- Fixed: Crisp opened a port for WebKit's remote inspector when the environment variable `WEBKIT_INSPECTOR_SERVER` asked for it. That part is
  gone (`trial\guards-shell.ps1`: 0 ports, before 1).
- The status bar says when pages or the drawing process run with less protection than usual, because Windows refused their sandbox.
- Speed is the same: Speedometer 3.1 gives 14.0 against 13.8 for 0.23.3 (medians of 6 runs, both at the same moment, beside a game, so
  the numbers are lower than usual), and a Wikipedia article takes 9.1 s of processor time per minute against 9.0. All 30 sites of our list open.

## 0.23.3 - 2026-12-25

- Newer WebKit: the engine that shows web pages is now from 2026-12-24, 396 changes newer than the one in 0.23.2. The titles of 10 of
  them sound like security, but most of those are for other systems or for WebKit's own tests. Two are about code Crisp has too: a check for
  invalid addresses in the store that sites use to work offline, and memory used after it was freed in the code for screen readers.
  The sandbox checks give the same results as before. Speed is the same too: Speedometer 3.1 gives 20.4 against 20.5 (medians of 4 runs
  in turns), and a Wikipedia article takes 9.6 s of processor time per minute against 9.5.
- The list of revoked certificates is new, from 2026-12-25: 8,382,100 certificates, before 7,920,324. It catches 121 of 146 test
  sites with a revoked certificate and none of 150 with a good one.
- The list of dangerous sites is new, from 2026-12-25: 870,079 names, before 878,946. Such sites come and go, so the number can fall.
- For developers: `scripts\webkit-update.py switch` no longer stops at a file that was edited and put back
  (`scripts\webkit-update-test.py`: 17 of 17). All 48 patches still apply; the content of 44 did not change.

## 0.23.2 - 2026-12-25

- Fixed: a page's process that was taken over could open the process of another page, change its memory and take its handles, because all
  shared one Windows sandbox. Now each has its own (`trial\apart-shell.ps1`: 5 of 5 checks, before 1 of 5). An attacker would
  first have had to break into WebKit; this is what was left of the way from one site to another after that.
- Fixed: such a process could also say it was another page's process and was believed. It then had handles taken out of that process
  or put into it. Now each connection is tied to the process Crisp started for it.
- When a page's process crashes, Windows could show its error box over whatever program you were using. Crisp now tells Windows not to
  (set in the code; not tried with a real crash yet).
- Fixed: on a site Crisp does not know, a page could try out guesses against your saved passwords by typing them into its own password
  box and watching whether the "this is your password for..." warning came up. Now Crisp compares a password only when you typed or
  pasted every character of it into that box yourself (`trial\sites-shell.ps1`: 0 of 3 ways to guess work, before all 3 did).
- A security problem can be reported privately (`SECURITY.md`), and `docs/security-review.md` is a brief for anyone who wants to look for
  holes in Crisp: what it claims, which file does it, how it is tested, and the gaps we know of. Writing it turned up the three holes
  above.
- For developers: a program that crashes in a hidden test no longer shows Windows' error box on your screen.

## 0.23.1 - 2026-12-24

- Fixed: moving things stuttered for a moment more often than before 0.23.0 when the PC was busy. With the same extra load on the
  processor, 3.0 of 1,000 frames of a changing text came more than 25 ms after the one before; 0.23.0 had 8.5 and 0.22.0 had 2.9. For an
  animation it is 0.3 against 2.1 and 0.7. It takes no more of the processor (10.3 s per minute against 10.0, within the spread).
- For developers: `trial\quiet.ps1` and `trial\check-all.ps1` take `-NormalPriority`: at the usual low priority the checks fail for want of
  processor time when other programs are busy.
- For developers: test profiles older than a day and what the linker's cache no longer needs are deleted. Together they had grown to
  104 GB. `scripts\trim-link-cache.py` does the second after every WebKit build.

## 0.23.0 - 2026-12-24

- Parts of a page that come from another site (ads, embedded players, sign-in boxes) run in a process of their own. Code that
  breaks out of WebKit in one of them no longer finds the page around it in its memory. All such parts of one tab
  usually share one process: they are separated from the page, not from each other.
- Such a part can draw only itself. A test build whose part tries once a second to draw over the whole window, or into other
  parts, got nothing on the screen in 80 looks each; with the two defences taken out it did in 80 of 80 and at least 51 of 80.
- If the process that draws the pages ends, the picture comes back whole. In a test that ends it at 24 exact points, twice in a
  row, all 24 were right again in three rounds (72 of 72). The first version of this drawing managed 1 of 24.
- The price is memory: 6% more with 20 tabs awake (3,187 MB against 2,998), 218 MB against 144 for the first page. The default limit of
  1,000 MB still holds (865 MB with 20 tabs open). Speedometer 3.1 is
  the same within its spread (medians of 6 runs in turns: 18.8 with it, 18.5 without, on a busy PC). A page with an animation
  uses more of the processor: 7.6 to 9.7 s per minute against 5.7 to 6.6. Moving things run at 61 frames per second (0.22.0: 63), but
  on a busy PC they stutter for a moment more often: 5 of 36 readings were below 50 frames per second, against 1 of 36.
- Fixed: videos shared one volume. A video that opened set all others to full volume for a moment, muted ones too, and muting
  one silenced the rest. Each has its own now: a tone at volume 0.001 beside ten muted videos stays at 0.00013, where 0.22.0's
  code jumped to 0.13.
- `--no-site-isolation` turns the separate processes off. The option `--compositing` is gone: it showed a black page.
- For developers: `trial\quiet.ps1` mutes everything a test starts through Windows' volume mixer.
- For developers: `trial\frames-shell.ps1` (22 checks), `trial\attack-shell.ps1`, `trial\loss-shell.ps1` and `trial\engine-hooks.py`, a
  test build of the engine that plays a frame that was taken over, ends the drawing process at an exact point, and draws for
  screens at 125% and 150%.

## 0.22.0 - 2026-12-23

- Crisp warns about dangerous sites. It carries a list of 878,946 names known for phishing, malware and scams (HaGeZi's
  Threat Intelligence Feeds) and shows a warning instead of opening one, however you got there: a typed address, a link,
  a redirect, a script, a form or a new window. "Go back" leads away and "Open it anyway" opens it. Frames from such sites
  are left out, and files from them are not saved without a question. The list is on your PC, so nobody is told where you go.
- A note when a site that Crisp does not know asks for a password. New phishing sites are on no list yet, but they are not
  among the million best-known sites either: 99.3% of 7 days of phishing reports from CERT Polska were not. The price is a
  note on some honest sites too (28.8% of 8,275 lesser-known ones). It comes once per site, never blocks anything,
  and stays away from sites you visited on an earlier day, bookmarked or saved a password for.
- A stronger warning when you type a saved password on a site that Crisp does not know and that it does not belong to.
- "Check for updates" also renews the list of dangerous sites. Still nothing is fetched until you press it.
- Fixed: after "Restart now", a list given with `--revoked-list` was forgotten.
- For developers: `trial\sites-shell.ps1` (38 checks; 0.21.0 passes the 13 that hold without the feature),
  `scripts\site-lists.py` builds both lists.
- A site that hangs up is no longer said to have outdated encryption. The page now says "connection dropped", that the
  site may be having trouble, and to press Reload. Sites whose encryption really is outdated keep their message.
- For developers: `trial\drop-shell.ps1` plays 8 kinds of failing sites (10 checks; 0.21.0 passes 4). Checks wait longer
  on a busy PC, and `trial\check-all.ps1` takes `-Cpus`.

## 0.21.0 - 2026-12-23

- Crisp prints: Ctrl+P, "Print..." in the Menu and the right-click menu, and pages that print by themselves.
- "Save as PDF..." in the Menu makes a PDF with real text you can search and links that work. A Wikipedia article gave
  9 pages with 298 links in 1.5 s.
- Ctrl+S saves a page: everything in one file (.mhtml), only its HTML, or a PDF. Saving asks the site for nothing. A
  saved MDN page, a saved Wikipedia article and the test page looked the same when opened again (0 pixels differ).
- Crisp opens saved pages (.mhtml), also from other browsers, but only to look at: no scripts run in them, they do not
  count as the site they say they are from, and nothing is loaded from the internet until you click a link. A page made
  to do harm sends 17 kinds of requests as a plain HTML file and none as a saved page.
- A web page that uses Ctrl+S or Ctrl+P itself, such as an online editor, still gets the key first.
- Not yet: a print preview, headers and footers, printing only the selection, and a page's wish for landscape paper.
- For developers: `trial\print-shell.ps1` (20 checks) and `trial\save-shell.ps1` (21 checks).

## 0.20.0 - 2026-12-22

- Crisp is faster: 20.0 on Speedometer 3.1, against 13.0 in 0.19.0 (+54%). Brave gets 32.4 on the same PC. How it was
  measured, and what is left: docs/perf/0.20.0-speed.md.
- Timers and messages inside pages arrive on time. They waited for Windows' 15.6 ms clock: a message a page sends to
  itself took 30.8 ms and takes 0.02 ms now.
- Less CPU for pages with an animation: a Wikipedia article left open uses 7.1 s of CPU per minute,
  against 8.5 and 9.8 s in two runs of 0.19.0.
- WebKit's own timers in the browser process run now. They never did, so work it puts off until later, such as
  dropping old cached pages, was not done.
- A jump in a streamed video counts as done only when its picture is there. It ended sooner before, which the slow
  clock covered up.
- For developers: `trial\timer-shell.ps1` (10 checks) and `trial\speedometer.ps1`. The WebKit build uses link-time
  optimization (5.2 GB more disk space) and 8 threads instead of 12, because 12 nearly used up the memory of a 32 GB PC.

## 0.19.0 - 2026-12-21

- Crisp asks before a form on a secure page sends what you typed without encryption. "Do not send" is the
  button that is chosen. Up to 0.18.0 such forms went out without a word.
- Crisp asks before it saves a file that comes over plain HTTP, or passed a plain HTTP site on its way,
  because someone on the network could have swapped it. Files from this PC (localhost) are not asked about.
- Closed a leak: data that a page sends while you leave it (3 kinds), and requests that a page waits for, followed
  a redirect from HTTPS to plain HTTP. They are blocked now, like other parts of a secure page.
- Fixed: after an update that was downloaded within seconds of Crisp's first start in a new folder, no page loaded
  any more, not even after a restart. This version also repairs a copy that is already in that state.
- Measured for the first time: 33 kinds of page parts asked for over plain HTTP by secure pages, directly,
  through redirects and from frames and workers. None get through now; the leak above is what 0.18.0 let through.
- One more condition for the README's warning about real accounts is true: 3 of 6. The warning stays for now.
- The README said there is no Google code in Crisp. That was wrong: ANGLE and some image, font and compression
  libraries were written by Google. It says so now. Crisp still never contacts Google by itself.
- For developers: `trial\mixed-shell.ps1` checks all of this with made-up sites (33 checks), and
  `trial\video-shell.ps1` takes `-Exe`.

## 0.18.0 - 2026-12-21

- Crisp can save passwords and fill them in. After you sign in to a site, a bar at the bottom offers to save
  the password; when you come back, it offers to fill it in, with a click or Ctrl+Shift+L. Nothing is saved
  or filled in without your click, and only the exact site a password was saved for gets it. They stay on this
  PC, encrypted for your Windows account, sites and user names included. Name and password were filled in on 12 of
  14 real sign-in pages (one uses a kind of form Crisp cannot see into yet, one showed a check for robots). Pages
  load as fast as before (building a page 184 ms, was 183).
- Menu, then Passwords: search, show, change and delete saved passwords.
- Passwords cannot be imported or exported yet. If you move to another PC or Windows account they do not come
  along, so keep another copy of the ones you need.
- The README now lists what has to be true before its warning about real accounts goes: 2 of 6 are. Until then,
  please try saved passwords with test accounts.
- For developers: `trial\passwords-shell.ps1` checks saving and filling, also against hostile pages (31 checks).

## 0.17.2 - 2026-12-21

- Excalidraw rarely stays blank now. Its drawing area often never appeared: 16 of 20 loads with
  0.17.1, 1 of 50 with this version. Its connection often stops for good when a browser sends
  anything in the middle of a large download, and Crisp did so on every visit. The one blank load
  got stuck on the same large file, for a reason not found yet. (Brave got stuck too, in 8 of 12
  loads, when a test asked for more files during the download on purpose.)
- Crisp no longer downloads the file that describes a site as an installable app, because it cannot
  install sites. That is one request less on every site that has one.
- For developers: `trial\net-shell.ps1` checks that everything a server sends reaches the page (12 checks).

## 0.17.1 - 2026-12-21

- Newer WebKit: the engine that shows web pages is now from 2026-12-20, 246 changes newer than the one in
  0.17.0. At least 6 of them look like security fixes by their titles, 3 of those for memory used after
  it was freed. The sandbox checks give the same results as before, and speed is the same (JavaScript 64 ms,
  was 65; building a page 166 ms, was 166; averages of 3 rounds).
- For developers: `scripts\webkit-update.py` moves Crisp to a newer WebKit step by step, with a way back,
  and `scripts\package.ps1` warns when WebKit is over 14 days old. All 30 patches still apply; 26 did not
  change. `trial\check-all.ps1` runs every browser check in about 4 minutes, and the site list takes 2
  minutes with `--lanes 4` (was 12).
- For developers: `scripts\build-webkit.ps1` now lists every broken file in one run and uses the number of
  jobs you give it. WebKit's own script ignored both on Windows.

## 0.17.0 - 2026-12-20

- Dark theme. Menu, then Theme: Match Windows (the default), Light or Dark. It covers every Crisp
  window, box, menu and scroll bar and Crisp's own pages, and web pages that have a dark version show
  it. It changes at once, without a restart or reload. Bright pixels in the Bookmarks window went from
  89.4% in light to 0.3% in dark, in the dashboard from 87.1% to 1.4%.
- Crisp has its own title bar in the Win95 style, with minimize, maximize and close buttons.
- A new tab shows your bookmarks and the pages you opened last instead of an empty page. It is made on
  your PC and loads nothing.
- Everything in the main window can be reached with the keyboard: Tab goes through a page's links (it
  used to skip them), then the toolbar. F10 or Alt+M opens the Menu, and buttons and fields in the
  other windows have an underlined letter to use with Alt.
- Messages and questions from a page are titled with its site, so a page cannot pass one off as Crisp's.
- Crisp's windows follow Windows' "Text size" setting.
- An address with a port that browsers refuse, such as 6667, now says so and no longer suggests to
  reload. Error pages give a short code instead of curl's sentence about SSH.
- Smaller things: Ctrl+D lists the folders you have; closing during a download offers "Close and stop"
  and "Keep downloading"; empty lists say what goes there; the find bar's Close button is at the right
  edge; Reload is off on a new tab, and the address of the last tab no longer stays in the address bar.
- Bookmarks. Ctrl+D saves the page you are on, with a name and a folder you choose. The Bookmarks window
  (Ctrl+Shift+O) searches, opens, changes and deletes them, and imports the bookmarks file Brave and
  other browsers export, folders included. It exports one too.
- History. The History window (Ctrl+H) lists the pages you opened in the last 90 days, newest first, to
  search, open or delete. "Clear history..." empties it without signing you out of sites, and it can be
  turned off. It is encrypted on disk with Windows DPAPI.
- The address bar suggests pages from your history and bookmarks while you type. Nothing you type is
  sent anywhere until you press Enter (checked: 0 requests).
- Uploads. "Choose file" buttons work: the page gets the files you pick, and only those. Until now the
  file window opened but nothing arrived.
- A page's text questions (JavaScript `prompt()`) get a box to answer in. Until now they were answered
  as Cancel without being shown.
- Settings, bookmarks and history live in a new `Private` folder in the profile, which the sandboxed
  network process can neither read nor write. An existing `settings.txt` moves there on the first start.
- **Fix:** storing a picked file in a page's own database (IndexedDB) kept a processor core busy for
  ever in WebKit's network process. It now works.
- Speed shows no difference from 0.16.0: JavaScript 65 ms against 64 to 67, DOM 180 to 185 ms against
  182 to 185 (2 runs each, alternating). The site list passes 29 of 30 automatic checks:
  meta.discourse.org stopped at its "Checking your browser..." page, as it now does in 0.16.0 too.
  With nothing open for 5 minutes Crisp contacted 0 servers, and crisp-guard scores it 96 of 100, as
  before. The download grows from 89.6 to 89.8 MB.
- Not yet: folder uploads (a folder button asks for files), printing and saving a whole page.
- For developers: WebKit patches 0029 and 0030; `crisp-guard probe --dir`; `trial\theme-shell.ps1` (25
  checks); `trial\upload-shell.ps1` (26 checks) and
  `trial\library-shell.ps1` (21 checks; 3 passed on 0.16.0, all of them checks that pass when the
  feature is missing).

## 0.16.0 - 2026-12-20

- Downloads. Crisp asks where to save each file, shows progress in the status bar and lists downloads
  in their own window (Ctrl+J), where you can stop one or show it in its folder. Or tick "Save
  without asking" there. Until now, links to files did nothing.
- Crisp never opens a downloaded file by itself. It marks each file as coming from the internet, so
  Windows can warn before running it, without writing down the address. An incomplete file ends in
  `.crisp-part` and is deleted when the download fails or is stopped. A name suggested by a site cannot
  leave the folder you chose, and shortcuts (`.lnk`, `.url` and similar) get an extra ending.
- A page that starts a download without a click is always asked about, and gets no second try after
  you press Cancel. A site whose certificate is refused cannot deliver a file either.
- The network process still cannot open your files: the browser process creates the file and hands over
  permission to write to that one file. It stays blocked from 6 of 7 sandbox checks.
- Find in page: Ctrl+F, with all matches marked and counted. F3 or Enter goes to the next one and
  Shift+F3 or Shift+Enter to the previous one.
- Zoom from 25% to 500%: Ctrl and plus, minus, 0 or the mouse wheel. Each tab keeps its own level, also
  after it slept.
- The right-click menu is now Crisp's own: open a link or picture in a new tab, save it, copy, cut,
  paste, back, forward, reload and find.
- **Privacy fix:** the menu built into WebKit, which every version up to 0.15.0 showed, had "Search the
  Web" on selected text. It sent that text to Google. The entry is gone.
- **Security fix:** that menu also let you open a web page's link to a file on your PC. Crisp's menu only
  offers to copy such a link.
- A Menu button lists these features with their keys.
- Sizes in the update text are now given the way this file gives them (the list of revoked
  certificates was shown as 24.3 MB, here as 25.5 MB).
- Speed shows no difference from 0.15.0: JavaScript 75 to 81 ms against 81 to 83, DOM 212 to 214 ms
  against 214 to 216 (2 runs each). All 30 sites of the site list pass the automatic checks (29 in
  0.15.0, where excalidraw.com failed; that one comes and goes). PayPal counts as
  a pass but showed its "Confirm you're human" page instead of the sign-in form, as in 0.10.0. The
  download stays at 89.6 MB.
- Not yet: file uploads, printing, saving a whole page, and resuming a download.
- For developers: WebKit patch 0028; `trial\page-shell.ps1` (20 checks, 2 of them passed on 0.15.0) and
  `trial\downloads-shell.ps1` (28 checks; 2 of the first 25 passed on 0.15.0).

## 0.15.0 - 2026-12-20

- Crisp now refuses sites whose security certificate has been revoked, for example because its key
  was stolen. An error page says so, and there is no way past it. revoked.badssl.com, a public test
  site, loaded as "Secure (HTTPS)" in 0.14.0 and is refused now.
- The check uses a list on your PC (7,920,324 revoked certificates, 25.5 MB), so nobody is told which
  sites you visit. It makes the download 89.6 MB (65.3 in 0.14.0). Of 153 test sites with a revoked certificate it
  catches 126, and it flags none of 157 test sites with a good one, nor any of the 28 HTTPS hosts of
  the site list. About 1 in 17 million good certificates would be refused by mistake.
- Not covered: certificates issued by Google (YouTube, Discord and Notion use them), because Crisp
  never contacts Google, and certificates revoked after the list was made.
- "Check for updates" also offers a newer list when there is one, without a new version of Crisp. It
  is signed like an update. Crisp never fetches it by itself; after 30 days the status bar reminds
  you. The privacy dashboard shows the list's date.
- Speed and memory show no difference from 0.14.0: JavaScript 70 to 76 ms against 72 to 73, DOM 193 to
  197 ms against 191 to 196 (2 runs each), network process 254 to 256 MB on both. Page load times
  varied too much between runs to show a difference; one lookup takes 2.3 µs.
- 29 of the 30 sites of the site list pass the automatic checks. The one that failed, excalidraw.com,
  sometimes does not show its drawing board. It is not new: alternating the two versions, it failed 2 of 7
  times in 0.14.0 and 1 of 7 in 0.15.0.
- New option `--revoked-list FILE`.
- For developers: `scripts\revoked-list.py` builds the list, `scripts\sign-update.ps1 -RevokedList` signs
  it, and `trial\revoked-shell.ps1` tests it. `trial\quiet.ps1` no longer ends a run because of a console
  program's invisible 0 x 0 window, and names the window when it does end one. `TRIAL_CRISP_EXE` runs
  the site list with another build.

## 0.14.0 - 2026-12-19

- WebKit's network process, which fetches every page, can no longer read your files. It now
  runs with a restricted token, so Windows refuses it every file that only your account may
  open. Of 7 things a hacked process might try it is blocked from 6 (5 in 0.13.1); the seventh,
  connecting to the network, is its job. Folders that every account on the PC may read, which
  by default includes second drives such as D:, are still readable.
- Local files you open in Crisp are now opened by the browser process, which first checks that
  the tab may read them. In a test build whose network process asked for files it should not
  get, 2 of 32 requests were granted: the two for a file the open local page may read.
- Opening a folder address (`file:///C:/some/folder/`) shows an error page instead of a blank tab.
- If the key that protects the cookies is lost or damaged, the cookies it can no longer open are
  removed and a new key is made, whichever process notices first.
- Speed, back to back against 0.13.1: JavaScript 63 to 65 ms on both, DOM 173 ms against 172 to
  176 ms (3 runs each). Page loads, median of 5: example.com 499 ms against 462, Wikipedia 566
  against 598, w3.org 554 against 499; single runs differ by more than that. All 30 sites of the
  site list pass the automatic checks, and YouTube plays.
- For developers: `trial\quiet.ps1` runs any test script on a hidden desktop, at low priority and
  with a CPU limit, so tests no longer open windows on your screen or take the keyboard.
  `trial\file-shell.ps1` checks local pages. The test server no longer uses ports browsers
  refuse, which could make a test fail.
- Your cookies survive the update from 0.13.1, and going back to it (6 of 6 test runs).

## 0.13.1 - 2026-12-18

- The privacy dashboard and crisp-guard no longer count other programs' processes as the
  browser's. Windows reuses process IDs, so a browser given an ID that another program used
  before also got that program's leftover processes: a wrong score, a wrong memory figure, and
  background tabs that could sleep too early. A process now only counts if it is not older than
  its parent. On a real case on the test PC, crisp-guard reported 270 processes before and 1
  now, which is correct. Reading the process list also takes about half the time (3.1 ms
  against 5.8 ms).

## 0.13.0 - 2026-12-18

- WebKit moved from its 2026-12-12 code to 2026-12-18 (867 upstream changes, a 40.8 MB
  download). All 25 Crisp patches carried over: 17 applied as they were, 8 had to be merged,
  and 5 needed small code fixes to build (text shaping moved to a new file, file paths and
  lists changed type).
  Nothing got slower, measured back to back against 0.12.0: JavaScript median 66 ms against
  72 ms, DOM 180 to 194 ms against 190 to 205 ms, Wikipedia 9.2 s CPU per minute against
  10.3 s. The 30-site list still passes (30 of 30, YouTube plays), and the sandbox checks are
  unchanged (page and GPU processes 7 of 7 blocked, network process 5 of 7, crisp-guard 95 of
  100 without an idle test).

## 0.12.0 - 2026-12-18

- WebKit's GPU process, which draws every page from the commands page processes send it, now
  runs in its own app sandbox (an AppContainer with no permissions, separate from the page
  process's) in a job that allows it no other processes. Of 7 things an exploited process might
  try, it is now blocked from all 7 (0 before): reading or writing your files, writing your
  registry, changing the browser's memory, taking its handles, starting programs and connecting
  to the network. All three WebKit processes are now sandboxed. WebGL and the 2D canvas still
  draw (4 of 4 checks), the 30-site list still passes (30 of 30, YouTube plays), and CPU use is
  unchanged (Wikipedia 8.5 s per minute against 10.1 s for 0.11.0, measured back to back).
  crisp-guard's score rises from 86 to 96 of 100 (sandbox 30 of 30; Brave 20). WebKit patch 0025.

## 0.11.0 - 2026-12-17

- WebKit's network process, which fetches every page and keeps your cookies, now runs in a
  sandbox: Low integrity, in a job that allows it no other processes. Of 7 things an exploited
  process might try, it is now blocked from 5 (0 before): writing your files, writing your
  registry, changing the browser's memory, taking its handles and starting programs. It can
  still read your files and connect to the network. Pages, HTTPS checks (11 of 12 as before),
  cookies, video and sound work as before, and HTTPS pages load as fast as in 0.10.0 (median
  450, 546 and 418 ms against 455, 565 and 436 ms on three sites). crisp-guard's score rises
  from 76 to 86 of 100 (sandbox 20 of 30, as for Brave). WebKit patch 0024.

## 0.10.0 - 2026-12-17

- YouTube plays. Crisp now has Media Source Extensions, the way YouTube and many other sites
  stream video: the page hands the browser pieces of MP4 (H.264 video, AAC sound), which Crisp
  decodes inside the page sandbox, with the sound played by the browser process as for other
  video. Both YouTube pages on the trial's site list play (picture checked); before, they said
  "Your browser can't play this video". A 60 s run of a YouTube video played 60.7 s of video in
  60.6 s at 854x480, 30 frames per second, 0 frames dropped. A local test streams red and blue
  test clips in 4 KB pieces and checks the frames at 1 s and 3 s and after seeking back from the
  end, and its 440 Hz tone reaches the speakers' meter at volume 0.001. WebKit patch 0022.
- Blurred backgrounds under a playing video no longer use several processor cores. YouTube puts
  its player on a blurred copy of the thumbnail, and without GPU compositing Crisp blurred it
  again for every video frame: 216.4 s of CPU per minute of playback (198.2 s in the GPU
  process). Crisp now keeps the blurred result until something in the blurred element changes:
  20.8 s per minute (GPU process 4.2 s), with the same frames played. A local test page with
  the same layout: 88.5 s per minute in 0.9.2, 11.1 s now, and blurred elements still show
  their new colour right after it changes. WebKit patch 0023.
- Pages that ask which formats Crisp decodes smoothly (`navigator.mediaCapabilities`) get an
  answer: Crisp said "not supported" for every format, now it answers as `canPlayType` does.
- Measured on the trial's site list: 28 of 29 sites work in Crisp (26 in 0.9.2; Brave 29 of 29).
  Still failing: eBay on most visits.

## 0.9.2 - 2026-12-16

- Sites that use a variable web font now draw text at the right weight. MDN's text font
  (Inter) drew hairline-thin at every weight; now regular text is regular and bold is bold, and
  its widths are within 0.5% of Brave's at weights 100, 400, 700 and 900 (720.0 to 857.8 px,
  Brave 716.8 to 855.9; before, 811.2 px at all four). WebKit patch 0020.
- Crisp tells sites it runs on Windows 10 or 11 ("Windows NT 10.0" in the user agent), as other
  browsers do, instead of Windows 8 ("6.2"). eBay refused every visit with the old string.
- WebM video plays. The page sandbox could not see the VP9 decoder Windows installs from the
  Store (0 found inside the sandbox, 1 outside), so WebM files failed with "format not
  supported". Crisp now loads Microsoft's Store decoders (VP9, VP8, AV1, HEVC, MPEG-2, Vorbis,
  Theora) into the sandboxed page process itself. A VP9 + Opus test clip shows the right
  frames and its sound reaches the speakers' meter; Wikimedia Commons' VP9 file plays. WebKit
  patch 0021.
- Pages asking which video formats Crisp plays get true answers. Crisp said "probably" for any
  codec in a known container (H.266 included, which no Windows decoder handles); it now checks
  the codecs against the decoders this PC has, and says "maybe" when a page names no codecs.
  The first answer on a page takes about 8 ms longer (9 to 13 ms against 2 to 7 in 0.9.1);
  later ones take under 0.01 ms, as before.
- Measured on the trial's site list: 26 of 29 sites work in Crisp, one more than the WebKit
  build the trial chose it for (25; Brave: 29 of 29). Still failing: YouTube (no Media Source
  Extensions) and eBay on most visits.

## 0.9.1 - 2026-12-16

- Pages with a small animation no longer keep your processor busy. With a Wikipedia article
  open (its pulsing dot under the star), Crisp used 35.8 s of CPU per minute across its
  processes; now 8.6 s, 76% less (crisp.exe 6.0 s to 1.4 s, page process 11.9 s to 5.6 s, GPU
  process 18.0 s to 1.6 s; `trial\cpu-shell.ps1`, 60 s per page). The cause was in WebKit
  (patch 0019): when a box's overflow was updated without a full layout, its new repaint area
  was computed with the box's own offset added twice, so it never matched the old one and the
  whole box was repainted, twice. A 20 px spinning square repainted the whole page body on
  every frame (934,920 pixels); now it repaints 784. Drawing is unchanged: animations stopped
  part way leave 0 stale pixels in 4 test layouts (`trial\repaint-shell.ps1`, 5 of 5 checks),
  and a test page matches 0.9.0 pixel for pixel. Page speed is unchanged (JavaScript 72 ms,
  page building 184 ms, against 75 and 187 ms).
- The window copies only the changed rows to the screen instead of going through cairo (patch
  0018). When the whole window repaints on every frame, crisp.exe uses 10% (1280x860) to 19%
  (1900x1040) fewer processor cycles (median of 5 interleaved runs).

## 0.9.0 - 2026-12-16

- Updates, only when you ask: the privacy dashboard shows the version and build date and a
  "Check for updates" button. Crisp then fetches a small update file from the latest GitHub
  release, checks its ECDSA P-256 signature against the key built into crisp.exe, downloads the
  zip, checks its size and SHA-256 and refuses entries outside the release's folder. The files
  are swapped when you restart or close Crisp, never under the running copy, and every move is
  undone if one fails; "Restart now" reopens the page you were on. Filter lists you added stay.
  Nothing is requested before you press the button. Checked end to end on an unpacked zip
  (`trial\update-shell.ps1`, 9 of 9): the shipped crisp.exe carries the signing key and shows
  the button; with a throwaway test key, changed update files, changed zips and zips that climb
  out of their folder are refused; a 72.4 MB update is downloaded and checked in 0.66 s and the
  restart takes 0.40 s. crisp.exe grows by 88 KB (to 557,568 bytes); start time, memory and
  page speed are unchanged.
- The status bar says when your Crisp is 30 days old or more (from the build date; no network).
- `scripts\update-key.ps1` makes the update signing key (kept encrypted for your Windows
  account, with a passphrase-protected backup) and `scripts\sign-update.ps1` signs a release
  zip. 0.9.0 is the first version with the key built in, so it is the first that can update
  itself; 0.8.0 and older need the new zip downloaded by hand.
- The zip's entries now use forward slashes, as the zip format requires. Before, unzip tools
  other than Windows' own could create files named like `crisp-0.8.0-win64\crisp.exe`.

## 0.8.0 - 2026-12-16

- A zip you can unpack and run: `scripts\package.ps1` builds `dist\crisp-<version>-win64.zip`
  (115 files, 65.2 MB, 177.3 MB unpacked) with the browser, the WebKit files and Visual C++
  runtime it needs, the filter lists and every bundled licence. Unpacked to a temporary folder
  with PATH cut down to Windows' own folders, it loads an HTTPS page, blocks with the bundled
  lists, sandboxes pages, plays video and loads no DLL from the build folder
  (`trial\package-shell.ps1`, 7 of 7 checks). The packaged copies of WebKit's files have the
  build folder's path rewritten (3,440 places), so they do not carry the builder's user name.

## 0.7.0 - 2026-12-16

- Privacy dashboard: the new Privacy button (or Ctrl+Shift+D) opens a window with the safety
  score and how each part was measured, every browser process with its memory, sandbox and
  exploit protections, and the connections open right now with Google-owned servers flagged.
  Gaps are shown in red. It reads Windows' own records every 2 seconds while open, sends
  nothing anywhere, and its score matches crisp-guard run from outside (70 and 70 on the same
  browser). Open on a blank page it costs 500 to 656 ms of CPU per minute and 0.4 MB; closed,
  nothing (`trial\dashboard-shell.ps1`, 6 of 6 checks).
- The RAM cap can be set in the dashboard. It takes effect at once and is saved in the
  profile (`settings.txt`); `--ram-cap` now sets the cap for one run without changing the
  saved one.

## 0.6.0 - 2026-12-15

- Tab sleeping: the browser keeps itself under a RAM cap (1000 MB by default, `--ram-cap MB`
  to change it, `--ram-cap 0` to turn it off). Above the cap, the tabs you used least recently
  go to sleep: their page closes and its memory is freed, and selecting the tab loads it again
  with its history and scroll position. The shown tab, tabs left less than 10 seconds ago,
  tabs playing sound and tabs linked to an open pop-up never sleep. The status bar shows how
  many tabs are asleep. On the trial's 20 sites, 20 open tabs took 687 MB (3,019 MB with
  sleeping off, same day; 3,076 MB in 0.5.1). A sleeping local test page woke with its history
  and scroll position in 59 to 295 ms, median 122 ms (`trial\sleep-shell.ps1`, 20 of 20 runs).
- A woken tab also returns to the right place on pages that scroll themselves while loading or
  open at an `#anchor`: WebKit now saves the scroll position when a tab leaves the screen
  (patch 0017). Without it such a tab came back at the top in 4 of 21 test runs (0 of 20 with it).

## 0.5.1 - 2026-12-15

- A web page that takes over its own page process can no longer read your files. WebKit's
  network process loaded any local file (`file:` address) a page process asked for; now it
  serves them only to a page process the browser opened a local file in, and only from that
  file's drive or network share (WebKit patch 0016). Tested with a temporary build in which a
  web page skips its own checks: it read a local file before the fix and is refused after, and
  local pages still load files from their folder, subfolders and parent folder (5 of 5 cases
  as expected, in 2 runs).

## 0.5.0 - 2026-12-15

- Video and sound play again, with the page still in its sandbox: 2 of 2 test videos play
  (0 of 2 in 0.3.0 and 0.4.0), and a local test clip shows the right picture at 1 s and 3 s and
  again after seeking back from its end (`trial\video-shell.ps1`). Also works in the Low
  integrity fallback.
- Video files now download through WebKit's network process like everything else, so ad
  blocking, cookies and the HTTPS checks apply to them. Before 0.3.0 the page process fetched
  them itself, past all three.
- Sound: the page process decodes it and the browser process plays it, since a sandboxed page
  has no audio device. The browser process checks everything the page hands it. Verified
  silently: Windows' audio meter shows the sound in the browser process at the volume the page
  asked for, and no audio session in the page process (`trial\audio-shell.ps1`).
- Video decoding uses the graphics card (Direct3D 11) when it can, and the processor otherwise.
  A 1080p, 30 fps clip plays at 30 fps with the page process at 24 to 27% of one CPU core,
  against 61 to 70% when decoding on the processor.
- Memory: all videos on a page share one graphics device, and a paused video decodes only the
  frame it shows. A paused video still holds about 137 MB at 1080p and 35 MB for a 320x240 clip,
  mostly the graphics card's decoder buffers, until the page removes it (four paused 1080p
  videos: 825 MB, then 260 MB once removed).
- RAM on the 20 trial sites with every tab live: 1,093 MB at 5 tabs and 3,229 MB at 20 (0.4.0:
  916 and 3,113 MB, when page videos failed to load; 0.2.0: 1,097 and 3,429 MB). Live sites
  vary between runs by about as much, so this is not a measured cost of the new player.
- Playback speeds other than 1x play without sound for now: 1 second at 2x moves the video
  2.02 seconds, and the sound comes back at 1x.

## 0.4.0 - 2026-12-14

Developer preview with a stronger sandbox for web pages. Still not safe for real accounts or
passwords: nothing updates, revoked certificates are not detected, and a page that exploits
WebKit can still read local files through WebKit's network process. Video does not play (since
0.3.0). The README's "Security status" section has the measurements.

- Web pages now run in an AppContainer, Windows' app sandbox, with no capabilities. Of 7 things
  an exploited page might try, it is now blocked from all 7 (5 in 0.3.0): it can no longer read
  your files or connect to the network directly. Nothing is registered in your Windows account;
  on its first start the browser gives all AppContainers read access to WebKit's program folder
  (1.1 s for 1,352 files), as Windows does for Program Files. If that is not possible, pages fall
  back to 0.3.0's Low integrity sandbox.
- WebKit's processes now talk over unnamed pipes, which no other program can find or open
  (named pipes before; an AppContainer may not create those).
- Local pages (`file:` addresses) load their own scripts and images in the sandbox: WebKit's
  same-drive check opened both files, which the sandbox may not do, and refused all of them
  (0 of 2 test scripts loaded before the fix, 2 of 2 after).
- Building WebKit from a fresh clone on Windows now works: Git no longer changes the line endings of
  the WebKit patches, which stopped them applying (0 of 13 applied from a fresh clone, now 14 of
  14).
- New trial scripts: `trial\clipboard-shell.ps1` (copy and paste, 3 of 3 in the sandbox) and
  `trial\video-shell.ps1` (2 MP4 files).
- Known issue, since 0.3.0: video does not play in the sandbox (0 of 2 test videos, MediaError 4;
  2 of 2 without it). WebKit's Windows media player downloads files itself instead of through
  the network process, so in 0.2.0 video also skipped ad blocking, the cookie jar and the HTTPS
  checks. 0.3.0 should have listed this; it had no video test.
- Other measurements: the scripted tab test passed 6 of 6 in 8 of 10 runs (the 2 failures were
  the first launches after a rebuild, which took 26 s instead of 16 s), blocking, HTTPS (11 of 12
  as expected, 8 of 8 refusals explained), cookies and 13 of 16 exploit protections as in 0.3.0;
  crisp-guard 70, 76 with the idle test (0 servers contacted). Local speed test: JavaScript 75
  to 104 ms and page building 207 to 214 ms (3 runs, median of 5 each) against 71 to 72 and 182
  to 195 ms for 0.3.0, with other programs using 30 to 49% of the CPU, so not comparable. RAM
  with 20 live tabs: 3,113 MB (3,051 MB for 0.3.0, live sites).

## 0.3.0 - 2026-12-14

Developer preview with a first sandbox for web pages. Still not safe for real accounts or
passwords: a page that exploits WebKit can still read your files and reach the network,
revoked certificates are not detected and nothing updates. The README's "Security status"
section has the measurements.

- Web pages now run sandboxed: WebKit's page process starts at Low integrity, in a job that
  allows it no other processes. Of 7 things an exploited page might try, it is now blocked from
  5 (0 in 0.2.0): writing your files, writing your registry, changing or taking handles from the
  browser's own process, and starting programs. Low integrity alone blocks 4; the job adds the
  fifth. It can still read your files and connect to the network. crisp-guard score 70, up from
  58 (sandbox 10 of 30 points: 1 of 3 WebKit processes); 76 with a 5-minute idle test, where
  Crisp contacted 0 servers (Brave 66, 10 servers).
- WebKit's processes now pass handles to each other safely: a process can no longer pull
  handles out of another one just by naming its process ID. Without this change the sandboxed
  page process could not talk to the rest of the browser.
- New `crisp-guard probe --pid <PID>`: tests what a process can really do by running those 7
  checks with its access token, next to crisp-guard's own token for comparison.
  `trial\probe-shell.ps1` runs it on the page process.
- No other measured change: the scripted tab test passes 6 of 6, blocking, HTTPS (11 of 12 as
  expected, 8 of 8 refusals explained) and cookie checks pass as in 0.2.0, and 13 of 16 exploit
  protections are still on. Local speed test: JavaScript 71 to 72 ms and page building 182 to
  195 ms (4 runs, median of 5 each) against 67 to 68 and 175 to 184 ms for 0.2.0. That is about
  6% slower on both, but not side by side: the 0.2.0 build is no longer on disk, and other
  programs were using 11 to 34% of the CPU during these runs. RAM with 20
  live tabs: 3,051 MB against 3,429 MB for 0.2.0 (live sites, so not credited to the sandbox).

## 0.2.0 - 2026-12-14

Developer preview with security fixes. Still not safe for real accounts or passwords: page
processes are not sandboxed, revoked certificates are not detected and nothing updates. The
README's "Security status" section has the measurements.

- Pages that fail to load now show an error page instead of a blank window: a refused
  certificate (expired, wrong host, self-signed, untrusted), outdated or weak encryption (TLS 1.0,
  RC4, DH-512), an unknown site or no answer. There is no way to continue past a refused
  certificate. On badssl.com, 8 of 8 refused pages now explain why, against 0 of 9 in 0.1.0.
- The status bar now shows the connection: "Secure (HTTPS)", "Not secure (HTTP)" or "Not loaded".
- Cookies are now stored encrypted: each value with AES-256-GCM, under a random key that
  Windows DPAPI ties to your account. A test cookie that 0.1.0 left in plain text on disk is
  no longer readable there, cookies saved by 0.1.0 are encrypted on the first start, and
  replaced or deleted cookies are wiped from the file. Costs 0.21 µs per cookie written and
  0.14 µs per cookie read. It does not protect against malware running as you.
- More exploit protections: Control Flow Guard in `crisp.exe` and all three WebKit processes, and
  Arbitrary Code Guard in the network process (13 of 16 protections on, up from 8; crisp-guard
  score 58, up from 50). No measurable slowdown on a local test page (JavaScript 68 ms against
  67, page building 175 ms against 184, median of 5 runs).
  WebKit's processes now also refuse legacy DLL injection points and DLLs from network shares
  or low-integrity files, and inherit only their IPC handle from `crisp.exe`.

## 0.1.0 - 2026-12-13

Developer preview. Not safe for real accounts or passwords yet: page processes are not
sandboxed, cookies are stored unencrypted, certificate errors show a blank page and nothing
updates. The README's "Security status" section has the measurements.

- Added crisp-shell, the browser window (`crisp.exe`): Win95-style toolbar, tabs, address bar
  and status bar around WebKit, with keyboard shortcuts, new-tab links and page alerts. The
  window appears in under 70 ms, and 20 tabs use 3,038 MB against 4,022 MB for the trial's
  WebKit.
- Added ad and tracker blocking to crisp-shell: filter lists (`--filters`, or `filters\*.txt`
  next to `crisp.exe`; `--no-block` turns it off) go through crisp-block into WebKit's content
  blocker, which our WebKit build now includes. With EasyList plus EasyPrivacy on 11 sites,
  pages made 60 connections against 742 without blocking and 104 in Brave, and theguardian.com
  used 285 MB instead of 517 MB. Rules compile in 3.7 seconds on first start and load in about
  20 ms after that.
- Added crisp-block v0, the ad and tracker filter engine: parses standard filter lists, blocks
  requests, hides page elements and exports WebKit content rules. On 50,000 synthetic rules it
  indexes in 20 ms and checks a request in 0.56 microseconds on average (p99 1.10).
- Added crisp-guard, the privacy and safety monitor behind the dashboard: scores a browser from
  0 to 100 on sandbox, exploit protections, memory, Google contact and idle traffic, from
  outside the browser and without sending any network traffic of its own.
- Added an idle test that starts a browser on a blank page and records every server it
  contacts by itself. crisp-guard itself uses about 17 ms of CPU per second and 2 MB of memory
  while watching.
- Added the engine trial harness and its results: site compatibility, RAM, idle traffic,
  sandbox and speed for WebKit, Servo and Brave.
- Licensed under MIT.
- Added a WebKit build script that builds the engine with Cairo instead of Google's Skia, with
  vcpkg usage reporting off. Five small WebKit fixes for this build are kept in `patches/webkit/`.
- Added a MiniBrowser smoke test that opens a page with a throwaway profile and screenshots it.
