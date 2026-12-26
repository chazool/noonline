# Security policy

## Supported versions

Only the latest release gets security fixes.

## Reporting a vulnerability

Please do not open a public issue for a security problem.

Report it privately through GitHub: on the repository's **Security** tab, choose
**Report a vulnerability**
(<https://github.com/chazool/noonline/security/advisories/new>).

Include the Noonline and macOS versions, what you did, what happened, and a
settings file that shows the problem if one is involved. Remove anything
personal from it first.

Noonline is maintained by volunteers, so there is no promised response time.
You will get an answer as soon as someone has looked at the report, and credit
in the release notes if you want it.

## What matters most here

Noonline has no network code and asks for no permissions. The places where
outside data reaches it are:

- settings files that you import, and the settings file it reads at launch;
- the time zone files in `/usr/share/zoneinfo`;
- the `unsafe` code in `crates/app` that calls AppKit.

A crash, a hang or memory corruption caused by any of these is a security
report. So is a log that contains clock names or places, which logs must never
hold.
