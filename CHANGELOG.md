# Changelog

## Unreleased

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
