+++
title = "The platform's quirks"
description = "What the Transparency Platform does that a client has to know: one zone, several series; whole market days; limits per item; paging; acknowledgements; resolutions; gaps."
weight = 50
+++

Each of these is handled by the crate. They are written down because they explain its design,
and because they matter if you read the platform's answers yourself.

## One zone, several series

A price query for one zone can return several series: DE-LU and AT publish the day-ahead
coupling's price (sequence 1) and a second auction (sequence 2); a zone can publish 15-, 30- and
60-minute prices side by side; intraday and day-ahead contracts appear together unless filtered.
A map keyed by timestamp makes whichever series came last win. The crate keeps each series with
its identity and asks for the coupling by default.

## Whole market days, whatever you ask

Answers cover whole market days even when the request asks for six hours. The client clips each
answer to the request's range.

## A longest period per item, in UTC months

Each data item has a longest period per request: one year for prices, one month for load and
generation. The platform adds calendar months in UTC, so the CET month of March, which starts
on 28 February at 23:00 UTC, does not fit one request. A request that is too long is refused
with "is larger than maximum allowed period 'P1M'"; the client splits by the named period and
remembers it.

## 100 series per answer

An answer holds at most 100 series; the rest come with `offset`. The client pages while a page
is full, up to a ceiling it reports as an error.

## One reason code for everything

Every refusal is an `Acknowledgement_MarketDocument` with reason code 999. Only the text says
what happened, and "no data" can come with HTTP 200. Some failures are not XML at all (a plain
`404 page not found`). The crate dispatches on the document, classifies the text best-effort,
and always keeps the text.

## The token in a header

The platform reads the token from a query parameter or the `SECURITY_TOKEN` header. A URL ends
up in logs, proxies and error messages, so the crate sends the header only.

## Resolutions beyond quarter hours

Periods use `PT4S`, `PT1M`, `PT15M`, `PT30M`, `PT60M`, `P1D`, `P7D`, `P1M`, `P1Y` and more.
Days, weeks, months and years start at local midnight, so they are calendar steps in the local
zone, not fixed lengths in UTC. A Period can also be shorter than one step (a year's installed
capacity over one day).

## Curves and gaps

`A01` publishes every position; `A03` publishes a point only where the value changes, and it
holds until the next. Since November 2026 the platform returns data with gaps as several Periods
within one series. The crate fills `A03` within a Period and never across Periods.

## Not signed

Documents carry no signature. TLS to the platform is the only assurance of where the data came
from.
