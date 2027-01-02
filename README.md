# Crisp browser

A low-memory, zero-telemetry browser for Windows by Crisp Tech, with a built-in privacy
dashboard that shows how safe the browser really is, measured rather than claimed.

Crisp never contacts Google by itself, and it is not built on Chromium or Firefox. A few libraries inside
were written by Google and get replaced over time (see the roadmap). Status: early development. The engine
trial (below) found no engine that meets every goal yet; the first build uses WebKit (with Cairo instead of Skia), and the
dashboard shows its gaps in red until they are fixed.

## Security status (read before use)

**Do not sign in to real accounts with this release.** That includes the new saved passwords: try them
with test accounts. What has to happen before this warning goes is listed below the table. Do not enter passwords, bank or card
details, or anything you would not want another program on your PC to read. Use it for
public pages and test accounts only. This is a developer preview, measured on 2026-12-13 to
2026-12-16 (0.9.0, WebKit commit 7340174b9 with patches 0001 to 0017); the network and GPU
process rows and the crisp-guard score on 2026-12-17 to 2026-12-19 (patches 0001 to 0026);
revoked certificates, downloads, uploads, bookmarks and history on 2026-12-20 (patches 0027 to 0030).
All of these checks passed again on 2027-01-02 with WebKit commit 3e4efe55b (0.31.0):

| Check | Result | Brave, for comparison |
|---|---|---|
| Page processes sandboxed | **Yes, with gaps.** The page process runs in an AppContainer (Windows' app sandbox) with no capabilities, in a job that allows it no other processes. Of 7 things an exploited page might try, it is blocked from all 7 (5 in 0.3.0, 0 in 0.2.0): reading or writing your files, writing your registry, changing the browser's memory, taking its handles, starting programs and connecting to the network (`trial\probe-shell.ps1`). A page from the web cannot get local files through WebKit's network process either: that process serves `file:` addresses only to a page process the browser opened a local file in, only while that file is open, and only from its drive or network share (a test build that makes a web page skip its own checks read a local file before this fix and is refused after). Up to 0.23.3 the tab kept that access after you went on to another page; now it ends with the file (`trial\file-shell.ps1 -Part ask`, 8 of 8; 0.23.3 passed 7). **Gaps:** a local HTML file you open yourself can still read other files on its drive while it is open, as in other browsers. If the AppContainer cannot be used, the page process falls back to 0.3.0's Low integrity sandbox (5 of 7), and the status bar says so. | 4 of 6 (renderers at Untrusted integrity with a restricted token, which also blocks most file reads) |
| Other sites inside a page | **In a process of their own, with a gap.** Parts of a page that come from another site (ads, embedded players, sign-in boxes) no longer run in the page's process, so code that breaks out of WebKit there does not find the page's contents, or what you type into it, in its own memory. Such a frame can draw only itself. In a test build whose frame process sends pictures for the whole window, or draws itself into other frames by guessing their numbers, 0 of 80 looks at the window showed anything wrong; with the two defences taken out, 80 and at least 51 of 80 did (`trial\attack-shell.ps1`, `trial\frames-shell.ps1`). Such a process cannot get the page's data by asking for it either: in a test build it asks the network process for another site's cookies, stored data and private pages from a frame, a normal tab and a saved page, and gets none (`trial\cross-shell.ps1`, 37 of 37). In 0.23.3 a frame got the page's local storage, the names of its databases and its private pages, and any tab got those pages and the local storage of any site. **Gaps:** on real sites all frames of a tab that are not from the page's own site share one extra process. They are separated from the page, not from each other. When a frame is redirected back to the page's site, its process still sees the address. Since 0.23.2 each page process has an AppContainer of its own, so one that was taken over can no longer open another to change its memory or take its handles (`trial\apart-shell.ps1`, 5 of 5; 0.23.1 passed 1), or pass for another when it sends handles. | Every site in a process of its own |
| Network process sandboxed | **Yes, with gaps.** WebKit's network process, which fetches every page and keeps the cookie database, runs at Low integrity with a restricted token, in a job that allows it no other processes. Of the same 7 checks it is blocked from 6 (5 in 0.11.0 to 0.13.1, 0 before): reading or writing your files, writing your registry, changing the browser's memory, taking its handles and starting programs (`trial\probe-shell.ps1 -Process network`). The seventh, opening network connections, is its job. When you open a local file, the browser process opens it for the network process, after checking that the tab may read it. A file you pick for an upload is handed over the same way: a handle that can only read that one file, usable only for the page process it was picked for. A test build whose network process asked for files it should not get was given 2 of 32: the two requests for a file the open local page may read. **Gaps:** it can read folders that every account on the PC may read, which by default includes second drives such as D:. While a tab shows a local file, it can ask for other files on that file's drive. Other programs of yours that run at Low integrity can open the network process. If the restricted token cannot be used, it falls back to Low integrity (5 of 7). | Sandboxed |
| GPU process sandboxed | **Yes.** WebKit's GPU process, which draws every page from the drawing commands page processes send it, runs in its own AppContainer with no capabilities, in a job that allows it no other processes. It is blocked from all 7 checks (0 before; `trial\probe-shell.ps1 -Process gpu`). Its AppContainer is not the page process's, so a page process cannot open it either (its access list names only your account, administrators, the system and its own AppContainer). WebGL and the 2D canvas still draw and read back (`trial\gpu-shell.ps1`, 4 of 4). If the AppContainer cannot be used, it falls back to Low integrity. | Sandboxed |
| Exploit protections | 13 of 16 (8 in 0.1.0): DEP, ASLR and Control Flow Guard on in all 4 processes, Arbitrary Code Guard on in the network process. The WebKit processes also block legacy DLL injection points and DLLs from network shares or low-integrity files, and inherit only their IPC handle (`trial\security-shell.ps1`, `trial\mitigations-shell.ps1`). Arbitrary Code Guard cannot go on in the page process while it runs a JavaScript JIT. WebKit's third-party libraries (curl, LibreSSL, SQLite and others from vcpkg) are not built with Control Flow Guard yet. | 22 of 28 |
| crisp-guard score | 96 of 100 with a 5-minute idle test (sandbox 30/30, protections 16.25/20, idle traffic 20/20, Google contact 15/15, memory 15/15; `trial\results\guard-idle-crisp-blankpage.json`), against 86 in 0.11.0 (GPU process not sandboxed) and 76 in 0.9.0 (network process not sandboxed either). Without the idle test: 95, against 83 in 0.11.0, 70 in 0.9.0, 58 in 0.2.0 and 50 in 0.1.0. | 66 of 100 (idle traffic 0/20) |
| Broken HTTPS refused | 8 of 8 refused (expired, wrong host, self-signed, untrusted root, revoked, TLS 1.0, RC4, DH-512 on badssl.com; `trial\tls-shell.ps1`). | Yes |
| Error shown when HTTPS is refused | Yes: an error page names the site and the reason, with no way to continue past a refused certificate. 9 of 9 refused pages explained (the 8 above plus an unknown site), against 0 in 0.1.0. | Warning page |
| Revoked certificates | **Checked on this PC, with gaps.** Crisp carries a list of 8,364,380 revoked certificates and looks every site up in it, so nobody is told which sites you visit. revoked.badssl.com is refused, with no way past it (it loaded up to 0.14.0). Of 145 test sites that certificate companies keep with a revoked certificate, the list catches 121; it flags none of their 149 test sites with a good one. **Gaps:** certificates issued by Google (YouTube, Discord and Notion use them) are not covered, because Crisp never contacts Google, and the list is only as new as your last update: when we measured it on 2026-12-19, 9% of the entries were less than a week old. See "Revoked certificates" below. | Partly checked |
| Downloaded files | Never opened by Crisp. Each is marked as coming from the internet before its first byte arrives, so Windows can warn before running it (not on FAT or exFAT disks, which cannot hold the mark). Incomplete files are deleted. The network process can only write to the one file the browser process created for it (`trial\downloads-shell.ps1`, 29 of 29). A file from a site on the list of dangerous ones asks first. **Gap:** the files themselves are not checked against a list of known malware, beyond what your antivirus does. | Marked, and checked with Safe Browsing |
| PDF files | **Read inside the page's sandbox, and no program in a PDF ever runs.** The reader is WebAssembly with at most 1 GB of memory of its own; one that takes too long is stopped. 11 PDFs made to do harm (endless loops, huge pages and pictures, programs, damaged files) never kept the browser from answering for more than half a second, and none contacted anybody (`trial\pdf-shell.ps1 -Part harm`, 14 of 14). The code that reads the files, hayro, is young, and nobody outside has looked at how Crisp uses it. | Google's PDFium, in a sandboxed process |
| Uploaded files | Only the files you pick, never their folder. The browser process opens each one for reading and hands it to the network process, which still cannot open your files itself. A page cannot open the file window without a click, and a file that changed after you picked it is not sent (`trial\upload-shell.ps1`, 26 of 26; on 0.16.0 picked files never reached the page). | Picked files only |
| Bookmarks and history | Kept on this PC only, in a `Private` folder of the profile that the sandboxed network process can neither read nor write (`crisp-guard probe --dir`; it can in the rest of the profile). History is encrypted with Windows DPAPI for your account. Bookmarks are a plain HTML file, so other programs running as you can read them. The open tabs are kept there too, encrypted in the same way, so that they can come back after a crash or an update (`trial\session-shell.ps1`, 15 of 15); a normal end of Crisp deletes them unless you chose tabs at every start. Address bar suggestions come from history and bookmarks only: nothing you type is sent anywhere until you press Enter (`trial\library-shell.ps1`, 21 of 21; 3 of 21 on 0.16.0, all of them checks that pass when the feature is missing). | Kept on the PC; synced through Brave's servers if you turn Brave Sync on |
| Saved passwords | Kept on this PC only, in `Private\passwords.bin`, encrypted with Windows DPAPI for your account, sites and user names included; each password is encrypted once more by itself and opened only to be filled in, shown or compared. Offered only after you sign in, and only on HTTPS pages (and servers on this PC). Filled in only after you click, and only on the exact site it was saved for: same host name and port. The page's own scripts cannot see or reach the part of Crisp that fills the form. In 20 seconds of pressing "Fill in" while two sites kept replacing each other, the right one got its password and the other never did (`trial\passwords-shell.ps1`, 31 of 31). Since 0.24.0 Windows asks who is there before Crisp shows a password or exports them (`trial\import-shell.ps1`, 25 of 25). **Gaps:** as with cookies, other programs running as you can ask Windows to open the file; the question does not stop them. Someone at your unlocked PC can still have a password filled in on its site. The checks answer the question with a stand-in. Windows' real one was tried by hand once, on 2026-12-25, with a Windows password: Cancel, a wrong one, then the right one. A PIN has not been tried (this PC has none). A script a hostile page managed to run on the right site can read what you fill in there, as in other browsers. No one outside Crisp Tech has checked this code. | Encrypted; synced if you turn Brave Sync on |
| HTTP vs HTTPS indicator | Status bar: "Secure (HTTPS)", "Not secure (HTTP)" or "Not loaded". | Yes |
| Plain HTTP on HTTPS pages | **Blocked, or asked first.** Of 33 ways a page can ask for a part (scripts, styles, pictures, video, frames, sockets, workers and more) none got through over plain HTTP, whether asked for directly, through a redirect or from nested frames; pictures, video and sound are tried over HTTPS instead. Data that a page sends while you leave it, and requests a page waits for (synchronous XMLHttpRequest), no longer follow a redirect to plain HTTP (4 of 4 kinds did in 0.18.0). A form or a download that would go over plain HTTP asks first, with "Do not send" or "Do not save" chosen (0.18.0 never asked). `trial\mixed-shell.ps1`, 33 of 33. **Gap:** on a page that is not secure itself, a file that passes a plain site inside a frame, or from a link that says "download", is not asked about when a secure site delivers it. Nor is a form that puts what you typed into the address (a search, for example) when the secure site it went to sends you on to a plain one. | Not measured |
| Phishing and malware warnings | **On this PC, with gaps.** Crisp looks every page and frame up in a list of 867,757 dangerous names it carries, and shows a warning instead of opening one (`trial\sites-shell.ps1`, 42 of 42). It also notes when a site that is not among the million best-known asks for a password. Nobody is told which sites you visit. **Gaps:** phishing sites last hours to days, and the list is only as new as your last update. Of the sites CERT Polska reported in one day, that day's list had 96.8% and the list of the day before 0.9%; for the rest there is only the note. Pictures and scripts that a good page loads from a dangerous site are not checked. See "Dangerous sites" below. | Yes, with Safe Browsing, renewed all the time |
| Other sites' cookies | **Blocked.** What a page loads from another site (ads, trackers, embedded players) takes no cookies along and can set none, and a frame of another site does not see what that site stored when you visited it (`trial\cross-shell.ps1 -Part cookies`, 12 of 12; 0.23.3 let all of them through except cookies marked SameSite). The price: a few embedded sign-ins, comment boxes and players do not know you. Pages you go to yourself keep their cookies, and a frame that is sent back to the site of its page is signed in there. | Blocked |
| Cookies on disk | Encrypted: each value with AES-256-GCM, the key wrapped with Windows DPAPI for your account. A test cookie's value was in plain text on disk in 0.1.0 and is not now, and cookies saved by 0.1.0 are encrypted (and their old copies wiped) on the first start (`trial\cookie-shell.ps1`). Costs 0.21 µs per cookie written and 0.14 µs per cookie read (`trial\cookie-crypto-bench.ps1`). Like Brave's, this protects against copying the profile to another PC or account, not against malware running as you, which can ask Windows to unwrap the key. Cookie names and sites are not encrypted. | Encrypted |
| Deleting what sites stored | Yes, for all sites at once: cookies, site storage, databases, service workers and stored copies of pages. Checked in the page and by searching the profile's files, with a second page that never stopped writing (`trial\clear-shell.ps1`, 10 of 10; up to 0.24.0 the only way was to delete the profile folder by hand). Not for a single site or a time span. | Yes, also for one site or the last hour |
| Full screen | A page gets it only after a click or a key. Crisp says whose page it is in a window of its own that the page cannot cover or reach, and Esc ends it before the page sees the key (`trial\fullscreen-shell.ps1`, 18 of 18). | Similar |
| Security updates | **From 0.9.0, when you ask.** Crisp installs a signed update when you press "Check for updates" in the privacy dashboard (see "Updates" below; `trial\update-shell.ps1`, 17 of 17 on this PC). An old update file that is sent again is noticed from 0.23.4 on, with a limit (see "Updates"). 0.9.0 is the first version with the signing key built in and the first published release; 0.8.0 and older cannot update themselves. 0.9.1 is the first update a copy can receive. WebKit is a development snapshot, as are the bundled curl 8.23.0, LibreSSL, SQLite 3.53.4 and libxml2 2.15.4; filter lists update only with Crisp. | Automatic |
| Contact with Google | 0 connections (crisp-guard) | 0 in the same check |
| Connections when idle | 0 in 5 minutes (engine trial, our WebKit build) | 10 servers |

The warning at the top goes when all of these are true:

| Needed | Now |
|---|---|
| WebKit's security fixes reach you within 14 days, three WebKit updates in a row | Yes: 0.17.1, 0.23.3 and 0.25.2, each with a WebKit at most one day old |
| Crisp warns about known phishing and malware sites, without asking Google | Yes (0.22.0), with the gaps in the table |
| Parts that HTTPS pages load over plain HTTP are blocked or marked | Yes (0.19.0) |
| Passwords and cookies are encrypted on disk, and filling is tested against hostile pages | Yes (0.18.0) |
| Pages, the network process and the GPU process are sandboxed | Yes, with the gaps in the table |
| Someone outside Crisp Tech has looked for holes in the sandbox and the passwords | No. The [brief for a review](docs/security-review.md) is ready; [SECURITY.md](SECURITY.md) says how to report a hole privately |

Crisp's 96 beats Brave's 66 on idle traffic (0 servers against 10) and on the sandbox (30 of 30
against 20). The sandbox points count sandboxed processes, not what they can still do: Crisp's
page and GPU processes pass all 7 probe checks and its network process 6.
These are on the roadmap below (stages 3 and 5). Brave cells without a number are its
documented behaviour, not measured here.

## Running Crisp from the zip

`scripts\package.ps1` builds `dist\crisp-<version>-win64.zip` (about 9 seconds), with a
`.sha256` file next to it. Unpack it into a folder you own, such as your Downloads or
Documents folder, and run `crisp.exe` (tested there; an install under Program Files is not
tested yet). Nothing is installed: settings, bookmarks, history, cookies and site data
go to `%LOCALAPPDATA%\Crisp\Profile`. To remove Crisp, delete the unpacked folder and that
profile folder.

- Requirements: Windows 10 or 11, 64-bit (tested on Windows 11 Pro, build 26200). On "N"
  editions of Windows, video needs Microsoft's Media Feature Pack.
- The zip is not code-signed yet, so Windows SmartScreen may warn before the first start
  ("More info", then "Run anyway").
- Contents (0.31.0: 127 files, 120.5 MB zipped, 248.9 MB unpacked): `crisp.exe`,
  `crisp-guard.exe`, the WebKit files they need (found by reading each file's import table),
  the Visual C++ runtime DLLs, WebKit's page resources without the Web Inspector, the PDF viewer, EasyList
  and EasyPrivacy in `filters\` (when present in `third_party\filters`), the lists of revoked
  certificates (`crisp-revoked.bin`), dangerous sites (`crisp-dangerous.bin`) and well-known ones
  (`crisp-known.bin`), the names of YouTube's ad fields (`crisp-youtube.bin`), README, CHANGELOG,
  LICENSE, `THIRD-PARTY-NOTICES.txt` and every bundled licence in `licenses\`.
- The build writes its own folder into the WebKit binaries (debug symbol paths, assertion
  messages). The packaged copies have that folder rewritten to `C:\src\crisp-browser` with a
  path of the same length (4,480 places in 0.31.0), so the zip does not carry the builder's
  user name; the build folder itself is not changed.

Checked by `trial\package-shell.ps1` (9 of 9): the zip unpacks to a temporary folder outside
the repo and starts with PATH cut down to Windows' own folders; an HTTPS page loads and shows
"Secure (HTTPS)" (certificates come from Windows' store); the bundled lists block (116,936
rules); the page process runs in its AppContainer; of the DLLs the browser's processes
loaded, 156 came from the unpacked folder (the Visual C++ runtime included) and 220 to 270 from
Windows, none from the build; a local MP4 plays with its frames reaching the page; the profile
went to `%LOCALAPPDATA%\Crisp\Profile`; revoked.badssl.com is refused. Not yet checked on a second PC or in a fresh Windows
install: this one has the Visual C++ runtime installed, but the check shows the packaged copy
is the one loaded.

### Updates

Crisp never checks for updates by itself, so it still makes no connection you did not start.
The privacy dashboard shows the version and build date, and a "Check for updates" button. When
a build is 30 days old or more, the status bar says so (worked out from the build date, with no
network). Pressing the button:

1. Asks github.com for two small files from the latest release: `crisp-update.txt` (version,
   zip address, size, SHA-256, folder name) and `crisp-update.sig`, an ECDSA P-256 signature of
   it. The public key is built into `crisp.exe`; a file changed after signing, or signed with
   another key, is refused. Requests go through Windows' WinHTTP, TLS 1.2 or newer, no cookies.
2. If the version is newer, offers "Download and install". The zip goes into `.update` in the
   Crisp folder and must match the signed size and SHA-256. Every entry must sit inside the
   release's folder (no `..`, no backslashes), read from the zip's own directory, before
   Windows' `tar.exe` unpacks it.
3. Leaves the running copy's files alone until "Restart now", or until you close Crisp: WebKit
   starts new page processes (a new tab, a tab waking from sleep) from the files on disk, so
   they must stay the old version while the old browser runs. Then the old files move to
   `.old` and the new ones in; if a move fails, every move is undone and the old version stays.
   Filter lists you added to `filters\` stay. "Restart now" starts the new version with all
   your tabs (up to 0.24.0 only the one you were looking at); it waits for the old one to close, then deletes `.old`.

When Crisp is already the newest version, the same button then asks github.com for the newest lists
of revoked certificates, of dangerous sites and of YouTube's ad fields (`crisp-revoked.txt`, `crisp-dangerous.txt`,
`crisp-youtube.txt` and their `.sig`, signed with the same key) and offers those that are newer than yours. A list (26.8 MB,
3.7 MB and 78 bytes) must match its signed size and SHA-256, and Crisp uses it after a restart. An update never
replaces a newer list with an older one. The first two get a note in the status bar when they are 30 days old, like an
old build. The third stays good until YouTube changes the names.

A signature proves who made a file, not that it is the newest one. So `crisp-update.txt` says when it was signed, and
Crisp remembers the newest date it has seen for it and for each list. An older file is refused, and the dashboard says so. When
a file has no date, a date in the future, or was signed more than 30 days ago, Crisp says that it cannot confirm that
this is the newest version. **Limit:** someone who can answer for github.com and sends a file that is less than 30 days old, but not older
than the one Crisp saw last, is not noticed.

Checked by `trial\update-shell.ps1` (17 of 17, about 1 minute, on an unpacked zip with a
throwaway test key and a server on 127.0.0.1): the zip's crisp.exe carries the key in
`update-key.pub` and shows the button (not pressed); nothing is
requested before the button; a changed update file, a zip with one byte changed and a signed
zip with a `../` entry are all refused with the files unchanged; the real update (96.7 MB)
checks in 117 ms and downloads, checks and unpacks in 1.1 s without touching the running
copy's files; "Restart now" puts it in, keeps a user's filter list and starts the new version
in 0.5 s with the same three tabs, and it then removes the old files; a second update goes in when
Crisp is simply closed; older lists are not offered, a changed one is refused without keeping the
other from being checked, and newer ones go in and are used after the restart. A test against github.com itself
(`cargo test -p crisp-shell -- --ignored`, 1.9 s) fetches the published release's update file
over TLS, checks it with the key built into crisp.exe, and refuses it under another key.
The updater adds 88 KB to crisp.exe (557,568 bytes against 467,456 in 0.8.0). Start time,
memory and page speed are unchanged (0.8.0 and 0.9.0 run alternately on this PC: window on
screen 59 ms vs 58 ms, median of 5; JavaScript 70 to 72 ms vs 71 to 73 ms and DOM 185 to 190 ms
vs 192 to 193 ms, within run-to-run spread).

Not covered yet: Crisp under Program Files (updating there would need administrator rights),
and an update interrupted by a power cut halfway through the file moves (the next start does
not finish or undo it).

### Publishing a release (maintainers)

1. Once: `powershell -File scripts\update-key.ps1` creates the signing key in `keys\` (ignored
   by git, encrypted with DPAPI for your Windows account) and writes the public half to
   `crates\crisp-shell\update-key.pub`. Then `-Backup <file>` writes a copy protected by a
   passphrase (PBKDF2-SHA256, 600,000 rounds, AES-256 with HMAC-SHA256) to a USB stick or other
   drive away from this PC (the script checks the drive is ready before asking for it). A
   lost key means existing copies can never update again; `-Restore <file>` puts a backup back.
2. `python scripts\revoked-list.py fetch` (about 450 MB, 30 minutes), then `build`, for a fresh list
   of revoked certificates; `python scripts\site-lists.py fetch` (about 16 MB) and `build` for a fresh
   list of dangerous sites (`fetch known` also renews the well-known ones, about 80 MB); `cargo build
   --release`; then `powershell -File scripts\package.ps1`, which refuses either list when it is
   older than 7 days.
3. `powershell -File scripts\sign-update.ps1` writes `crisp-update.txt` and `crisp-update.sig`
   next to the zip, after checking the signature against `update-key.pub`.
4. Upload the zip and both files to the GitHub release for the tag, published as the latest
   release (Crisp asks for `releases/latest/download/`, which skips pre-releases).
5. Between releases, renew the lists: `fetch` and `build` as above, then
   `powershell -File scripts\sign-update.ps1 -RevokedList third_party\revoked\crisp-revoked.bin`, and
   upload `crisp-revoked.txt`, `crisp-revoked.sig` and `crisp-revoked.bin` to the release
   `revoked-list`, marked as a pre-release so that it never becomes the latest one. The same with
   `-DangerousList third_party\sites\crisp-dangerous.bin` for `crisp-dangerous.txt`, `.sig` and `.bin`
   in the release `dangerous-sites`. New phishing sites are missing from an old list, so this one
   gains most from being renewed often.
   When YouTube renames its ad fields, change the names in `scripts\youtube-fields.py`, run it, and do the same with
   `-YouTubeList data\crisp-youtube.bin` for `crisp-youtube.txt`, `.sig` and `.bin` in the release `youtube-ads`.

### Revoked certificates

When a certificate's key is stolen or a certificate was issued by mistake, its company revokes it,
but a browser only notices if it looks. Asking the company about each site would tell it which sites
you visit. Crisp looks in a list on your PC instead (`crisp-revoked.bin`, next to `crisp.exe`).

- `scripts\revoked-list.py` builds it from the lists that certificate companies publish, found
  through the Common CA Database (ccadb.org). Each list's signature is checked against the company's
  certificate. On 2026-12-28: 22,169 lists used, 11 of them as fetched for the list before, because their server did
  not answer; 3 were missing and 3 had a signature that does not match; the 8,877 lists on Google's servers were left out.
- It holds 8,364,380 certificates in 26.8 MB, as short fingerprints. The price of that size is a
  false alarm for about 1 in 17 million good certificates. It flags none of the 149 test sites
  with a good certificate and none of the 28 HTTPS hosts of the site list.
- A site whose own certificate is on the list is refused for any reason the company gave. If the
  certificate of the company that issued it was revoked, the site is refused only when that
  company's key was stolen: a replaced one says nothing about the sites below it.
- The check runs in the sandboxed network process, for every HTTPS connection: pages, pictures,
  scripts and background requests. One lookup takes 2.3 µs. Memory, page loads and script speed show
  no difference from 0.14.0 (network process 254 to 256 MB on both).
- Not covered: certificates issued by Google, certificates revoked after the list was made, and 25 of
  the 146 revoked test sites, some of them because the company's own public list does not name them.
  The answers some sites attach themselves (OCSP stapling) are not used: of 25 missed test sites
  asked for 0.15.0, 8 sent one, and all 8 said "good".
- A missing or damaged list does not stop Crisp; nothing then counts as revoked, and the privacy
  dashboard says "No list of revoked certificates".

Checked by `trial\revoked-shell.ps1` (8 of 8): revoked.badssl.com loads with a list that does not
name it and is refused with the real one, also when another page requests it; ordinary sites load; a
made-up list that names example.com blocks it; and an issuer marked as stolen blocks its site while
one marked as replaced does not.

### Dangerous sites

Other browsers ask a service about the sites you visit, or fetch parts of its list all day. Crisp looks
in two lists on your PC, next to `crisp.exe`. `scripts\site-lists.py` builds both and describes the
format: the start of each name's SHA-256 hash.

- `crisp-dangerous.bin` (3.7 MB): 867,757 names from HaGeZi's Threat Intelligence Feeds of 2026-12-28, which
  gathers many public lists of phishing, malware and scams. A name covers everything below it. Crisp
  looks up every address that a tab or a frame is about to open, redirects included, before it asks
  the site for the page, and shows a warning page instead. The buttons are in the bar at the bottom of the
  window, where a page cannot copy or cover them, and take no click in their first half second.
  "Open it anyway" holds until you close Crisp.
- `crisp-known.bin` (6.3 MB): the Majestic Million of 2026-12-23, the million sites most others link to. When
  a page of another site shows a password box, a bar says "Crisp does not know" the site and asks whether it
  is the one you mean. "I know it" is remembered in the profile (`Private\known-sites.txt`). Hosts where
  anyone can get a site (github.io, weebly.com and others on the Public Suffix List) do not vouch
  for the sites on them.
- When you type a password on a site that Crisp does not know, it is compared, on your PC, with the ones
  saved for other sites. If it is one of them, the bar names the site it belongs to. The form is not held back.

How well this works, measured by comparing names only (no listed site was opened): the first two rows on 2026-12-23 with
the list of that day, the last two on 2026-12-28 with the list Crisp carries now.

| | On the list of dangerous sites | Not well known, so a note at the password box |
|---|---|---|
| 4,500 phishing sites CERT Polska listed in the last 7 days | 95.5%, once they had been reported | 99.3% |
| 8,275 sites on ScamSniffer's list that HaGeZi's does not have | 0 | 99.3% |
| 8,275 ordinary, mostly lesser-known sites (named in EasyList) | 0.2% (14) | 28.8% |
| 39 sites of our own tests | 0 | 0 |

- Fresh lists matter: of 561 sites CERT Polska added within a day, HaGeZi's list (its medium size) of the same day had
  96.8%, the one a day older 0.9%.
- The two lists cost no memory worth naming: they stay on the disk, and a lookup reads a few dozen
  bytes for each part of the name. Both together take about 50 µs per address in a build without
  optimizations.
- A few of the dangerous names are whole services where anyone can get a site, such as glitch.me and repl.co. All
  sites there get the warning.
- Without the first list, the privacy dashboard says "no list of dangerous sites". Without the second there
  are no notes.

## Layout

| Path | What it is |
|---|---|
| `crates/crisp-guard` | The privacy and safety monitor behind the dashboard. Built. |
| `crates/crisp-shell` | The browser window: classic Win32 toolbar, tabs, address bar and status bar around WebKit, the RAM cap that puts least-used tabs to sleep (`src/sleep.rs`) the privacy dashboard (`src/dashboard.rs`, settings in `src/settings.rs`) updates on request (`src/update.rs`), downloads (`src/downloads.rs`), the right-click menu (`src/menu.rs`) the list of revoked certificates (`src/revoked.rs`) the lists of dangerous and well-known sites (`src/sites.rs`) and the names of YouTube's ad fields (`src/youtube.rs`). v0 works; see below. |
| `crates/crisp-pdf` | The PDF viewer: a reader in Rust that is compiled to WebAssembly and runs inside the page's sandbox (`src/`), and the page around it (`viewer/`). It stands on [hayro](https://github.com/LaurenzV/hayro) by Laurenz Stampfl and is the only crate here with outside code; it is not part of `crisp.exe`. |
| `crates/crisp-engine` | The single plug-in point for the page engine (planned). |
| `crates/crisp-block` | Ad and tracker blocking: network, cosmetic and scriptlet filtering from standard filter lists, measured against Brave. crisp-shell blocks requests and hides elements with it; scriptlets are not wired in yet. |
| `scripts/` | `build-webkit.ps1` (builds WebKit from source), `build-pdf.ps1` (builds the PDF viewer and puts it next to the engine; `package.ps1` runs it, and `pdf-licences.py` for its licences), `package.ps1` (builds the zip), `update-key.ps1` and `sign-update.ps1` (the update signing key and signed release files), `revoked-list.py` (builds the list of revoked certificates; needs Python with `cryptography` and `numpy`), `site-lists.py` (builds the lists of dangerous and well-known sites; needs the WebKit build), `youtube-fields.py` (writes the names of YouTube's ad fields), `trim-link-cache.py` (deletes what the linker's cache no longer needs; every WebKit build runs it). |
| `data/` | `crisp-youtube.bin`, the names of YouTube's ad fields. |
| `trial/` | The engine trial harness, rerun on every build as proof. |
| `docs/` | `security-review.md` (the brief for someone who wants to look for holes in Crisp) and measurements in `perf/`. |
| `SECURITY.md` | How to report a security problem privately. |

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
target\release\crisp-guard.exe probe --pid <page process PID> [--browser <PID>] [--dir FOLDER] [--json report.json]
target\release\crisp-guard.exe --help
```

`probe` tests what a sandboxed process can really do, instead of reading its token. It starts a
copy of crisp-guard with that process's access token (inside the process's own job where Windows
allows it; a restricted token is rebuilt with the same restrictions, because Windows refuses to
start a program with a copy of another process's) and tries 7 things an exploited page might: write and read a file in a folder of
yours (one it creates in your Temp folder), write to your registry (HKCU), open the browser
process to change its memory or take its handles, start a program, and connect to 127.0.0.1.
Then it runs the same checks with its own token for comparison. The test folder, registry key
and listener are crisp-guard's own and are removed afterwards; no existing file is touched. `--dir`
runs the two file checks in a folder you name instead, such as the profile's `Private` folder; only
the two test files made there are removed.

### Requirements

- Windows, 64-bit. Tested on Windows 11 Pro (build 26200); older builds are not yet tested.
- Rust 1.85 or newer (2024 edition) to build.

## crisp-block

The ad and tracker filter engine, written from scratch with no dependencies (no Brave code).
It parses Adblock Plus and uBlock Origin syntax, decides whether a request is blocked, looks
up element hiding selectors and exports both kinds of rules as WebKit content rule lists, one for
requests and one for what to hide, which crisp-shell uses (see crisp-shell below).

- Network rules: substrings, `|` and `||` anchors, `^`, `*`, exceptions (`@@`), and the options
  `$script`, `image`, `stylesheet`, `xmlhttprequest`, `subdocument`, `font`, `media`,
  `websocket`, `ping`, `other`, `document` (each with `~`), `third-party`/`first-party`,
  `domain=`, `match-case` and `important`. A rule with an unknown option is skipped and counted.
- Cosmetic rules (`##`, `#@#`) with their sites and exceptions, and the pages where hiding must stay off (`$generichide`,
  `$elemhide`, `$document`). Rules that only test attributes, such as more than 200 about where a link goes, are exported as a few
  that ask for shared beginnings first, so that a link is not compared with each of them. They hide the same: 3,987 of 15,480 made-up
  elements, the same ones with the merged rules as with the list's own, in Crisp and in Brave. Scriptlets (`##+js(...)`) are
  parsed and stored but not run.
- Matching uses a token index, so a check only tests the few rules that share a token with
  the URL.

Run `cargo test -p crisp-block` (33 tests) and the benchmark with
`cargo test -p crisp-block --release bench -- --ignored --nocapture`. Measured on 50,000
synthetic rules and 100,000 synthetic requests: parse and index 20 ms, average check
0.56 microseconds, p99 1.10 microseconds. On the real EasyList plus EasyPrivacy of
2026-12-31 (146,068 lines): all rules parsed in 65 ms, 116,936 network rules exported to WebKit in 92 ms (13.8 MB of JSON, 0 skipped,
under WebKit's 150,000-rule limit) and 24,524 hiding rules in 24 ms (3.3 MB, 2 skipped); 3,158 rules are of kinds crisp-block does
not support yet.

Known limits: regex rules (`/.../` with metacharacters) are counted as unsupported; the
third-party test uses a simple last-two-labels domain heuristic with a short built-in list of
suffixes such as `co.uk` and `github.io`, not the full Public Suffix List; procedural cosmetic
filters (`:has-text`, `#?#`) are unsupported; the WebKit export cannot express rules that mix
included and excluded domains, or a hiding rule with an exception for only a part of its site.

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

`crisp [URL] [--profile DIR] [--filters FILE]... [--no-block] [--ram-cap MB] [--revoked-list FILE] [--dangerous-sites FILE] [--known-sites FILE] [--youtube-fields FILE] [--no-site-isolation]`

- `URL`: a web address or search words, the same as the address bar.
- `--profile DIR`: where settings, bookmarks, history, cookies, cache and site data are kept. Default
  `%LOCALAPPDATA%\Crisp\Profile`.
- `--filters FILE`: a filter list (Adblock Plus or uBlock Origin syntax) for ad and tracker
  blocking. Repeat it for more lists. Default: every `*.txt` file in the `filters\` folder next
  to `crisp.exe`.
- `--no-block`: turn ad and tracker blocking off, also in YouTube's videos, everywhere and for this run. For one site, use the Menu.
- `--ram-cap MB`: memory for the whole browser, all its processes together, for this run
  (default: the cap set in the privacy dashboard, or 1000). `--ram-cap 0` keeps every tab
  awake. It does not change the saved setting.
- `--revoked-list FILE`: the list of revoked certificates to use. Default: `crisp-revoked.bin` next to
  `crisp.exe`. A build from source has none until you run `scripts\revoked-list.py` and copy it there.
- `--dangerous-sites FILE`, `--known-sites FILE`: the lists of dangerous and of well-known sites to use.
  Default: `crisp-dangerous.bin` and `crisp-known.bin` next to `crisp.exe`. A build from source has none
  until you run `scripts\site-lists.py` and copy them there.
- `--youtube-fields FILE`: the names of the fields in which YouTube lists a video's ads. Default: `crisp-youtube.bin`
  next to `crisp.exe`; a build from source finds it in `data\` and needs a copy there.
- `--no-site-isolation`: run frames from other sites in the process of the page around them, as up to 0.22.0. Saves
  memory, and gives up the protection described under "Security status".
- WebKit2.dll is found through the `CRISP_WEBKIT_BIN` folder, next to `crisp.exe`, or in this
  repo's `third_party\WebKit\WebKitBuild\Release\bin`.

What works: tabs (New Tab, Close Tab, click a tab, middle-click to close), links that open a
new tab, Back, Forward, Reload and Stop, the address bar (a web address gets `https://`; other
text searches DuckDuckGo), page alerts and confirm boxes, page titles in tabs and the window,
load progress in the status bar, the connection in the status bar ("Secure (HTTPS)", "Not
secure (HTTP)" or "Not loaded"), an error page when a page cannot load (refused certificate,
weak encryption, unknown site, no answer, a dropped connection, a port browsers do not open; there is no way past a
refused certificate), a light and a dark theme, and
per-monitor DPI scaling. Background tabs are taken out of WebKit's "in window" state.

Ad and tracker blocking: crisp-block turns the filter lists into two WebKit content rule lists, one that stops requests
and one that hides what is left on the page: ad boxes, sponsored blocks and the empty space around them. WebKit compiles them
once and keeps them in the profile (`ContentRules`); later starts reuse them until a list changes. Tabs wait for the rules before
loading, so no page is fetched unfiltered, and the status bar shows how many rules are active. If a page looks broken, take the tick
off "Block ads on this site" in the Menu: the page loads again without any blocking, its frames too, and Crisp remembers the site (in
`Private\ads-allowed.txt`) until you set the tick again. Warnings about dangerous sites stay on. Hiding rules for a single site go by
the address of the tab, so they do not reach into a frame that has rules under its own name.

Ads inside YouTube's videos: Crisp renames the fields in which YouTube lists a video's ads before the page sees them, so the player
finds none (patch 0062). The price is a wait. When YouTube offers an ad and it is not watched, its server holds the video back, mostly for
5 to 6 seconds and for 18 at most in our tests. No choice of fields changed that, and neither did the trick other blockers have used (a
request that claims to be for an inline player: YouTube then refused to play the video, 4 of 4). The switch above turns this off for YouTube too.
Not covered: ads sewn into the video itself (none in 32 videos here), ads between Shorts, and signed-in accounts, which were not tested;
YouTube may show those a message about ad blockers.

Tab sleeping: every 5 seconds the browser adds up the memory of all its processes (private
working set, the figure Task Manager shows). Over the RAM cap, the background tabs used least
recently go to sleep until the total is back under it: the tab's history is kept, its page and
page process close. Selecting a sleeping tab starts a new page process and loads the page it
showed, back at its scroll position, with Back and Forward as before. The page reloads from
the network or cache, so anything it held only in memory (a half-typed comment, a running
timer) starts over. Never put to sleep: the shown tab, tabs left less than 10 seconds ago
(so switching back and forth does not reload pages), tabs playing sound, tabs still waiting
to load, and a pop-up together with the tab that opened it while both are open (sign-in
pop-ups need both). The status bar shows "N tabs asleep".

Privacy dashboard (the Privacy button or Ctrl+Shift+D): a separate classic window with what
crisp-guard measures about this browser right now, read every 2 seconds on a worker thread
while the window is open and not at all while it is closed.

- The safety score, with each part, its points and what was measured. A part that cannot be
  measured while browsing (traffic the browser makes by itself, which needs 5 minutes with no
  page open) is marked "Not measured" and left out of the score instead of guessed.
- Every browser process: what it does (browser window, pages, network, graphics), its memory,
  whether it is sandboxed and which exploit protections Windows reports for it.
- The connections open right now, per server and port, with names from this computer's DNS
  cache when it has them, and Google-owned servers flagged.
- Gaps are shown in red: score parts below full points, child processes that are not
  sandboxed, connections to Google-owned servers.
- The RAM cap: type a size in MB (0 keeps every tab awake) and press Apply or Enter. It takes
  effect at once and is saved in the profile (`Private\settings.txt`), so the next start uses it.
- The version and build date, the dates of the lists of revoked certificates and dangerous sites, and "Check for updates" (see "Updates" above). Nothing is asked
  of any server until you press it.

The dashboard reads Windows' own records (process tokens, memory counters, the TCP table, the
DNS cache). It sends nothing anywhere and reads no page content. Enter applies the cap and Esc
closes the window.

Look: Crisp draws its own title bar, with minimize, maximize and close buttons in the Win95 style.
Dragging it, double-clicking it and resizing at the edges are left to Windows, so they work as in
other programs. Menu, then Theme, has three choices: Match Windows (the default: dark when Windows is
set to dark for apps), Light and Dark. Dark covers every Crisp window, box, menu and scroll bar, and
Crisp's own pages. Web pages are told about it too, so a site that has a dark version shows it; a site
without one stays as it is. Changing the theme needs no restart or reload. Windows' own file windows
are not Crisp's to colour. Crisp's text follows Windows' "Text size" setting. With a Windows
contrast theme Crisp uses that theme's colours (built, but not tested yet).

A new tab shows your bookmarks (up to 24) and the pages you opened last (up to 12). The page is made on
your PC from those two files and loads nothing from anywhere. With history turned off it shows
bookmarks only.

Keyboard: Tab goes through a page's links and fields, then the toolbar buttons and the address bar, and
back to the page; Shift+Tab goes the other way. F10 or Alt+M opens the Menu. In Crisp's other windows,
Alt and an underlined letter goes to that button or field.

Full screen: a video or page that asks for it after a click gets the whole screen, and F11 gives it to any page. Esc or F11 ends it. A page
that fills the screen could draw a browser of its own, so Crisp says at the top whose page it is, in a window that the page cannot
reach ("example.com is full screen. Press Esc to leave."). The note goes after five seconds and comes back when the mouse goes to the top
of the screen. Esc works even when the page wants to keep the key. Full screen also ends when Crisp has something to say or
ask, and when another tab, page or window opens.

Tabs that come back: Ctrl+Shift+T (or "Reopen closed tab" in the Menu) brings back the last 10 tabs you closed, with Back and
Forward. "Restart now" after an update brings back all tabs. After a crash Crisp asks first: "Open the 5 tabs from last time?". It never
does that by itself, so a page that crashes Crisp cannot do it again and again. "Open the tabs from last time at every start" in
the Menu is off at first. The tabs are kept in the `Private` folder, encrypted for your Windows account, and load only when you
choose them. Back and Forward do not survive a restart. With history turned off nothing is written, except for the moment
of an update's restart.

Delete browsing data (Ctrl+Shift+Del, or in the Menu): cookies and site data (you will be signed out everywhere), stored copies of pages
and pictures, and, if you tick it, history and closed tabs. It goes for all sites and cannot be undone. Every page is closed
first and the one you see is loaded again, because an open page could write its data straight back; text you typed there is lost. Crisp
says "Deleted" only after it has looked whether something is left. Bookmarks, saved passwords, settings and downloaded files stay.
There is no "last hour" and no single site yet.

Keys: Ctrl+T new tab, Ctrl+W or Ctrl+F4 close tab, Ctrl+Shift+T reopen closed tab, Ctrl+Tab and Ctrl+Shift+Tab switch tabs, F11 full screen,
Ctrl+L, Alt+D or F6 address bar, Enter go, Esc undo typing, F5 or Ctrl+R reload,
Alt+Left and Alt+Right back and forward, Ctrl+Shift+L fill in the saved password, Ctrl+F find, F3 and Shift+F3 (or Ctrl+G and
Ctrl+Shift+G) next and previous match, Ctrl and plus, minus or the mouse wheel zoom, Ctrl+0
actual size, Ctrl+D bookmark this page, Ctrl+Shift+O bookmarks, Ctrl+H history, Ctrl+J
downloads, Ctrl+P print, Ctrl+S save the page, Ctrl+Shift+D privacy dashboard, Ctrl+Shift+Del delete browsing data. The Menu button lists most of them.

Forms and files without encryption: when a secure (HTTPS) page is about to send what you typed over plain HTTP,
or a file comes over plain HTTP, Crisp asks first. "Do not send" and "Do not save" are chosen, so Enter is the
safe answer. Servers on this PC (localhost) are not asked about.

Downloads: a link to a file, or "Save link as..." and "Save picture as..." in the right-click
menu, asks where to save and starts in the folder used last (Windows' Downloads folder at
first). Nothing is opened afterwards. The Downloads window (Ctrl+J) shows progress, stops a
download, and shows a finished one in its folder. "Save without asking" there sends files you
click straight to the last folder, adding a number when the name is taken. Even then Crisp asks
about a file a page starts by itself, and about a second file within 2 seconds of the first.
While a file is incomplete it is called `<name>.crisp-part`; it is deleted when the download fails,
is stopped, or the browser closes (it asks first). Downloads cannot be resumed, and the list is
forgotten when Crisp closes. The choice and the folder are kept in `Private\settings.txt` in the
profile.

Printing: Ctrl+P (or "Print..." in the Menu and the right-click menu) opens Windows' classic print window, with the
printer, its settings, the pages and the number of copies. A small box shows the progress and can cancel. Pages
that print by themselves (`window.print()`) open the same window, when their tab is the one you see. "Save as
PDF..." in the Menu makes a PDF on A4, or Letter where that is usual, with real text you can search and links that
work. Margins are half an inch unless the page sets its own; background colours are left out unless the page
insists on them, as in other browsers. The page always prints as in the light theme. Not yet: a preview, headers
and footers, printing only the selection, and a page's wish for landscape paper (choose it in the print window).

Saving a page: Ctrl+S (or "Save page as...") offers three kinds of file. "Web page, one file" (.mhtml) keeps the page
as it looks now with its pictures, styles, fonts and frames; "HTML only" is the file the site sent; and PDF. A page that
is only a picture or a text is saved as it came. Saving asks the site for nothing, because Crisp writes what it has
loaded already; parts that were not loaded, video and sound are left out. A site that uses Ctrl+S or Ctrl+P itself, such as an
online editor, gets the key first.

Opening a saved page (.mhtml), from Crisp or another browser: it is only something to look at. No scripts run in it, it
is not treated as the site it says it is from (no cookies, no passwords), and nothing in it is loaded from the
internet until you click a link. Anyone can write such a file and put any address in it, so one that comes from a
website is downloaded instead of shown.

PDF files open in the tab: links to them, files on your PC, and PDFs inside a page. The bar at the top has the page number, zoom, "Fit width",
"Rotate" and "Download". Ctrl+plus, Ctrl+minus and Ctrl+0 zoom, Ctrl+F searches all pages, and text can be selected and copied. Ctrl+S and
"Download" save the file exactly as the site sent it. Ctrl+P prints the PDF's own pages. A protected PDF asks for its password, which goes nowhere
but to the reader in that tab. Links work and go through the same checks as any other link. Programs inside a PDF never run, and a PDF contacts
nobody by itself. A site that sends a PDF as a download still gets a download. Not yet: filling in forms (filled-in ones are
shown), signing, notes, and showing a PDF before all of it has arrived. PDFs that name a font without bringing it get the closest one Windows has.

Bookmarks: Ctrl+D (or "Bookmark this page..." in the Menu) asks for a name and a folder: pick one you
have, type a new one (`Shops / Shoes` for a folder in a folder) or leave it empty. On a page you bookmarked already it changes that bookmark.
The Bookmarks window (Ctrl+Shift+O) searches, opens, changes and deletes them. "Import..." reads the
bookmarks file another browser exports (in Brave: Bookmark manager, then Export bookmarks), keeps its
folders, leaves out `javascript:` links and skips bookmarks you already have. "Export..." writes the
same format.

History: the History window (Ctrl+H) lists the pages you opened, newest first, to search, open or
delete. It keeps 90 days and at most 10,000 pages. A page that changes its own address while you use
it (a map you drag) leaves one entry. "Clear history..." deletes it and forgets the tabs you closed; cookies and site data stay, so you
stay signed in. Untick "Keep history on this PC" and no page is kept.

Passwords: after you sign in to a site, a bar at the bottom offers to save the password. You can correct
the user name there first. "Never for this site" stops the question for that site; "Not now" asks again next
time. If you do nothing, the bar goes with the first page you open after a minute. When you come back to
the site's sign-in form, the bar offers to fill it in: click "Fill in" or press Ctrl+Shift+L. With several
logins a menu asks which. Nothing is filled in or sent by itself. After you change a password, the bar offers
to replace the saved one. The Passwords window (Menu, then Passwords) searches, shows, changes and deletes
them, and lists the sites you said never to ask about; deleting such a line makes Crisp ask again.

Before Crisp shows a password, Windows asks who is there: your Windows password, or a PIN where the PC has one. Crisp does not keep
what you type; Windows checks it. If your account has no password, leave the field empty and press OK. After a yes, more passwords can be shown for a minute
while the Passwords window is open. Untick "Ask Windows who is there before showing a password" to turn this off (it asks one last time). This is for someone else
at your unlocked PC. It does not stop a program that runs as you, and "Fill in" works without the question.

Import and export: "Import..." in the Passwords window reads the passwords file (CSV) that other browsers and password managers write. In Brave, Chrome
and Edge it is in the password settings, in Firefox in the menu of its Passwords page. Bitwarden's and KeePassXC's CSV files work too. Crisp finds the
columns by their names in the first line. It leaves out logins for apps, for sites without encryption (http) and lines without a password, and says how
many. Notes and one-time codes stay in the file. When Crisp has a login already with another password, it asks once for all of them which to keep; "Keep mine" is
chosen. Such a file can be read by everyone who gets hold of it, so Crisp offers to delete it afterwards. "Export..." writes the same kind of file,
after Windows has asked who is there.

If you move to a new PC or Windows account, the saved passwords do not come along by themselves: export them first, import them there, and delete the file.
What it does not do yet:

- Sign-in forms inside a frame from another address, or built from closed-off page components (archive.org).
- User names typed on one page and the password on the next: the bar leaves the name for you to fill in.
- Sign-in windows that close themselves at once take the offer to save with them.
- Windows' own sign-in boxes (HTTP authentication), passkeys and one-time codes.

Tried on the sign-in pages of 14 real sites with made-up logins and nothing sent (`trial\passwords-sites.ps1`,
2026-12-21): name and password were filled in on 12. archive.org is the case above, and Wikipedia showed a check
for robots instead of its form.

Address bar: while you type, up to 8 pages from your history and bookmarks that contain every word
are listed under it, bookmarks first, then pages you open often or lately. Up and Down pick one, Enter
opens it, Esc closes the list. Nothing you type leaves the PC until you press Enter.

Uploads: a "Choose file" button opens Windows' file window, titled with the site that asks and set to
the file types it asks for. The page gets only the files you pick. A button for whole folders acts as
a button for files, because folder uploads are not supported yet. Dropping files onto a page is not
tested yet.

A page's messages and questions (JavaScript `alert()`, `confirm()` and `prompt()`) come in a box titled
with the site, so a page cannot pass its message off as Crisp's. A text question has the page's
suggested answer filled in. Cancel gives the page nothing, as in other browsers.

Find in page marks every match and counts up to 1,000. Upper and lower case are treated alike.

The right-click menu only has entries Crisp knows. Nothing in it contacts a search engine, and
a web page's links to files on your PC can be copied but not opened.

Video and sound: files Windows' Media Foundation can read (MP4 with H.264 and AAC, WebM with
VP9 or VP8 and Opus, for example) play inside the page sandbox, decoded on the graphics card
when it can. VP9, AV1 and HEVC use the free or paid decoders Windows installs from the
Microsoft Store when they are present (most Windows 10 and 11 PCs have VP9). YouTube and
other sites that stream through Media Source Extensions play H.264 video with AAC sound
(fragmented MP4, decoded by the processor inside the page sandbox). A page with a 1080p video draws 61 times per second in
full screen, and also when the video is scaled down in the window while other programs keep the PC busy (0.25.0 then: 29). Not yet for video: VP9,
AV1 and Opus through Media Source (YouTube offers H.264 instead), and playback speeds other than
1x with sound (they play silently).

Games and web apps that make their own sound (Web Audio) work since 0.30.0. Such sound starts only after you click or type on the page;
until then the page is told that its sound is suspended, which is when sites show "click to turn on sound". It leaves the page 30 ms before
the sound card gets it. Sound files can be WAV, MP3, AAC (MP4), FLAC, Ogg and WebM with Opus or Vorbis, and the silence that encoders add
at both ends is cut off, so looped music has no gap (for WebM only at the beginning). A page cannot hear a video from another site unless
that site allows it. Every page sees the same sound card, 48,000 Hz and 2 channels, whatever yours is, and a typical test that trackers
use gives the same answer on two kinds of processor. Not there: microphone, recording, and choosing the device the sound plays on.

Not yet: folder uploads, scriptlets (small scripts of a filter list), and an idle traffic test
started from the dashboard (run `crisp-guard idle` for now).

Measured (one run each; `trial\smoke-shell.ps1`, `trial\tabs-shell.ps1`, `trial\ram-shell.ps1`,
`trial\sleep-shell.ps1`):

- Window on screen 48 to 67 ms after launch (3 runs). Showing the window before starting
  WebKit took this from 585 ms.
- Scripted test: 6 of 6 checks pass (local page, alert box, link to a new tab, close tab, New
  Tab plus address bar, switching tabs).
- Tab sleeping (`trial\sleep-shell.ps1`, 20 runs, 20 of 20 with all 5 checks passing): a
  background tab with two history entries, scrolled to 2,000 px, sleeps 12.8 to 13.1 s after
  it leaves the screen (10 s minimum plus the next 5-second check) and its page process ends;
  a background tab playing sound stays awake through 3 more checks; selecting the sleeping tab
  brings back the page with both history entries and the scroll position in 59 to 295 ms
  (median 122 ms) on a local page. With the sound rule taken out, the sound check fails, so it
  does test the rule. Before WebKit patch 0017 the scroll position was lost in 4 of 21 runs.
- Privacy dashboard (`trial\dashboard-shell.ps1`, 6 of 6 checks): the Privacy button opens it;
  its score and process count match crisp-guard run from outside on the same browser (70 and
  70, 4 and 4 processes); a cap of 500 MB set there shows at once and is saved; Esc closes it
  and the button opens it again; after a restart the saved cap is used, and `--ram-cap 700`
  wins for that run without changing the saved one. A reading takes 10 to 31 ms on its own
  thread. With the dashboard open on a blank page, crisp.exe uses 500 to 656 ms of CPU per
  minute (62 ms with it never opened) and 0.4 MB more memory (5.9 MB instead of 5.5 MB). Start
  time and memory with it closed are unchanged (window on screen 60 ms vs 56 ms, crisp.exe
  5.5 MB vs 5.4 MB, median of 5 starts each); crisp.exe grew from 357 KB to 464 KB.
- Speedometer 3.1 (higher is better): 0.27.0 scores **1.03 times** as high as 0.26.0 on a calm PC and 1.1 times on a busy one, and Brave
  1.09 times as high as 0.27.0 on a calm PC, always both browsers at the same moment (2026-12-31). The first text in a font shows 3 to 6
  times as fast: [docs/perf/0.27.0-speed.md](docs/perf/0.27.0-speed.md). 0.26.0 scored 1.31 times as high as 0.25.2:
  [docs/perf/0.26.0-speed.md](docs/perf/0.26.0-speed.md). On a calm PC 0.20.0 scored 20.0, 0.19.0 13.0 and Brave 32.4 (2026-12-22):
  [docs/perf/0.20.0-speed.md](docs/perf/0.20.0-speed.md).
- CPU with one page open (`trial\cpu-shell.ps1`, 60 s per page after 15 s to settle): a blank
  page 62 ms per minute (all in crisp.exe), a static local page 140 ms plus 31 ms in the page
  process (both on 2026-12-16), and a Wikipedia article 7.1 s across all processes in 0.20.0 (crisp.exe 1.4 s, page
  process 4.4 s, GPU process 1.2 s), against 8.5 and 9.8 s in two runs of 0.19.0 on the same evening and 35.8 s in 0.9.0. Most of what is left is drawing the
  article's pulsing dot; with the window minimized it costs close to nothing.
- YouTube (a 60 s run of Big Buck Bunny at 854x480, 30 frames per second, volume 0.001): 60.7 s
  of video played in 60.6 s, 0 frames dropped, 20.8 s of CPU per minute across all processes
  (page process 14.3 s, GPU process 4.2 s, crisp.exe 2.1 s), 1,747 MB private memory across all
  processes (page process 976 MB). Before patch 0023 the same run cost 216.4 s per minute. No
  Brave number: on 2026-12-17 YouTube answered "Something went wrong" to Brave driven by the
  trial's Playwright, so the comparison would need a hand-run Brave.
- The trial's site list (`node run-compat.js crisp` in `trial`, 30 sites, screenshots graded by
  eye as in the engine trial): 28 of 29, three more than the trial's WebKit (25; Brave 29 of 29;
  PayPal left out because it blocks every automated browser). Reading 10 of 11, sign-in pages 6
  of 6, video 5 of 5, web apps 7 of 7. The VP9 WebM file failed until WebKit patch 0021 and the
  two YouTube pages until 0022 (no Media Source Extensions); all three now play. What fails:
  eBay, which served its
  error page on 7 of 9 visits (its real page in the run of 2026-12-19, but one visit does not
  make it reliable, so it still counts as failed) even with the Windows 10 user agent below (it also refused Brave's own user agent twice that day; the
  likeliest remaining cause is that WebKit's network code connects like curl, not like a
  browser, which bot filters look for). Discourse showed a "Checking your browser" screen once
  and loaded on the next try. Crisp also blocks the ads Brave showed on MDN.
- Variable web fonts draw at the weight the page asks for (WebKit patch 0020). MDN's Inter
  measured 811.2 px wide at every weight from 100 to 900 and drew hairline-thin everywhere; now
  720.0 to 857.8 px with optical sizing, against Brave's 716.8 to 855.9 (within 0.5% at each of
  4 weights).
- The user agent says Windows NT 10.0 instead of 6.2 (Windows 8): crisp.exe now has a manifest
  saying it supports Windows 10 and 11, as every other browser does. In Brave, eBay refused
  all 3 visits with Crisp's old "Windows NT 6.2" user agent and served all 4 with "Windows NT
  10.0".
- The memory check runs only when some tab could sleep: an idle browser with one tab used
  31 ms of CPU per minute with the cap on (78 to 125 ms with it off; the difference is noise),
  against 266 ms per minute before that rule.
- RAM on the trial's 20 pages (opened one at a time, each shown for 6 s), against the trial's
  WebKit and Brave:

| | Crisp, 1000 MB cap (default) | Crisp, every tab awake | Trial WebKit | Brave |
|---|---|---|---|---|
| Blank | 41 MB | 41 MB | 40 MB | 87 MB |
| 1 tab | 119 MB | 119 MB | 141 MB | 166 MB |
| 5 tabs | 901 MB (4 page processes) | 964 MB | 1,144 MB | 719 MB |
| 10 tabs | 943 MB (7) | 1,398 MB | 1,995 MB | 1,289 MB |
| 20 tabs | **687 MB** (4) | 3,019 MB | 4,022 MB | 2,647 MB |
| 20 opened, 17 closed | 441 MB | 618 MB | 417 MB | 689 MB |

With the default cap, 20 open tabs take 687 MB, under the 1 GB goal and about a quarter of
Brave's 2,647 MB at the same step. The cap holds for the whole browser: the 5-tab and 10-tab
readings sit just under 1000 MB because tabs sleep only once the total goes over. With every
tab awake, Brave used less memory at 5, 10 and 20 tabs. Both Crisp columns were measured on
2026-12-15 with 0.6.0 on an idle machine (`trial\ram-shell.ps1` and `trial\ram-shell.ps1 -RamCap 0`);
an earlier pair the same day, before the 10-second rule, gave 685 and 2,894 MB at 20 tabs. 0.5.1
with every tab awake measured 41, 118, 997, 1,422, 3,076 and 640 MB the same day (0.5.0: 41,
122, 1,093, 1,572, 3,229 and 662 MB; 0.4.0 on 2026-12-14: 41, 115, 916, 1,399, 3,113 and
652 MB, with page videos failing to load; 0.2.0, the last version where they loaded: 41, 136,
1,097, 1,527, 3,429 and 633 MB), the trial WebKit and Brave on 2026-12-12. The live sites change
from run to run by more than the gap between versions, so no change is credited to or blamed on
the sandbox (the two awake runs differ by 125 MB at 20 tabs). Tab sleeping is well outside that
noise: 687 against 3,019 MB at 20 tabs. Control Flow Guard costs about 2.5 MB at a blank start and nothing
measurable with tabs: in a same-day run with it forced off, 20 tabs took 3,507 MB against
3,429 MB with it on.

Since 0.23.0 frames from other sites have a process of their own, which takes memory: on 2026-12-24 the same 20 pages took 3,187 MB with every
tab awake, against 2,998 with `--no-site-isolation`, and one page 218 MB against 144. With the default cap 20 tabs took 677 and 865 MB in
two runs, under the 1,000 MB limit; which tabs sleep at that moment decides.
Speed, processor time and frame rate are in `docs/perf/0.23.0-site-isolation.md`.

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
run), so treat these as one sample, not a final result.

Ads left on the page, on the same 11 sites (2026-12-31, all three browsers at the same moment, `trial\run-ads.ps1`). Counted are
elements that EasyList would hide and that take up space, on the first screen and after scrolling:

| Site | Crisp 0.27.0 | Crisp 0.28.0 | Brave (Shields default) |
|---|---|---|---|
| theguardian.com | 11 | 0 | 0 |
| npr.org | 10 | 0 | 0 |
| bbc.com | 4 | 0 | 0 |
| developer.mozilla.org | 1 | 0 | 0 |
| The other 7 | 0 | 0 | 0 |

EasyList is the list Crisp uses, so the count favours Crisp. The pictures were looked at too: no article, picture or menu is missing. The
only text that went is npr.org's "Sponsor Message" and "Become an NPR sponsor".

Ads in YouTube's videos (2027-01-01, both versions at the same moment, signed out, 2 rounds with 8 well-known videos and a recommended one after
each, 20 seconds per video, `trial\run-youtube.ps1`):

| | Crisp 0.28.0 | Crisp 0.29.0 |
|---|---|---|
| Videos where an ad played | 4 of 32, each still running after 18 seconds | 0 of 32 |
| Answers that still list ads | 27 of 32 | 0 of 32 |
| Time until the video itself runs, typical (median) | 1.6 s | 5.8 s |
| The longest | not within 20 s (the 4 with an ad) | 17.8 s |
| Average, with 20 s for the 4 that had not started | 4.0 s | 6.8 s |
| Robot checks, messages about ad blockers | 0 | 0 |

So nobody has to watch an ad any more, but most videos start about 4 seconds later. YouTube stops offering ads for a while after one has been
watched; Crisp never watches one, so it is offered one nearly every time.

- The first start compiles the rules in 3.7 seconds (0.27.0: 3.1) while tabs wait; later starts reuse them and are ready in 37 ms
  (0.27.0: 33 ms, 6 runs each). The compiled lists take 52.6 MB in the profile (0.27.0: 43.5).
- Hiding costs no speed in Speedometer 3.1 (1.00 times the score of 0.27.0) and none on a saved Wikipedia article, and 10% (about 4 ms) on a
  page made to be the worst case: [docs/perf/0.28.0-hiding.md](docs/perf/0.28.0-hiding.md).
- Memory on theguardian.com after 20 seconds: 285 MB with blocking against 517 and 586 MB
  without (2 runs each).
- `trial\block-shell.ps1` checks blocking on a local page: a script matched by the list is
  blocked, one that is not still loads, and both load with `--no-block`.
- `trial\youtube-shell.ps1` checks the renaming of YouTube's ad fields on this PC, without YouTube (26 checks, about 30 seconds): names cut
  in two at every place, packed answers, service workers, another site with the same names, which must stay as it is, the switch, and damaged lists.
- `trial\hide-shell.ps1` checks hiding on made-up sites (18 checks): rules for every site and for one, exceptions, pages where hiding must
  stay off, frames, shadow trees, elements that arrive or change later, and the switch for one site, also after a restart.

Security checks (the results feed the "Security status" table above):

- Run any of the shell tests with `powershell -File trial\quiet.ps1 -Script trial\<name>.ps1` to keep them
  off your screen: they run on a separate desktop that is never shown, at low priority, with a
  CPU limit (15% unless you pass `-Cpu`; `-Cpus 4-11` picks the logical processors, and
  `-NormalPriority` helps when other programs are busy: at low priority the checks then fail for want of processor time). They are muted through
  Windows' volume mixer, which remembers that for the copy tested. `clipboard-shell.ps1` still uses your clipboard.
- `trial\check-all.ps1` runs all of these that way (58 runs in four lanes side by side, about 11
  minutes), then the speed test, and lists what failed.
- `trial\file-shell.ps1`: opens local pages from a folder only your account may open (script,
  picture, style sheet, a 5 MB script, odd file names, video), a missing file, a folder, and a
  page from a web server that tries to load a local file.
- `trial\downloads-shell.ps1`: downloads from a local server (29 checks, about 80 seconds): hostile
  names, a connection cut off, a refused certificate, downloads a page starts by itself, the Save As
  dialog (also with 40 MB on the way while it is open), stopping, closing the tab or the browser, and the network process dying. Files only go to a
  temporary folder.
- `trial\frames-shell.ps1 -Part draw|change`: pages with frames from other sites (13 and 9 checks, about a minute each):
  one process per site, every frame in its place at its size, clicks, typing and the wheel inside frames, nothing stale
  while pages and window sizes change, 150 frames that come and go, and drawing again after the GPU process was ended twice.
- `trial\apart-shell.ps1`: whether the process of one page can get at the process of another (5 checks, about 20 seconds).
  `-Part hello|handles -To browser|others` needs an engine built with the test hooks below: a page process then lies about which process it is.
- `trial\attack-shell.ps1` and `trial\frames-shell.ps1 -Dpi 120|144` need an engine built with test hooks
  (`python trial\engine-hooks.py on`, build, test, `off`, build again). The first plays a frame that was taken over and tries to draw over the page
  and over other frames; the second draws for a screen at 125% or 150%. `trial\loss-shell.ps1 -Folder <folder>` needs it too: the GPU process
  ends itself at an exact tile, painting or picture, twice in a row, and the page has to come back whole (24 points used, about 4 seconds each). One of about 170 pages
  stayed empty in the tests for 0.25.0; it could not be repeated in 168 more, and the cause is not known.
  Never ship an engine with the hooks in it.
- `trial\drop-shell.ps1`: what Crisp says when a connection fails (10 checks, about 10 seconds): a local server hangs up
  in four ways and refuses or offers outdated encryption in four others.
- `trial\net-shell.ps1`: everything a local server sends reaches the page, whole and in order (12 checks,
  about 6 seconds): 300 small files at once, three of 20 MB, packed answers, answers in pieces, without a
  length, cut off, or stopped by the page.
- `trial\page-shell.ps1`: zoom, find in page and what the right-click menu offers (20 checks, about
  30 seconds). `-Exe` runs either script on another build.
- `trial\upload-shell.ps1`: uploads and the box for a page's questions (26 checks, about 25 seconds):
  two files read and sent in every way a page can, an empty file, the file types a page asks for, a
  form, Cancel, a file changed after it was picked, and a page that tries to open the file window
  without a click. Files only come from a temporary folder.
- `trial\fullscreen-shell.ps1`: full screen for pages, videos, frames of other sites and F11, what ends it, and that the window comes back
  as it was (18 checks, about 30 seconds in two halves side by side).
- `trial\session-shell.ps1`: closed tabs, the question after a crash, every start when that is chosen, and history turned off (15 checks,
  about 30 seconds in three parts side by side). The restart after an update is in `trial\update-shell.ps1`.
- `trial\clear-shell.ps1`: a page stores something of every kind, and after "Delete browsing data" neither the page nor a search of the
  profile's files finds any of it, though another page never stops writing (10 checks, about 35 seconds).
- `trial\library-shell.ps1`: bookmarks, history and address bar suggestions (21 checks, about 15
  seconds), with a made-up bookmarks file to import, and whether the network process can open the
  private folder.
- `trial\mixed-shell.ps1`: what an HTTPS page gets when it asks for parts over plain HTTP, and the questions
  before a form or a download goes over it (33 checks, about 40 seconds in two halves side by side). It plays
  made-up sites through a proxy on this PC, which needs the test build (`cargo build --release -p crisp-shell
  --features automation --target-dir target\automation`). Releases have no such switch.
- `trial\print-shell.ps1`: printing and "Save as PDF" (20 checks, about 45 seconds): text, links, pictures and margins in the
  PDF, the same pages as a printer gets them (no small square of
  a page may be empty in one and filled in the other), a page that prints itself, a tab that is redrawn while it
  prints, the dark theme, and the print window.
  It prints to Windows' "Microsoft Print to PDF" into a file, never to a real printer, and needs the same test build.
- `trial\pdf-shell.ps1`: PDF files in a tab (54 checks in three parts, `-Part view`, `paper` and `harm`): zoom, turning, words, find, links, passwords,
  saving, PDFs inside a page, 100 and 500 pages, printing into a file, and 11 files made to do harm. It makes all its PDFs itself and needs the same test build.
- `trial\save-shell.ps1`: saving pages and opening saved ones (21 checks, about 55 seconds): the saved file must look the
  same pixel for pixel and ask the site for nothing, a file written the way Chromium browsers write them must be complete, and a file made to do harm must not run a script or
  contact anyone, though the same page as a plain HTML file sends 17 kinds of requests.
- `trial\passwords-shell.ps1`: saving, filling, replacing, showing and deleting passwords (31 checks, about
  85 seconds), with made-up logins and local pages. Some of those pages try to get a password they should not:
  another port, a frame, a sandboxed page, a page without encryption, one that replaces the functions a
  script needs, one that sends its form by itself, and two sites that keep replacing each other. It searches every file of the profile for the
  passwords it typed. It turns off Windows' question before a password is shown. `trial\passwords-sites.ps1` fills made-up logins into 14 real sign-in pages (1 minute;
  needs the `automation` build).
- `trial\import-shell.ps1`: importing and exporting passwords, and the question before one is shown (25 checks, about 40 seconds), with
  made-up logins and files: other and damaged files, what is left out, a login that is there already, deleting the file and when not to, every answer to
  the question, and a second profile that takes the exported file and fills one in. Windows' real question wants your own password, so the
  script never opens it: the test build takes the answer from a file. Releases have no such switch, and the script checks that.
- `trial\sites-shell.ps1`: the warning in place of dangerous sites and the note at the password box (42 checks,
  about a minute in two halves side by side): 11 ways to get to a dangerous site, none of which may send it a request, the way
  back and the way on, frames, a file, a reused password, three ways for a page to try out passwords, and what is remembered. The sites and lists are made up, and it
  needs the test build.
- `trial\theme-shell.ps1`: the title bar, the light and dark themes, the new tab page and the keyboard
  (25 checks, about 45 seconds). It counts bright pixels in each window in both themes, looks for a
  white flash when a dark tab opens, and repeats the toolbar at 150% text size.
- `trial\revoked-shell.ps1`: revoked certificates, on revoked.badssl.com and with lists made for the
  test (about 90 seconds); see "Revoked certificates" above.
- `trial\tls-shell.ps1`: broken HTTPS on badssl.com, one launch per case (about 3 minutes);
  checks that each refusal shows an error page and reads the connection label.
- `trial\cross-shell.ps1`: two made-up sites on this PC. `-Part cookies` (about 7 seconds) counts the cookies that pictures,
  scripts, frames and requests to another site take along. `-Part page`, `frame` and `saved` play a page process that was taken over
  and asks for the other site's data; `-Part own` is the site itself, which must get everything (20 to 45 seconds each). These four
  need an engine with the test hooks (`trial\engine-hooks.py`).
- `trial\guards-shell.ps1`: Crisp opens no port for a remote inspector, even when `WEBKIT_INSPECTOR_SERVER` asks for one (0.23.3 opened
  it), and with the hooks and `-Fallback`, the status bar says when a sandbox is weaker than usual (about 10 seconds).
- `trial\cookie-shell.ps1`: sets a random cookie on a local page, searches the cookie files
  for it in plain text, then restarts and reads it back. `trial\cookie-crypto-bench.ps1`
  times the encryption.
- `trial\security-shell.ps1` (crisp-guard score) and `trial\mitigations-shell.ps1` (the
  exploit mitigations Windows reports for each process).
- `trial\probe-shell.ps1`: runs `crisp-guard probe` on the page process of a local page
  (about 15 seconds) and writes `trial\results\probe-shell.json`. `-Process network` or `-Process gpu`
  probes WebKit's network or GPU process instead and writes
  `trial\results\probe-shell-network.json` or `probe-shell-gpu.json`.
- `trial\gpu-shell.ps1`: a local page draws with WebGL and the 2D canvas (fill, text, an image)
  and reads the pixels back, all drawn by WebKit's GPU process (4 checks, about 20 seconds;
  `-Exe` runs another build for a before number).
- `trial\clipboard-shell.ps1`: copies from one text box with Ctrl+C and pastes into another
  with Ctrl+V (about 15 seconds). It uses the Windows clipboard: your clipboard text is saved
  first and put back at the end, and it does not run if the clipboard holds anything else.
- `trial\video-shell.ps1`: plays two MP4 files from a local page and reports how far each got,
  draws two local test clips (`trial\media\colors.mp4` and `colors.webm`, H.264 and VP9: red
  for 2 seconds, then blue) to a canvas at 1 and 3 seconds and after seeking back from the end,
  reports `canPlayType` for VP9 + Opus, H.266 and WebM without codecs, and saves a screenshot to
  `trial\results\video-shell.png` (about 20 seconds). A fifth video plays the same colours
  through Media Source: the page fetches fragmented MP4 (`colors-v.mp4`, H.264 with B-frames,
  and `colors-a.mp4`, AAC), appends it in 4 KB pieces and starts it with `play()`; the same
  frames are checked, and `MediaSource.isTypeSupported` must say yes for H.264 and AAC and no
  for H.266.
- `trial\scaled-video-shell.ps1`: plays a 1080p video in a 1200 pixel wide box and in its own size, and compares the processor time of
  the drawing process: scaling may take at most 1.4 times as long, and the page has to go on drawing (3 checks, about 25 seconds;
  0.25.0 takes 2.0 times as long and passes 2).
- `trial\fonts-shell.ps1`: variable web fonts, with two fonts that come with Windows 11: each weight, width and optical size has to be measured
  and drawn as asked, and bold and italic are made up only when the font has none (11 checks, about 5 seconds).
- `trial\text-shell.ps1`: letter pairs, ligatures, small capitals, accents, Arabic, Hebrew and symbol fonts, a font for every one of 13
  signs, that line breaks in a page look like spaces, and how long a page's first special sign takes (13 checks, about 5 seconds;
  0.26.0 passes 8).
- `trial\audio-shell.ps1`: plays the test clip's 440 Hz tone at volume 0.001 (about -78 dB, not
  audible) and reads Windows' per-application audio meter: the sound must reach the browser
  process at the volume the page set, and the page process must have no audio session (about
  20 seconds). `-Clip colors.webm` plays the same tone in Opus; `-Clip mse` plays it through
  Media Source, from `trial\media\colors-v.mp4` and `colors-a.mp4` appended by the page; `-Clip many`
  opens and closes ten muted videos next to the tone, which must stay as quiet as it is.
- `trial\webaudio-shell.ps1`: sound that pages make themselves (31 checks, about 60 seconds; 0.29.0 passes 2): a tone, a spectrum and an
  echo against calculated values, seven kinds of sound files, 420 damaged ones, sound from a place in space, the page's own sound code,
  nothing before the first click, videos through Web Audio, and that a page hears nothing of another site's video. What comes out is read
  from Windows' volume mixer. `-Part quiet`: what a page costs that opened the sound and plays nothing (under 1% of one core).
  `-Part sound` needs the test hooks: it records what goes to the sound card, counts the gaps and measures the delay.
- `node trial\run-webaudio-tests.js`: the official Web Audio tests of all browser makers. They are not in this repository; the script
  says where they belong. Result: `trial\results\webaudio-tests.json`.
- `trial\timer-shell.ps1`: whether timers and messages in a page arrive on time, and whether a page that keeps
  changing stays at about 60 frames per second and goes on drawing after a window it opened was closed (11 checks, about 40 seconds;
  0.19.0 passes 3 of the first 10).
- `trial\speedometer.ps1`: Speedometer 3.1 from browserbench.org in Crisp or Brave, with the time spent in scripts
  and after them (about 40 seconds). Needs the `automation` build. See [docs/perf/0.20.0-speed.md](docs/perf/0.20.0-speed.md).
- `trial\speed-shell.ps1`: a local JavaScript and page-building workload, median of 5 runs
  (about 1 minute), to check that a protection does not slow pages down.
- `trial\rare-speed.ps1`: times 20 things that few pages use, such as XSLT, formulas and signing (about 20 seconds), to check that
  tuning the engine for common pages does not slow down the rest. Needs the `automation` build.
- `trial\cpu-shell.ps1`: CPU use per minute with a blank page, a static local page and a
  Wikipedia article open, for crisp.exe (and its busiest thread) and each WebKit process
  (about 4 minutes). `-Label` names the run in `trial\results\cpu-shell.json`.
- `trial\repaint-shell.ps1`: animates boxes with transforms for 2 seconds, stops them and
  checks the window matches, pixel for pixel, a page where nothing moved, so repaints leave no
  stale pieces behind (about 1 minute; a 1 px self-check must be seen). Writes
  `trial\results\repaint-shell.json`.
- `trial\blur-shell.ps1`: a video loops over a blurred backdrop (as on YouTube's watch page)
  next to three other blurred boxes (one whose child changes, one in normal page flow); all turn from yellow to cyan after 3 seconds and the window is
  captured before and after, so a blurred result kept too long shows up as yellow pixels. Then
  it measures CPU per process while the video plays (about 30 seconds; `-Exe` runs another
  build, such as the 0.9.2 zip, for a before number). Screenshot in `trial\results\blur-shell.png`.
- `node run-compat.js crisp` (in `trial`, about 12 minutes, or 2 with `--lanes 4`): the trial's 30 sites in Crisp, with a
  throwaway profile and the filter lists the zip ships. It drives a test build with a control
  port: `cargo build --release -p crisp-shell --features automation --target-dir target\automation`.
  The port listens on 127.0.0.1 only when `CRISP_AUTOMATION_PORT` is set, and loads pages and
  runs scripts for the test; release builds and the zip do not contain it.
- `trial\package-shell.ps1`: unpacks the newest zip in `dist\` to a temporary folder and runs
  it from there (about 1.5 minutes); see "Running Crisp from the zip". Writes
  `trial\results\package-shell.json`.
- `trial\update-shell.ps1`: updates an unpacked zip to a test "99.0.0" build from a local
  server with a throwaway key, after checking that the shipped crisp.exe carries the real key
  and that changed or escaping updates are refused, and renews the lists of revoked certificates and dangerous sites
  (about 1 minute); see "Updates". Writes `trial\results\update-shell.json`.
- `trial\dashboard-shell.ps1`: opens the privacy dashboard on a page, compares it with
  crisp-guard, sets and saves the RAM cap, restarts twice and measures the CPU cost of the
  readings (about 2 minutes). Writes `trial\results\dashboard-shell.json` and a screenshot of
  the dashboard window only.
- `trial\sleep-shell.ps1`: tab sleeping with `--ram-cap 1`, so every background tab is over the
  cap: a scrolled page with two history entries must sleep, a tab playing an inaudible tone
  must stay awake, and the sleeping tab must come back with its history and scroll position
  (about 40 seconds). `trial\ram-shell.ps1 -RamCap 0` measures with every tab awake.

## Building WebKit

The browser engine is WebKit's Windows port, built from source with Cairo (an independent
graphics library) instead of Google's Skia. Our fixes to WebKit live in `patches/webkit/` and are
applied automatically. They also turn on WebKit's content rule lists (off by default on Windows),
which crisp-block uses for network blocking, encrypt stored cookie values (0009), and start
WebKit's processes with Windows exploit mitigations and only the handles they need (0010).
0011 builds WebKit with Control Flow Guard in clang's "check" mode: the default "dispatch" mode
sends calls that use the SysV convention (WebKit's JIT code on Windows) to the wrong address.
0012 reserves the JIT's 1 GB of address space as no-access until it is used, so Control Flow
Guard does not spend 16 MB per process marking all of it as valid call targets.
0013 sandboxes the page process: it starts at Low integrity in a job that allows no further
processes. WebKit's Windows IPC used to let each process pull handles out of the other, which a
Low integrity process cannot do and which trusted whatever process ID a message claimed. Handles
now travel beside each message: the sender pushes them into the receiver when it can, and
otherwise the receiver pulls them, but only from a sandboxed sender or the process that
launched it. The fix also corrects pipe creation checks that tested for null instead of
`INVALID_HANDLE_VALUE`.
0014 moves the page process into an AppContainer, Windows' app sandbox, with no capabilities:
it can then open only files and keys that allow all AppContainers, and has no network access.
The AppContainer is made from its name (since 0046 one per page process) without registering
anything in your Windows account. WebKit's pipes are now unnamed, so an AppContainer can create
them and no other program can find or open them. On its first start the browser gives all
AppContainers read access to WebKit's program folder, as Windows does for Program Files; if it
cannot (for example a folder it may not change), the page process falls back to the Low
integrity sandbox from 0013. WebKit lets a local page load files only from its own drive, and
on Windows checked that by opening both files, which an AppContainer may not do: 0014 compares
the drives named in the paths when the files cannot be opened.
0016 closes a gap the page sandbox left: WebKit's network process loaded any local file a page
process asked for, so a page that took over its own process could read your files through it.
On macOS WebKit hands out sandbox extensions for this; Windows has none. Now, when the browser
itself opens a local file in a tab, that tab's page process may read files on the same drive
or network share, which is what WebKit lets a local page load anyway, and the network process
refuses every other `file:` load and redirect. A page from the web gets no local files at all,
and keeps none after a local page in the same tab, because a website gets a new page process.
0017 saves a page's scroll position into its history when its tab leaves the screen. WebKit
saved it only about a second after the page was scrolled, and only for scrolls that repainted
the page, so a page that scrolled itself while loading (or jumped to an `#anchor`) kept 0 in
its history and woke from tab sleeping at the top (4 of 21 test runs before, 0 of 20 after).
0018 copies only the changed rows of the page to the window with one GDI call instead of
going through cairo: 10% to 19% fewer processor cycles in crisp.exe when the whole window
repaints on every frame.
0019 fixes a WebKit bug that made small animations repaint the whole page. When a box's
overflow is updated without a full layout (a transform animating inside it, for example),
WebKit computed the box's new repaint area while the box's own offset was still applied, so
the offset counted twice, the old and new areas never matched, and the whole box was repainted
twice. A 20 px spinning square repainted the page body on every frame (934,920 pixels, now 784)
and Wikipedia's pulsing dot cost 35.8 s of CPU per minute (now 8.6 s).
0020 makes variable web fonts (one file with a weight axis, such as MDN's Inter) draw at the
weight the page asks for. The Windows port handed web fonts to GDI, which only knows a font's
default instance, so every weight drew and measured as the default (Inter's is Thin). Now
DirectWrite builds the face from the font's bytes with the weight, width, slope and optical
size the page asks for (clamped as WebKit's Skia port does), the GPU process gets those axis
values with the font so it draws the same instance, and text is laid out with that instance's
glyph widths instead of the ones Uniscribe read from GDI (0057 replaced Uniscribe later).
0015 makes video and sound work in that sandbox. WebKit's Windows media player let Media
Foundation download files itself and play through Direct3D 9 and the audio device, none of
which an AppContainer allows. A new player reads files through WebKit's loader (so the network
process downloads them), decodes with Media Foundation's Source Reader on Direct3D 11 (or the
processor), and paints the frames itself. The sound goes through shared memory to the browser
process, which plays it with WASAPI; the frames the device has played are the playback clock.
The browser process keeps its own counts and checks the ones the page writes, so a compromised
page cannot make it read outside the shared buffer.
0021 lets the page sandbox use the decoders Windows installs from the Store: VP9 and VP8 (so
WebM video plays), AV1, HEVC, MPEG-2, and Vorbis and Theora from Web Media Extensions. They are
registered per user through their app packages, which Media Foundation does not look at from
an AppContainer (it listed 0 VP9 decoders there, 1 outside), so a VP9 WebM failed with "format
not supported". The page process now reads those Microsoft packages' manifests, loads the
decoder from the package folder (readable by AppContainers) and registers it for its own
process only, so the decoding still happens inside the sandbox. The same patch makes
`canPlayType` answer from the decoders the machine has: it said "probably" for any codec in a
known container, H.266 included, which made sites pick formats Crisp could not play. Without
codecs it now says "maybe", as the standard asks.
0022 adds Media Source Extensions, which WebKit's Windows port did not have, so YouTube said
"Your browser can't play this video". Crisp reads the fragmented MP4 the page appends (its own
parser, checked against ffprobe on every sample of the test clips), decodes H.264 and AAC with
Media Foundation's decoders on one thread per track inside the page sandbox, converts frames
to the window's format itself, and plays the sound through the browser process as 0015 does;
the sound's played frames are the clock. It also builds WebKit's own Media Source code on
Windows for the first time (three loops used a type Windows compilers do not have) and makes
`navigator.mediaCapabilities` answer from the same decoder checks as `canPlayType` (it said
"not supported" for everything).
0023 keeps the result of a blur (or another filter that moves pixels) between paints. Without
GPU compositing, anything that repaints over a blurred element made WebKit paint and blur that
element again, even when nothing in it had changed: YouTube's player sits on a blurred copy of
the thumbnail, which was blurred 30 times a second while a video played (216.4 s of CPU per
minute, now 20.8 s). The saved result is used only when no repaint reached the blurred element
and its size, position and filter are the same; anything else paints and blurs it again. Since the
WebKit of 2026-12-20 a filtered element reports its own repaints to its parent only, so every repaint
now marks the filtered layers it passes on the way up (without this, a positioned blurred box kept its
old colour).

0024 sandboxes WebKit's network process: it starts at Low integrity in a job that allows no
further processes, so it cannot write your files or registry, open the browser process or
start programs (probe: 5 of 7 blocked, 0 before). Crisp labels its profile folder Low so the
network process can still keep cookies, cache and site storage there. Three things a Low
integrity process may not do needed a way around: Windows lets it open the user's trusted root
certificates only read-only, while curl opened them for writing (every HTTPS site failed), so
WebKit now reads them itself, picking the same certificates curl did, and hands them to curl;
it cannot open the page process, which runs in an app sandbox, so the browser process opens
each page process and gives the network process that handle when it connects the two; and the
network process now takes handles only out of page processes given to it that way, and
accepts handles placed in it only from the browser process.

0025 sandboxes WebKit's GPU process, which draws every page: it starts in its own AppContainer
(not the page process's, so neither can open the other) with no capabilities, in a job that
allows no further processes (probe: 7 of 7 blocked, 0 before). It gets handles to page
processes from the browser process, as the network process does since 0024, and follows the
same handle rules.

0026 stops the network process reading your files. It now starts with a restricted token: Windows
checks every access a second time as if the process were only an ID of its own, Users, Everyone
and RESTRICTED, so files that only your account may open are refused (probe: 6 of 7 blocked, 5
before). Crisp opens WebKit's program folder and the profile folder to that ID. The token's
default access list names the ID too; without that the process could not open what it creates
itself, and DNS and DPAPI failed. Two jobs moved to the browser process. It opens local files for
`file:` pages, only under a path it let that tab read itself and only for reading. And it makes
the cookie key, because a restricted process can unlock a DPAPI key but not make one. Cookies
that no longer match the key are now removed one by one, whoever made the key. If the token
could not read WebKit's programs, the network process falls back to Low integrity.

0027 refuses revoked certificates. After a certificate has passed every other check, the network
process looks it up in the file named by `CRISP_REVOKED_LIST` (set by crisp.exe, mapped read-only,
read with bounds checks because a damaged file must not become a way in: 200,000 damaged files never
made it read outside the file). The error is reported apart from other certificate errors, so WebKit
does not ask whether to continue.

0028 makes downloads work with the sandboxed network process, which cannot create files. Once the
browser has chosen and created the file, the network process asks for it without naming a path
(`DownloadProxy::OpenDestinationFile`). The browser process opens the file it chose itself, once,
and sends a handle that can only write to it. The patch also reports how much of a download has arrived
and its full size, which WebKit's curl code left at 0.

0029 makes uploads work with the sandboxed network process. When you pick files, the browser process
opens each one for reading (others may still move or change it) and sends the handles to the network
process (`NetworkProcess::AddPickedFiles`) for the page process that asked. The network process reads
them through those handles (`PickedFiles`) for `fetch`, forms, `Blob` reads and slices, and IndexedDB;
a request from any other page process that names such a file has it taken out. A file whose size or
date changed since it was picked is refused, as in other browsers. The patch also stops WebKit's
Windows code for temporary files from retrying for ever in a folder it cannot write to: it kept a whole
processor core busy when a page stored a picked file in IndexedDB. crisp.exe gives WebKit's processes a
`Temp` folder in the profile.

0030 lets crisp.exe tell a page whether to use its dark look (`WKViewSetUseDarkAppearance`), which
WebKit's Windows port took from nowhere. It sets what `prefers-color-scheme` answers and the colours of
WebKit's own scroll bars and form controls, and works on a page that is already open.

0031 and 0032 fix pages that stayed blank on excalidraw.com. Measured from this PC with a small program
that uses the same curl library, with Node and with Brave: the whole connection to that server often goes
dead, without an error, when the browser sends anything while a lot of data is on the way. Windows' counters show the
message sent again and never confirmed. The same test on two other hosts never failed (0 of 32 runs).
WebKit's curl code paused every download at its first bytes until the page had accepted the answer, a few
milliseconds later, and then had to tell the server to go on. 0031 keeps those bytes in memory instead and
only pauses after 4 MB, for example while a Save As dialog is open. 0032 stops WebKit from fetching the web
app manifest of every page, which nothing in Crisp uses. Blank pages in 20 loads each, side by side: 16
before, 5 with 0032 alone, 0 with both. In 30 more loads with both, 1 stayed blank: the same large script
never finished, and what set it off is not known yet.

0033 lets crisp.exe run a script in a JavaScript world of its own in every page, and hear from it
(`WKUserScriptCreateWithSourceInWorld`, `WKUserContentControllerAddScriptMessageHandlerInWorld`). WebKit has
such worlds, but its C interface could only use the page's own, where a page can replace the functions the
script calls and send messages in its name. Crisp's script finds sign-in forms and asks what to fill in; the
answer comes when you click, and WebKit delivers it only to the document that asked. The browser process decides
which site it is from the address it loaded itself.

0034 blocks redirects from an HTTPS page to plain HTTP in the network process where WebKit does not ask the page:
a beacon, a ping or a `keepalive` fetch that is answered after the page has gone, and synchronous requests. All
of these were sent on in the clear. It also lets crisp.exe ask which frame started a navigation, whether it is a
redirect, and which addresses a download came through (`WKNavigationActionCopySourceFrameInfo`,
`WKNavigationActionIsRedirect`, `WKDownloadCopyRedirectChain`), for the questions about forms and files.

0035 looks at every file in the program folder before it starts a sandboxed process, not only at the folder. Files
that are moved in keep their old permissions, so after an update that was unpacked within seconds of a folder's
first start, the sandboxed processes could not read their own files and no page loaded any more.

0036 makes timers and messages arrive on time. WebKit's run loop on Windows waited for the system clock's tick, every
15.6 ms, so a message a page sent to itself took 30.8 ms (now 0.02) and a 10 ms timer 15 (now 12). It waits on a
high-resolution timer now, which does not speed up the clock for the rest of Windows. WebKit's own timers in crisp.exe
never ran at all, because crisp.exe has a message loop of its own; now they do. The slow clock had also hidden that
nothing limited how often an animated page is drawn: without it, pages drew up to 600 frames per second. The patch
adds the missing limit (about 60).

0037 lets the compiler inline atomic operations (it made a function call for each one), and allows link-time
optimization in the kind of build that `build-webkit` makes.

0038 ends a seek in a Media Source video once the picture of the new position is there. It used to end earlier, and
only the slow clock hid it.

0039 prints. WebKit lays pages out for paper on every system, but could draw them only on Macs and Linux. The page's
sandboxed process draws them now: for a printer as pictures, in strips, which crisp.exe passes to Windows; for a PDF as a
whole file, through Cairo's PDF writer (Cairo is built with zlib for that, from the source that was there already).
For a printer, text is drawn as its outlines: DirectWrite's
coloured edges are for screens, and its gray letters went missing at the size printers need. crisp.exe never reads
either of them. New C API: `WKPageLayOutForPaper`, `WKPageDrawPrintedRect`, `WKPageDrawPaperToPDF`,
`WKPageGetMainResourceData`. It also stops WebKit's Windows view from ending a print job each time the tab is redrawn, and hands the time of a key press back to the browser, which is how Ctrl+P and Ctrl+S wait
until the page has not used them.

0040 turns WebKit's web archives (MHTML) on for Windows. Saving keeps more of the page: pictures chosen from several
sizes, styles made by scripts, shadow trees with their own styles and the text put into them, fonts and frames written in
the page. Files from Chromium browsers open too, which name their frames by ID instead of address. Opened, an archive had the address of
the site it names, with its scripts; now it is sandboxed in every frame, and whatever is not in the file fails to load
instead of coming from the network or leaving the page loading for ever. Elements that a script would have defined count as
defined, because many sites hide the others.

0041 tells a site that hung up from one with outdated encryption. curl has one error code for both.

0042 lets frames from other sites run in processes of their own (WebKit's "site isolation", which on Windows showed a black
page). The GPU process puts the picture of a tab together from the parts that each process draws, reads it back and hands it to
crisp.exe, which draws it like any other page. Only the area that changed is drawn and read. It works at every screen scaling, during a change of size and
after the GPU process has ended: a page brings its connections up to date before it paints, and paints everything again when
the process ended while it was painting. A frame's process may only send its own part, and the numbers that name the parts are random, so
that a frame cannot draw into another one. All tabs are drawn in one graphics context: WebKit gave each its own but shared the
temporary surfaces between them, which mixed up blurred elements and the page as soon as two tabs had some.

0043 repairs what such frames lost on Windows: the mouse wheel, typing and clicks. A form sent from one is
still known as a form, so the question about plain HTTP comes, and pages saved as .mhtml keep their frames.

0044 gives each video its own volume. All shared the program's volume in Windows before: a new video set the others to
full for a moment, muted ones too, and a muted one silenced the rest.

0045 lets a page start its next frame while the one before is still on its way to the window. A picture passes through three
processes, and on a busy PC any of them may have to wait for its turn; before, the page waited for all of them.

0046 gives every page process an AppContainer of its own, with a random name. They all shared one before, and Windows lets
programs in the same AppContainer open each other.

0047 ties each connection to the process that the browser process started for it. Before, a process said itself which one it was
and was believed: a page process that lied had handles taken out of another page's process, or put into it.

0048 tells Windows to end a page, network or GPU process that crashes without showing its error box.

0049 keeps one site's process away from another site's data. The curl port took and sent the cookies of every site; now only those of the
site in the address bar. The network process gives a page process a site's cookies, stored data and private pages only when that process
is that site: before, it checked only the page around a frame, and the frame's process may name that one. A page that was fetched
with a site's cookies waits until the process that asked is replaced by the site's own.

0050 ends the access to a local file's drive when the tab leaves the file. It is worked out each time a file is asked for.

0051 takes out the part that opened a port for WebKit's remote inspector when an environment variable asked for it.

0052 gives the Windows port full screen: the engine asks the browser, which owns the window. It also makes deleting all cookies work: the
curl port did nothing and reported success.

0053 keeps pages drawing. The clock that tells pages when to draw forgot one that draws at half speed, as pages behind other windows do. When no
other page asked, it stopped, and that page waited for ever: after a page's window was closed, the page behind it could stay frozen.

0054 takes a timer that is started again while it is already due out of the list of due ones. It stayed in the other list with a date
of never, held up timers behind it, and was not taken out of the list when it was destroyed.

0055 draws pictures and videos that are shown at less than three quarters of their size in two passes, columns and then rows, several
pixels at a time. Cairo worked out every source pixel under its filter again for every pixel it drew. The filter is the same: 20 ms
became 2.3 ms for a 1080p picture drawn 1244 pixels wide, and no value differs by more than 2 of 255. Enlarged, rotated and flipped
pictures and PDF files still go through cairo.

0056 lets clang-cl build the engine from a recording of what pages use: code that runs often is made fast, the rest small. In the
counting build only, every process saves its counts when it ends or when the training script asks. The engine that ships has none of that.

0057 gives text to HarfBuzz, which the engine already contained, and asks DirectWrite for a font when the page's own lacks a sign. Before,
two old parts of Windows did that (Uniscribe and MLang): the first text in a font took up to 10 ms, the first special sign 85 ms, and pages
could not turn letter pairs and ligatures on or off or ask for a font's features, such as small capitals. PDF files are told which
character each glyph stands for: some fonts draw 日 and the dictionary sign ⽇ with the same glyph, and a search would miss it.

0058 answers a page that asks where its window is without stopping it. The answer was always zero, for privacy, but the page waited for
the browser process each time, and some scripts ask at every mouse event: 2,000 questions took 0.2 to 1 second, now 1 ms.

0059 changes how the engine waits for a lock that is about to be free. On Windows it offered its processor to other programs up to 40
times, and on a busy PC it then waited until they were done, often 11 ms for a lock held for microseconds. Now it pauses for an instant,
as on Linux, and then sleeps until it is woken.

0060 lets all pages in a process share the rules that hide ads on every site. EasyList has more than 13,000 of them, and WebKit sorted
them into tables again for every page and every frame, and copied the names of all their classes and ids into a second table: about 7 ms
each time.

0061 makes a rule such as `a[href^="https://ad."]` cheaper for every link it does not match: the length and one letter are compared on the
spot, and only if they fit is a function called to compare the rest.

0062 takes the ads out of YouTube's videos. Together with a video YouTube sends a description of it, and some of its fields list the ads to
play. The network process gives these fields another name of the same length while the answer arrives, so the player finds no ads. No script
runs in the page and nothing in the page is changed that YouTube could look for. It happens on youtube.com and youtube-nocookie.com only, over
HTTPS only, in pages and JSON answers only; those limits are fixed in the engine, and the list (`crisp-youtube.bin`) can only hold names.
"Block ads on this site" and `--no-block` turn it off. Such answers are not kept in the cache, so the switch always gives the real page.

0063 switches Web Audio on, which WebKit leaves out on Windows, and adds the parts that were missing. A thread in the page process mixes the
sound and writes it into the shared memory of 0015, and the browser process plays it with a short delay. The Fourier transform is our own. Sound
files are read in the page process: WAV by us, the rest by Media Foundation from memory. It cannot read Ogg files, so their packets are
put into a WebM file first. A video that a page sends through Web Audio keeps playing at volume 0, as its clock, while the page reads
its samples from the same memory; for a video from another site without permission it reads silence.

0064 shows PDF files. WebKit has a path for Mozilla's PDF.js, which is off on Windows; the patch switches the path on and puts Crisp's own viewer
there instead (`crates/crisp-pdf`). For the viewer's address the engine hands out 5 files of ours and 17 fonts of Windows by name, and
nothing else. The patch also lets `crisp.exe` ask the viewer to zoom and to put its pages on paper one by one. A page with a PDF in a frame now gets its
load event, and the rules a site sends with a PDF no longer leave the viewer empty.

0065 gives graphics memory back. What scrolled out of a page was deleted but not handed back until a window's pictures were swapped, and that never
happens with the offscreen drawing of 0042. After 80 screens of an ordinary long page the GPU process had grown from 362 to 1,060 MB and stayed there; now it ends
at 364 MB.

Requirements: Visual Studio 2026 with "Desktop development with C++" (includes vcpkg), LLVM
(clang-cl), CMake, Ninja, Strawberry Perl, Ruby, gperf (GnuWin32), Python 3.11, Git, and Windows
Developer Mode. About 25 GB of disk.

```powershell
git init third_party/WebKit
git -C third_party/WebKit fetch --depth 1 https://github.com/WebKit/WebKit.git 3e4efe55b6c040253b91c68fe58c24a86f772aea
git -C third_party/WebKit checkout FETCH_HEAD
powershell -File scripts\build-webkit.ps1        # uses 8 threads at below-normal priority
rustup target add wasm32-unknown-unknown         # once, for the PDF viewer
powershell -File scripts\build-pdf.ps1           # builds the PDF viewer and puts it next to the engine
powershell -File trial\smoke-minibrowser.ps1 -NoCompositing   # opens a page, screenshots it
```

The build script turns vcpkg's usage reporting off and keeps every download and cache inside
`third_party/`. The patches fit WebKit commit 3e4efe55b (2026-12-28) only, so fetch that commit
rather than the newest one. About 45 minutes of build time on a 16-thread machine, 13 GB build
folder, 5 to 10 GB for link-time optimization, 3.1 GB library cache.

That gives a complete engine, but a slower one than the release has: releases are built from a recording of what pages use (Speedometer
+31%). To make one, build the counting engine, let it work, and build again:

```powershell
powershell -File scripts\build-webkit.ps1 -Record    # over an hour, 12 GB in WebKitBuild\P
cargo build --release -p crisp-shell --features automation --target-dir target\automation
powershell -File trial\quiet.ps1 -Script trial\train-webkit.ps1 -Cpu 30    # about 2 minutes, opens 15 public sites
powershell -File scripts\build-webkit.ps1            # finds the recording in third_party\pgo
```

A recording still fits after a WebKit update, except for the functions that changed, so it does not have to be made anew each time.

### Keeping WebKit up to date

WebKit fixes security bugs every day, so an old copy is a risk. `patches\webkit\BASE` names the WebKit
commit in use, and `scripts\package.ps1` prints its age and warns when it is over 14 days old.
`scripts\webkit-update.py` (Python 3, git 2.40 or newer) moves Crisp to a newer one in steps:

```powershell
python scripts\webkit-update.py check     # how far behind, and titles that look like security fixes
python scripts\webkit-update.py fetch     # downloads the newest commit
python scripts\webkit-update.py fit       # merges the patches inside git's database; nothing on disk changes
python scripts\webkit-update.py switch    # moves the source, keeps a copy of the built programs
powershell -File scripts\build-webkit.ps1 -AsIs
powershell -File trial\check-all.ps1      # every browser check, off the screen, about 11 minutes
python scripts\webkit-update.py finish    # writes the patches for the new commit and proves them
```

`back` returns to the old source and programs at any point before `finish`, and keeps unfinished fixes as
a patch. `fit` writes files it cannot merge to `third_party\webkit-update\` with both versions marked, and
uses the solved file when it runs again. `finish` puts fixes made while building into the patch that
touches the file (`-into 0023` or `-new name` for a file no patch touches yet), and only replaces the patches when the new ones give exactly the source that was built.
The security titles are a guess by keywords, because WebKit does not label them.

`python scripts\webkit-update-test.py` (17 checks, about two minutes) replays the update made for 0.13.0: of
its 25 patches 19 fit as they were, 2 were merged and 4 needed a hand, and the result equals the source
0.13.0 shipped with. It also runs every step on a small made-up repository.

Known issue in the Cairo build: WebKit's own test browser (MiniBrowser) shows a black page with GPU compositing on, so run it
with `-NoCompositing`. crisp.exe is not affected: it reads the finished picture back from the GPU process (0042).

## Engine trial

Measures candidate engines against Brave as a control: site compatibility (graded by eye from
screenshots), RAM, idle network traffic, sandbox and speed. Results and verdict:
[trial/results/report.md](trial/results/report.md).

Requirements: Node.js 20 or newer (22 or newer for Brave), PowerShell 5.1. Engines are downloaded into
`trial/engines/` (not tracked): Playwright's WebKit build (`npm install` then
`npx playwright install webkit` with `PLAYWRIGHT_BROWSERS_PATH` set to `engines\pw`) and the Servo
Windows release zip. An installed Brave runs only with throwaway profiles, through its debugging port; it needs no Playwright.

```powershell
cd trial
node run-compat.js <brave|webkit|servo|crisp>  # site compatibility and screenshots (crisp: see crisp-shell)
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
2. **First testable build** (in progress; the window with tabs and address bar, the privacy dashboard and the zip work; the site list scores 28 of 29, three more than the trial's WebKit): a window with tabs and an address bar in the Win95-inspired look,
   the privacy dashboard panel, and a zip you can unpack and run. Pass marks: loads the trial
   site list at least as well as the trial's WebKit, 0 self-initiated connections, 0 Google
   contact.
3. **Daily use:** RAM cap with tab sleeping (done: 685 MB with 20 tabs), ad blocking that beats
   Brave on measured counts (requests, what is left on the page, and ads in YouTube's videos: done; Brave's wait on YouTube was not measured), local-only bookmarks (done), history (done), downloads (done) and settings,
   saved passwords (done), themes (the classic Win95-style look and a dark one are done; others may follow), and the basics for safe
   sign-in: a certificate error page (done), an HTTPS indicator (done), plain HTTP on HTTPS pages blocked (done), encrypted cookies
   (done), Control Flow Guard (done) and Arbitrary Code Guard
   (done for the network process), revocation checks (done, from a list on the PC), warnings about dangerous sites (done, the same way), and a way to ship security updates
   (built: signed updates on request; 0.9.0 is the first release that can receive one).
   Passwords are kept by Crisp itself since 0.18.0, encrypted with Windows DPAPI. This stops someone
   copying your profile to another PC or account; it does not stop malware running as you. Import, export and
   Windows' question before a password is shown came with 0.24.0. Later you can choose where they live:
   - **Built in:** as now.
   - **Project Faraday:** the offline password vault, with a master password (Argon2id),
     auto-lock and one-time codes. You download the integration yourself, with its file name,
     source and size shown and its signature checked; the browser never fetches it in the
     background. Its limits are stated in the prompt too: like the built-in store, it cannot
     protect against malware, keyloggers or memory reading on your PC.

   Only the browser process talks to the store or to Faraday, never the sandboxed page process. Faraday would answer the browser over a local pipe that
   only your Windows account can open, after checking the caller is Crisp, and only for narrow
   requests (the login for one site, saving a login, whether it is locked), never a full vault
   export. That pipe is a Faraday release of its own, before Crisp uses it.
4. **Public alpha:** public repository, contribution guide, automated builds, and a Crisp Tech
   home page.
5. **Closing engine gaps:** a sandbox for page processes (done: an AppContainer), video
   playback inside that sandbox (done), YouTube playback (done: Media Source Extensions with
   H.264; VP9 and AV1 next), a sandbox for the network process (done: a restricted
   token, 6 of 7 probe checks blocked; the seventh is network access), a sandbox for the
   GPU process (done: an AppContainer, 7 of 7), processes of their own for frames from other sites (done,
   with one gap: those of one tab share one), video calls (WebRTC), speed
   (Brave is about 1.1 times as fast on Speedometer in 0.27.0, 2.5 times in 0.19.0).
6. **De-Google over time:** zero Google contact from day one. Google-written libraries still
   inside (ANGLE for GPU graphics; libwebp, brotli, woff2, highway and libjxl for image, font
   and compression formats; skrifa and read-fonts for the fonts in PDF files) get replaced by Crisp Tech libraries one at a time, with the count
   shown on the dashboard.

## License

MIT, see [LICENSE](LICENSE). Copyright (c) 2026 Crisp Tech.

WebKit and the libraries it is built with keep their own licenses (mostly BSD and LGPL).
They are fetched separately into `third_party/` and are not part of this repository. The same goes for the lists
in the zip: the dangerous sites are HaGeZi's (GPL 3.0), the well-known ones Majestic's (CC BY 3.0). The zip's
`THIRD-PARTY-NOTICES.txt` names them all.
