# Security policy

## Reporting a problem

Please report security problems **privately**, not in a public issue.

1. Go to <https://github.com/natewafe/sotto/security/advisories/new>
   (the repository's **Security** tab, then **Report a vulnerability**).
2. Say what you found, how to reproduce it, and which version of Sotto
   (Settings, About) and which operating system you used.

You will get an answer within 7 days. Once a fix is released, the advisory is
published and you are credited unless you ask not to be.

Please don't test against other people's computers or data, and give us a
reasonable time to fix the problem before you talk about it publicly.

## Supported versions

Only the **latest release** gets security fixes. Sotto checks for new versions
and updates itself with a button; please keep it up to date.

| Version        | Supported |
| -------------- | --------- |
| Latest release | Yes       |
| Anything older | No        |

## What counts

Sotto runs on your own computer and never sends your voice or text anywhere.
Things we especially want to hear about:

- anything that makes Sotto send audio or text off the computer;
- a downloaded file (speech model, cleanup model, update) being used without
  its signature or SHA-256 check passing;
- another program or a web page being able to use Sotto's local AI server,
  read your dictation history, or make Sotto run a program;
- the installer or updater installing something it shouldn't.

What Sotto stores and which network calls it makes is described in
[docs/privacy.md](docs/privacy.md).

Sotto is based on [Handy](https://github.com/cjpais/Handy) by CJ Pais (MIT). If
the problem is also in Handy, please report it there as well.
