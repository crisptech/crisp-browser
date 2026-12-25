# Security

Crisp is a developer preview. Do not sign in to real accounts with it yet; the README's
[Security status](README.md#security-status-read-before-use) says why, and what has to happen first.

## Which versions get fixes

Only the [latest release](https://github.com/crisptech/crisp-browser/releases/latest). Crisp updates
when you press "Check for updates" in the privacy dashboard, never by itself.

## Reporting a security problem

Please do not open a public issue. Report it privately on GitHub:
[Report a vulnerability](https://github.com/crisptech/crisp-browser/security/advisories/new)
(the repository's Security tab). You need a GitHub account. Only you and Crisp Tech can read the report.

What helps:

- the version (shown in the privacy dashboard) and your Windows build
- what an attacker needs to start with: a web page, a process already taken over, a place on the network
- what they get
- the steps, or a file or page that shows it

Please use test accounts and made-up data only, and do not test against other people's sites.

What happens then: we try to reproduce it, tell you the result in the report, fix it in a new
release and describe it in the changelog. We name you if you want that. There is no bounty, and no
guaranteed response time yet.

A bug in WebKit itself, with Crisp's patches not involved, also belongs to the
[WebKit project](https://webkit.org/security-policy/). Tell us too if Crisp's copy has it.

## Reviewing Crisp

[docs/security-review.md](docs/security-review.md) is the brief for a review: what Crisp claims, which
file does it, how it is tested, and the gaps we already know.
