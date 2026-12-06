+++
title = "Security and terms"
description = "The token, transport, hostile input, unsigned documents, and the platform's terms of use: attribution and the free re-use list."
weight = 60
+++

## The token

The token is a credential for your account. The crate sends it only in the `SECURITY_TOKEN`
header, marked sensitive. It is never part of a URL (`Request::url()` has none), an error, a
`Debug` output (`Token(***)`) or a tracing event, and HTTP errors are reported without the URL.
Keep it in the environment (`ENTSOE_TOKEN`), not in code.

## Transport

HTTPS only, no redirects, rustls on aws-lc-rs with the operating system's trust store,
timeouts on connecting and on each request. `cargo deny` keeps `ring`, OpenSSL and native-tls
out of the tree.

## Hostile input

The reader treats every answer as untrusted: bytes, points, text, nesting and positions are
bounded; `DOCTYPE` and entity declarations are refused; text quoted in an error is escaped and
cut to 200 bytes; a malformed document is an error, never a panic. The library forbids unsafe
code, lints against panics and unchecked arithmetic, and is fuzzed.

## Schedules

The schedule writer interpolates only checked text: ids of ASCII letters and digits, EICs,
numbers and generated times. No input can add markup, and a refused schedule produces no bytes.

## Unsigned data

The platform does not sign its documents. The crate checks that a document is well formed and
consistent, not that its values are the ones ENTSO-E published. Treat values as published data,
not as evidence.

## Terms of use

The data are published under ENTSO-E's
[Terms and Conditions of Use](https://eepublicdownloads.entsoe.eu/clean-documents/mc-documents/transparency-platform/ENTSOE_Transparency_Terms_Conditions.pdf).
They ask a data user to:

- name the platform as the source: `entsoe::ATTRIBUTION` is
  `"Source: ENTSO-E Transparency Platform"`;
- not suggest sponsorship or endorsement by ENTSO-E. This crate is independent and not
  affiliated with or endorsed by ENTSO-E;
- check the [list of data available for free re-use](https://eepublicdownloads.entsoe.eu/clean-documents/mc-documents/transparency-platform/List_of_Data_available_for_reuse.pdf)
  before each re-use. The list served today (October 2019) does not include day-ahead prices,
  actual load or actual generation; republishing those needs the primary owner's agreement (for
  prices, the power exchanges).

The crate ships and mirrors no data. Its test fixtures are platform answers with every value
replaced. This is a reading of the terms, not legal advice.

## Reporting

Report vulnerabilities privately through
[GitHub security advisories](https://github.com/hupe1980/entsoe/security/advisories/new).
