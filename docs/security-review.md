# Brief for a security review

For someone outside Crisp Tech who wants to look for holes in Crisp. It says what Crisp claims, which
file does it, how we test it, and which gaps we already know. Nobody outside Crisp Tech has checked
any of this yet.

Found something? Report it privately: [SECURITY.md](../SECURITY.md).

## What to review

| | |
|---|---|
| Version | [0.31.0](https://github.com/crisptech/crisp-browser/releases/tag/v0.31.0), tag `v0.31.0` |
| Zip | `crisp-0.31.0-win64.zip`, SHA-256 `da2ab7458d4effaa9c0016830b0ae9d7e0aedc0e47221c4ee06851732c316074` |
| Engine | WebKit commit `3e4efe55b6c040253b91c68fe58c24a86f772aea` (2026-12-28) with the 65 patches in `patches/webkit/` |
| Our own code | `crates/crisp-shell` (the browser, `crisp.exe`), `crates/crisp-guard` (the monitor), `crates/crisp-block` (filters): Rust, no third-party crates. `crates/crisp-pdf` (the PDF viewer) stands on hayro and 66 more crates, and runs inside the page's sandbox only |
| System | 64-bit Windows. Tested on Windows 11 Pro, build 26200, only |

If you have time for one thing, take part 1, and in it the handles that processes pass to each other.
Parts 1 and 3 are what the README's "Do not sign in to real accounts" warning waits for.

## Start in five minutes, without building

The zip has the browser and `crisp-guard.exe`, which can play a process that was taken over. Unpack it,
then in that folder (the zip is not code-signed, so SmartScreen may warn first):

```powershell
.\crisp.exe --profile "$env:TEMP\crisp-review" https://example.com
Get-Process WebKit* | Select-Object Id, ProcessName
.\crisp-guard.exe probe --pid <ID of a WebKit process>
```

`probe` starts a copy of itself with that process's access token and tries seven things: write a file of
yours, read one, write to your registry, open the browser process to change its memory, open it to take
its handles, start a program, and connect to 127.0.0.1. It uses only files and keys it made itself.
For the network process it builds the token again with the same restrictions, because Windows does not start a program with a copy.
It tests what the token and the job allow, not the exploit protections of the process itself.

## Building it

"Building WebKit" in the [README](../README.md#building-webkit) lists the tools and the commands to fetch
the WebKit commit. Expect about 25 GB of disk and 45 minutes on a 16-thread PC. Then:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-webkit.ps1    # applies the patches and builds the engine
cargo build --release                                                # crisp.exe and crisp-guard.exe in target\release
cargo build --release -p crisp-shell --features automation --target-dir target\automation    # the test build
```

Your build will not be byte for byte the same as ours: we have not made builds reproducible, and releases are tuned with a recording
of what pages use (see the README; the code is the same).
Releases have no debug symbols, but your own build does.

Before the tests:

- Node.js 20 or newer for nearly all of them, openssl (Git for Windows has it) for `downloads`, `revoked`, `sites` and `mixed`, and
  Python with `cryptography` and `numpy` for `revoked` and `sites`.
- `sites-shell.ps1` and `mixed-shell.ps1` use the test build above. `cross-shell.ps1` (all parts but `cookies`), `file-shell.ps1 -Part ask` and
  `guards-shell.ps1 -Fallback` need the test hooks (see below).
- A build from source has no lists. Copy the three `crisp-*.bin` files from the release zip next to `crisp.exe`, and `crisp-revoked.bin`
  to `third_party\revoked\` as well. Without them the tests with a revoked certificate fail.
- `update-shell.ps1` and `package-shell.ps1` test the release zip: put it in `dist\`.

Start browser tests through `trial\quiet.ps1`: it keeps them off your screen, silent and under a CPU limit.

```powershell
powershell -ExecutionPolicy Bypass -File trial\quiet.ps1 -Script trial\probe-shell.ps1 -Arguments "-Process network"
```

## How the parts fit together

| Process | Runs as | Trusted? |
|---|---|---|
| `crisp.exe` | you, not sandboxed | Yes. It holds the passwords, opens files and starts the others |
| `WebKitWebProcess.exe` (pages; one more for the frames of other sites in a tab) | an AppContainer of its own without capabilities, a job that allows no other process | No. Runs the pages' code |
| `WebKitNetworkProcess.exe` | Low integrity, restricted token, the same kind of job | No. Reads everything servers send, keeps the cookies |
| `WebKitGPUProcess.exe` | an AppContainer of its own without capabilities, the same kind of job | No. Reads drawing commands from pages |

Assume an attacker who has one of these: a web page the user opens; a page, network or GPU process
they have already taken over; the network between the user and a site; a file the user opens (a saved
page, a local HTML file).

## 1. Sandboxes and what passes between processes

**Claims**

- A page or GPU process that was taken over cannot do any of the seven things above. The network process
  can do one of them, connect, which is its job.
- A page process cannot open another page process or the GPU process, nor the other way round: each has an AppContainer of its own.
- A page process cannot pass for another process when it connects or sends handles.
- A page process cannot make the browser, network or GPU process treat a handle the receiver already has as one the page sent, or take
  handles out of a process that is not sandboxed.
- A frame from another site draws only itself, and the page's contents are not in its process's memory.
- A page process does not get another site's cookies, stored data or private pages from the network process.
- A page cannot hear a video or a sound file from another site that does not allow it, also not after a redirect, and cannot make sound
  with Web Audio before a click or a key.
- A page gets the whole screen only after a click or a key. Crisp's note says whose page it is, in a window of the browser process above the
  page's, and Esc is handled before the page sees it. Full screen ends before Crisp shows a message, a question or a warning.

**Where**

| What | Patch | File in WebKit's `Source/WebKit` |
|---|---|---|
| Starting each process: token, AppContainer, job, exploit protections | 0010, 0013, 0014, 0024, 0025, 0026, 0035, 0046, 0048 | `UIProcess/Launcher/win/ProcessLauncherWin.cpp` |
| Passing handles, and which peer to believe | 0013, 0014, 0024, 0025, 0047 | `Platform/IPC/win/ConnectionWin.cpp`, `Platform/IPC/win/BrokeredPeerProcesses.h` |
| What a frame's process may send to the window | 0042 | `UIProcess/RemotePageDrawingAreaProxy.cpp`, `UIProcess/WebFrameProxy.cpp` |
| Which site's data a page process gets | 0049 | `NetworkProcess/NetworkConnectionToWebProcess.cpp`, `NetworkProcess/NetworkResourceLoader.cpp`, `NetworkProcess/curl/NetworkDataTaskCurl.cpp`, `NetworkProcess/storage/NetworkStorageManager.cpp` |
| Full screen: who may have it, and what ends it | 0052 | `UIProcess/win/PageClientImpl.cpp`, `UIProcess/API/C/WKPage.cpp`, `crates/crisp-shell/src/fullscreen.rs` and `page_wants_full_screen` in `browser.rs` |
| Pictures drawn smaller, in the GPU process, with positions and sizes that come from a page process | 0055 | `platform/graphics/cairo/CairoImageScaler.h` in `Source/WebCore` |
| Web Audio, all in the page process: reading sound files, and whose sound a page may hear | 0063 | `platform/audio/win/AudioFileReaderWin.cpp`, `platform/audio/win/OggToWebM.cpp` and `platform/graphics/win/MediaFoundationLoaderByteStream.cpp` in `Source/WebCore` |
| Playing the sound of a page process: shared memory that both can write to | 0015, 0063 | `UIProcess/win/WebAudioOutputProxyWin.cpp`, `Shared/win/AudioOutputRing.h` |
| Memory for the JIT, Control Flow Guard | 0012, 0011 | `wtf/win/OSAllocatorWin.cpp` in `Source/WTF`, `OptionsMSVC.cmake` in `Source/cmake` |
| Access to the profile folder | none | `crates/crisp-shell/src/lowlabel.rs` |

**Tests**

| Test | Result with 0.31.0 |
|---|---|
| `trial\probe-shell.ps1` | page process: 7 of 7 blocked |
| `trial\probe-shell.ps1 -Process gpu` | 7 of 7 blocked |
| `trial\probe-shell.ps1 -Process network` | 6 of 7 blocked |
| `trial\apart-shell.ps1` (one page's process against another's) | 5 of 5 |
| `trial\apart-shell.ps1 -Part hello` and `-Part handles` (needs the test hooks, see below) | a process that lies about which one it is puts nothing into another page's process and takes nothing out |
| `trial\cross-shell.ps1 -Part cookies` | 12 of 12 (0.23.3: 1 of 11) |
| `trial\cross-shell.ps1`, parts `page`, `frame` and `saved` (needs the test hooks, see below) | 17, 10 and 10, all passed. With the check for hosted sites taken out, `frame` lets three private pages through |
| `trial\mitigations-shell.ps1` | lists the protections Windows reports for each process |
| `trial\frames-shell.ps1` | 22 of 22 |
| `trial\fullscreen-shell.ps1` | 18 of 18 |
| `trial\webaudio-shell.ps1` | 31 of 31 |
| `trial\attack-shell.ps1` (needs the test hooks, see below) | 0 of 80 looks wrong; with the defences taken out, 80 and at least 51 of 80 |

**Fixed in 0.23.2, and new** (we found these by reading the code for this brief; whether the fixes hold is worth the most)

- All page processes shared one AppContainer, so one could open another, change its memory and take its handles. Each has its own now, with a
  random name (`processAppContainer`).
- A process said itself which process it was (`Connection::receiveHello` and `Connection::receiveAttachments`), and the receiver put handles into
  that one or took them out of it. Now the browser process, which started them all, tells each receiver who is at the other end
  (`peerProcessID`), and any other answer ends the connection.

**Fixed in 0.23.4, and new** (we wrote the test in `trial\cross-shell.ps1` first; 0.23.3 failed it)

- The curl port sent and took the cookies of every site. Now only those of the site in the address bar.
- WebKit lets a frame's process name the site of the page around it as first party. With that it got the page's local storage, the
  names of its databases and caches, and its pages fetched with the user's cookies. Now the network process also asks whether the
  process hosts that site (`claimsSiteItDoesNotHost`, `isOriginAllowedForConnection`).
- A navigation still takes the cookies along, because a frame may be sent back to the page's site to sign in there. The page is
  held back until the process that receives it hosts the site (`continueDidReceiveResponse`).

**A gap we found by reading the code** (not tried)

- A page process takes handle values from every peer, so a network or GPU process that was taken over can make it use, and close, handles of its own.

**Other known gaps**

- If an AppContainer or the restricted token cannot be used, that process falls back to plain Low integrity,
  which blocks 5 of the 7. A page process can then read your files and connect out, and processes in this state can probably open each other.
  The status bar then says that pages run with less protection than usual, and the privacy dashboard "Low integrity" for the process.
- All frames of a tab that are not from the page's own site usually share one process.
- When a navigation is redirected, the process that started it sees the new address, also when that is another site's.
- A page process can fetch any address without cookies and read the answer, also where the site's rules (CORS) say no.
- A process for shared or service workers may run workers of any site under the page's site, so the check for hosted sites lets it through.
- Messages about service workers are checked against the page's site only, not against the frame's.
- Any program of yours that runs at Low integrity can open the network process, and can write to the
  profile folder outside `Private`.
- The network process can read folders that every account on the PC may read. By default that includes
  second drives such as D:.
- Among the protections we do not set: the filter for win32k system calls, Microsoft-signed DLLs only, strict handle checks, a desktop of their own and
  the job's limits on clipboard and windows (any process); Arbitrary Code Guard in the page and GPU processes; and in `crisp.exe` the block on
  legacy DLL injection and on DLLs from network shares or low-integrity files.
- WebKit's third-party libraries (curl, LibreSSL, SQLite and others) are built without Control Flow Guard.

**What we would try first**

- The two fixes above: is there a connection that is not tied to its process, or another way from one page process to another?
- Another way for a page process to get a site's cookies, storage or responses: messages that `trial\cross-shell.ps1` does not send, such as those for
  downloads, service workers or web sockets.
- WebKit's own messages from page to browser process: which ones does the Windows port check less than others?
- Can a page process reach another page's data through the GPU process, now that all tabs share one graphics context?
- New in 0.30.0: our own readers for WAV, Ogg, MP3 and MP4 sound get whatever a page gives them. We ran them with 1,020,000 damaged
  files under AddressSanitizer, and nothing was read outside; in the browser 420 damaged files of seven kinds were decoded or refused. The
  decoders behind them are Windows' own, in the page process.
- New in 0.25.1: `drawScaledImage` works on memory with sizes a page process chooses. We ran it with 60,000 hostile positions and sizes (not numbers,
  endless, huge) under AddressSanitizer, and nothing was read or written outside. Which combination did we miss?

## 2. Files

**Claims**

- A page from the web gets no local file, not even through the network process.
- A local HTML file can read other files on its own drive or network share, but not on others, and only while it is open.
- A download goes only into the file the browser process made for it. An upload has only the files
  the user picked, for the page process they were picked for.
- A saved page (`.mhtml`) runs no scripts and contacts nobody.
- A PDF runs nothing and contacts nobody. A file that is made to do harm can at worst stop its own viewer.

**Where**

| What | Patch | File |
|---|---|---|
| Which local files a page process may ask for | 0016, 0026 | `NetworkProcess/NetworkConnectionToWebProcess.cpp`, `Shared/win/LocalFilePath.h` |
| Opening them for the network process | 0026 | `openLocalFile` in `UIProcess/Network/NetworkProcessProxy.cpp` |
| Only while a local file is open | 0050 | `mayReadLocalFile` in `UIProcess/WebProcessProxy.cpp` |
| Downloads | 0028 | `UIProcess/Downloads/DownloadProxy.cpp`, `crates/crisp-shell/src/downloads.rs`, `filename.rs` |
| Uploads | 0029 | `sharePickedFiles` in `NetworkProcessProxy.cpp`, `platform/win/PickedFiles.cpp` in `Source/WebCore`, `crates/crisp-shell/src/upload.rs` |
| Saved pages | 0040 | `loader/DocumentLoader.cpp` and `loader/archive/mhtml/MHTMLParser.cpp` in `Source/WebCore` |
| PDF files | 0064 | `loader/win/PDFViewerFilesWin.cpp` and `html/PDFJSDocument.cpp` in `Source/WebCore`, `crates/crisp-pdf`, `crates/crisp-shell/src/pdf.rs` |

**Tests**

| Test | Result with 0.31.0 |
|---|---|
| `trial\file-shell.ps1` | 6 of 6 |
| `trial\file-shell.ps1 -Part ask` (needs the test hooks, see below) | 8 of 8 (0.23.3: 7) |
| `trial\downloads-shell.ps1` | 29 of 29 |
| `trial\upload-shell.ps1` | 26 of 26 |
| `trial\save-shell.ps1` | 21 of 21 |
| `trial\pdf-shell.ps1 -Part harm` (11 files made to do harm) | 14 of 14 |

The second one asks the browser process for a private file in the name of every page process, before, while and after a tab shows a local file.

**What a hostile PDF can reach**

A page process that gets a PDF makes a document for it with one frame inside, `webkit-pdfjs-viewer://pdf/viewer.html`. The address is WebKit's own; nothing of PDF.js is built in.
Only that frame may go there (`PolicyChecker.cpp`), and for that address the engine answers with 5 files of ours and 17 named fonts of Windows, whatever
the rest of the address says.

1. The file is read by Rust code compiled to WebAssembly, in a worker of that frame. Its memory is its own, at most 1 GB, and it can call two functions of ours:
   the size and the bytes of one of the 17 fonts, by number.
2. What comes out is pixels, words with their places, and links. Words go into the page as text, never as HTML. Links go out only to `http`, `https` and
   `mailto` addresses and only after a click; they then pass the same checks as any link (part 5).
3. A reader that takes too long (30 seconds to open, 10 for a page, 5 for its words) or runs out of memory is ended and a new one started. The page that did it is marked as not
   shown.
4. The viewer's own rules (Content Security Policy) allow no address but its own files. It takes one file, and only from the engine.
5. A hole in all of that would leave the attacker in a page process, with what part 1 says about those.

**Known gaps**

- While a local file is open, the network process can ask for any other file on that drive.
- The check compares the names of paths. A link or junction on that drive that leads elsewhere is followed.
- Downloaded files are not checked against a list of known malware.

**What we would try first**

- Names Windows reads in more than one way (device names, `\\?\`, streams, short names) against
  `isLocalPathInside` and `filename.rs`.
- MHTML files that are cut off, nested or lie about their parts, against the parser.
- New in 0.31.0: can a page get at the PDF's frame, load the viewer's address itself, or make the viewer take a second file?
- WebAssembly keeps a reading mistake inside the reader's own memory. What could a file that controls the reader send to `viewer.js`?

## 3. Saved passwords

**Claims**

- A password is filled in only after a click on "Fill in" or Ctrl+Shift+L, and only on the site it was saved for: same scheme, host and
  port, in the main frame.
- The page's own scripts can neither see nor reach the script that fills the form.
- On disk, names, sites and passwords are encrypted with Windows DPAPI for the user's account, in a folder the
  network process can neither read nor write.
- Crisp shows or exports a password only after Windows has asked who is there and the answer belongs to the account Crisp runs in. Every failure
  counts as a no. The user can turn this off, after one last question. It is meant for a person at the unlocked PC, not for a program.
- An imported file cannot put a password in for a site that saving would refuse, and is saved as a whole or not at all.

**Where**

| What | File |
|---|---|
| The script in the page, in a JavaScript world of its own (patch 0033) | `crates/crisp-shell/src/passwords.js` |
| Who may get which password: `on_sign_in`, `password_site`, `fill_password` | `crates/crisp-shell/src/browser.rs` |
| The store | `crates/crisp-shell/src/passwords.rs` |
| Windows' question (`CredUIPromptForWindowsCredentialsW`, then `LsaLogonUser` and a comparison of the account IDs) | `crates/crisp-shell/src/verify.rs` |
| When it is asked: `may_show`, `set_ask`, `edit_login`, `export_passwords` | `crates/crisp-shell/src/library.rs` |
| The reader for passwords files | `crates/crisp-shell/src/csv.rs` |
| The `Private` folder and its access list | `crates/crisp-shell/src/store.rs`, `make_private` in `lowlabel.rs` |

**Tests**

| Test | Result with 0.31.0 |
|---|---|
| `trial\passwords-shell.ps1` | 31 of 31 |
| `trial\import-shell.ps1` (with a stand-in for Windows' answer, in the test build only) | 25 of 25 |
| `trial\library-shell.ps1` (the network process against `Private`) | 21 of 21 |
| `trial\cookie-shell.ps1` (cookie values on disk, patch 0009) | not in plain text, read back after a restart |

The hostile pages in the first test: another port of the same host, a form in a frame, a sandboxed page, a page
without encryption, one that replaces the functions a script needs, one that sends its form by itself, and
two sites that keep replacing each other while "Fill in" is pressed for 20 seconds.

**Known gaps**

- On a site it does not know, Crisp compares what is typed into a password box with the saved passwords and warns when it is one of them. Up to
  0.23.1 a page could try out guesses that way and see the answer, because the warning bar makes its area smaller. Now every character must have come
  from a key press or a paste of the user's in that box (`byUser` in `passwords.js`). A page that gets a user to type a guess can still see the answer.
- Any program that runs as the user can ask Windows to decrypt the file. Windows does not ask for a PIN first, and Crisp's own question changes nothing about that.
- The scripts never open Windows' real question. It was tried by hand once, on 2026-12-25, with a Windows password: Cancel, a wrong one, then the
  right one. It has not been tried with a PIN or with an account that has no password.
- "Fill in" does not ask, so someone at the unlocked PC can fill a password in on its site and read it there.
- The settings file that turns the question off is in `Private`, where any program that runs as the user can change it.
- The addresses and titles of the open tabs are in `Private\tabs.bin` while Crisp runs, encrypted with DPAPI like the history (`crates/crisp-shell/src/session.rs`).
  Any program that runs as the user can read them there. With history turned off they are written only for an update's restart.
- An exported file is plain text. Deleting it does not overwrite it on the disk.
- A script that a hostile page got to run on the right site can read what is filled in there.
- Cookie names and sites are not encrypted, only the values.
- On a disk without Windows permissions (FAT, exFAT) the `Private` folder is not protected from other programs.

**What we would try first**

- The site is judged from the tab's committed address and the origin WebKit reports for the document. Both
  come from messages of the page process. Can one that was taken over claim to be another site, so that
  a click on "Fill in" hands it that site's password? We have not tested this.
- Getting the click: covering or moving things so that the user presses "Fill in" without meaning to. "Fill in"
  and "Save" take no click in the half second after the bar appears or changes its kind. The shortcut has no such delay, and neither has a change to
  another tab that shows the same kind of bar.

## 4. Updates

**Claims**

- Nothing is installed that was not signed with Crisp Tech's key. The public key is in `crisp.exe`
  (`crates/crisp-shell/update-key.pub`).
- A signed file older than one Crisp has already seen is refused, for updates and for both lists.
- A file changed after signing, a zip that does not match its signed size and SHA-256, and a zip with
  a path that leads out of its folder are refused, with nothing changed.

**Where:** `crates/crisp-shell/src/update.rs` (`fetch_signed`, `freshness`, `stage`, `zip_names`, `safe_entry`, `swap`,
`install_list`), and patch 0035 for the permissions of files that were moved in.

**Tests**

| Test | Result with 0.31.0 |
|---|---|
| `trial\update-shell.ps1` | 17 of 17 |
| `trial\package-shell.ps1` | 9 of 9 |

**Known gaps**

- A signed file has a date, not an expiry. Whoever can answer for github.com can keep sending one that is not older than the last one Crisp
  saw. After 30 days Crisp says that it cannot confirm that this is the newest version. A new copy of Crisp has seen none yet, so
  there only the date and the build date of Crisp itself help. The same goes for the lists in part 5.
- The names in the zip are read by our code, but Windows' `tar.exe` unpacks it. The two could read a zip
  differently. The zip's hash is signed, so this needs the key.
- A power cut in the middle of the swap can leave a mix of old and new files.
- Crisp's folder can usually be changed by any program that runs as the user.

## 5. The lists

Three files decide whether a site is refused or warned about, and a fourth names the fields in which YouTube lists its ads. All come with
Crisp. Three also have signed releases of their own, which the same button fetches; `crisp-known.bin` changes only with Crisp.

| List | Read by | Where |
|---|---|---|
| `crisp-revoked.bin`, revoked certificates | the network process | patch 0027: `platform/network/curl/RevokedCertificateList.h` and `CurlSSLVerifier.cpp` in `Source/WebCore` |
| `crisp-dangerous.bin`, sites known for phishing and malware, and `crisp-known.bin`, the million best-known sites | `crisp.exe` | `crates/crisp-shell/src/sites.rs` |
| `crisp-youtube.bin`, 4 names of fields in YouTube's answers | `crisp.exe`, which passes the names to the network process | `crates/crisp-shell/src/youtube.rs`; patch 0062: `NetworkProcess/AdFieldRenamer.h` in `Source/WebKit` |

**Claims:** a damaged list never makes Crisp read outside the file. A site whose certificate is on the list is refused, with no way past it.
The names of ad fields change text on youtube.com and youtube-nocookie.com only, whatever the file says, and only the last letter of a word in quotes.

**Tests**

| Test | Result with 0.31.0 |
|---|---|
| `trial\revoked-shell.ps1` | 8 of 8 |
| `trial\sites-shell.ps1` | 42 of 42 |
| `trial\youtube-shell.ps1` (only YouTube's answers change, damaged and other lists) | 26 of 26 |
| `trial\tls-shell.ps1` | 8 of 8 broken certificates and connections refused |
| `trial\mixed-shell.ps1` (plain HTTP on HTTPS pages, patch 0034) | 33 of 33 |

200,000 damaged copies of the first list never made its reader leave the file. That was measured once, for 0.15.0, and has
no script in the repository.

**Known gaps**

- A list that is missing or damaged counts as empty: nothing is refused because of it. The privacy dashboard then says "No list of
  revoked certificates" or "no list of dangerous sites"; nothing else warns you.
- The list catches 121 of 145 test sites with a revoked certificate. Certificates issued by Google are not on it, because Crisp never contacts Google.
- A certificate company's own certificate counts only when its key was stolen, not when it was replaced.
- The lists are only as new as the last time you pressed the button.
- Pictures and scripts that a good page loads from a dangerous site are not checked.

## Playing a process that was taken over

| Tool | What it does |
|---|---|
| `crisp-guard probe --pid <ID>` | Tries the seven things with that process's token. `--dir <folder>` tries the two file checks in a folder you name |
| `trial\engine-hooks.py` | Puts test hooks into the engine source: a frame's process that sends pictures for the whole window or draws into other frames, a page process that lies about which one it is or asks for another site's data, a network process that asks for local files. `on`, build, test, `off`, build again |
| `trial\attack-shell.ps1` | Runs those attacks and looks at the window. With `-Open` it takes the defences out first; the attack must then succeed, or the test shows nothing |

For anything else, change the engine: add your code where the page process sends its messages, build with
`scripts\build-webkit.ps1 -AsIs` (it leaves your changes in place) and run it against a throwaway profile.

## Switches in release builds

Crisp's own:

- Command line: `--profile`, `--filters`, `--no-block`, `--revoked-list`, `--dangerous-sites`, `--known-sites`, `--youtube-fields`, `--ram-cap`,
  `--no-site-isolation` and, for updates only, `--after-pid`.
- Environment: `CRISP_WEBKIT_BIN` (the folder to load the engine from), `CRISP_TEST_UPDATE_URL` with
  `CRISP_TEST_UPDATE_KEY` (another update server and key, only for addresses that start with `http://127.0.0.1:`),
  `CRISP_TEST_TEXT_SCALE`. `crisp.exe` sets `CRISP_REVOKED_LIST` and `CRISP_AD_FIELDS` for the network process itself.

WebKit reads more from the environment, among them `JSC_*` (JavaScript engine options), `CURL_COOKIE_JAR_PATH` and `WEBKIT_CURL_*`.

Whoever can set these already runs programs as the user. Crisp's own remote control for tests, `crates/crisp-shell/src/automation.rs`, is in the test
build only.

## Not part of the review

- Malware that already runs as the user, or as administrator.
- A page that only makes its own process crash or slow.
- DRM and video calls: Crisp has neither.
- Bugs in WebKit that Crisp's patches do not touch. They matter, but the answer to them is a newer WebKit:
  please tell the WebKit project too.
- Other people's sites, servers and accounts.

## When it counts as reviewed

The README's row "Someone outside Crisp Tech has looked for holes in the sandbox and the passwords" changes to Yes when:

1. someone who has not worked on Crisp has gone through parts 1 and 3 and written down what they tried,
   what they found and what they did not get to;
2. every finding is fixed in a release, or listed in the README as a known gap;
3. the README names the version that was reviewed, and links to the report if its author agrees.
