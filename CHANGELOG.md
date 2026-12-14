# Changelog

## Unreleased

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
