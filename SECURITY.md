# Security policy

entsoe reads documents published by a third party over the network. A panic, an unbounded
allocation, a silently wrong value on any input, or the token where it does not belong is a
bug; please report one privately.

## Reporting

Please report vulnerabilities privately through
[GitHub security advisories](https://github.com/hupe1980/entsoe/security/advisories/new)
rather than a public issue. Include the input if you can, without your token.

## What the crate does

- **The token** travels only in the `SECURITY_TOKEN` header, marked sensitive. It is never in a
  URL, an error, a `Debug` output or a log event (`Token` prints `Token(***)`). HTTP errors are
  reported without the URL.
- **Transport.** HTTPS only (an `http://` base URL needs an explicit opt-in meant for tests);
  redirects are not followed; rustls on aws-lc-rs with the operating system's trust store;
  connect and request timeouts.
- **Input.** Every document is bounded: bytes read (64 MiB by default), points after filling
  (10 million), text per element (4 KiB), nesting (8), positions per Period (999 999).
  `DOCTYPE` and entity declarations are refused. Text quoted from a response in an error is
  escaped and cut to 200 bytes. The reader is fuzzed.
- **The platform's limits.** At most 300 requests a minute by default, spaced evenly and shared
  by a client's clones; a ban whose end the platform names is not retried.

## What it cannot do

Documents from the platform are not signed. The crate can check that a document is well formed
and consistent, not that the values are the ones ENTSO-E published: that rests on TLS to
`web-api.tp.entsoe.eu`. Treat the values as published data, not as evidence.

## Terms of use

The data are ENTSO-E's and their primary owners', under the platform's terms of use: see the
README's "The data's terms". The crate ships and mirrors no data; the test fixtures' values are
replaced.

## Supported versions

Until 1.0, only the latest release receives fixes.
