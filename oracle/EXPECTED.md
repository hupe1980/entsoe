# Expected differences from entsoe-py 1.0.0

`just oracle` runs entsoe-py's `_parse_timeseries_generic` (behind its price, load and generation
parsers) and this crate's reader on the same 30 scrambled guide answers, and compares every
point `(series, start, value)`. Values are compared as decimals; entsoe-py's floats round-trip
for every value in the fixtures.

Every fixture not listed here is identical. Each entry below was checked by hand.

- `12.1.E_Implicit_Auction_Net_Positions`: the guide's example has the placeholder domain
  `REGION_CODE-----`, which is not an EIC. This crate refuses the series and names the field;
  entsoe-py does not check domains.
- `14.1.A_Installed_Capacity_per_Production_Type`: `P1Y` Periods starting at 23:00 UTC (midnight
  CET). entsoe-py maps `P1Y` to pandas' `12MS` and computes `start + 0 × 12MS`, which pandas rolls
  forward to the next month start: the point lands on 2023-01-01T23:00Z, one day after the
  Period's start (entsoe-py issue #530). This crate puts position 1 at the Period's start,
  2022-12-31T23:00Z.
- `8.1_Year_ahead_Forecast_Margin`: the same `P1Y` shift as 14.1.A.
- `6.1.E_Year_ahead_Total_Load_Forecast`: `P7D` across the summer time changes. entsoe-py steps
  fixed 168-hour weeks in UTC, so from 2023-03-26 on its weeks start at 23:00 UTC (01:00 local).
  This crate steps weeks in the local calendar from a local midnight: 22:00 UTC (00:00 CEST).
