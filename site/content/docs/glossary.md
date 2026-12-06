+++
title = "Glossary"
description = "The terms of European electricity market data in one place: ENTSO-E, bidding zone, market day, EIC, data item, document type, curve type, resolution, SDAC, TSO, balancing group, ESS."
weight = 70
+++

## ENTSO-E

The European Network of Transmission System Operators for Electricity: the association of
Europe's TSOs. It runs the Transparency Platform and publishes the document standards.

## Transparency Platform

[transparency.entsoe.eu](https://transparency.entsoe.eu), where the market data EU Regulation
543/2013 requires are published. Its RESTful API answers in XML documents of IEC 62325-451.

## TSO

Transmission system operator: runs the high-voltage grid of a control area (Amprion, RTE,
Statnett, …).

## Bidding zone

The area with one wholesale price: a country (FR), part of one (NO2, IT_NORD) or several
(DE_LU). `Area` names them.

## Control area

The area one TSO balances. In Germany four control areas share the DE_LU bidding zone.

## EIC

Energy Identification Code: 16 characters such as `10Y1001A1001A82H`. The third character is
the kind (`Y` area, `X` party, `W` unit, …), the last a check character. `Eic` holds one.

## Market day

The delivery day in Central European Time: 00:00 to 24:00 CET/CEST, 23:00 or 22:00 to 23:00
or 22:00 UTC, 23, 24 or 25 hours. `TimeRange::market_day(date)`.

## Data item

What the platform publishes, numbered by the Regulation's article: 12.1.D day-ahead prices,
6.1.A actual total load, 16.1.B&C actual generation per production type.

## Document type, process type

The codes a query names a data item by: `A44` prices, `A65` load, `A75` generation; `A16`
realised, `A01` day ahead. Generated from ENTSO-E's code list as `DocumentType`, `ProcessType`.

## Series, Period, point

An answer holds series; a series one or more Periods (an interval and a resolution); a Period
numbered positions, each a point with a value.

## Resolution, MTU

The length of one position: `PT15M`, `PT60M`, `P1D`, … The market time unit (MTU) of the
day-ahead market has been 15 minutes since 1 October 2025.

## Curve type

`A01`: every position is published. `A03`: a position is published only when the value
changes, and holds until the next.

## SDAC

Single Day-Ahead Coupling: the one auction that sets day-ahead prices across Europe.
DE_LU and AT also publish a second, national auction; `Query::day_ahead_prices` asks for SDAC.

## Acknowledgement

The document the platform answers with when it has no data or refuses a query: reason code
999 and a text.

## Balancing group

An account in which a market party's feed-in and offtake must balance each quarter hour
(German *Bilanzkreis*). Its code is an EIC of kind `X`.

## ESS

ENTSO-E Scheduling System: the XML format (version 2.3) in which balancing groups send
schedules to their TSO. `entsoe::schedule` writes it.
