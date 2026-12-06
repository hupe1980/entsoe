# /// script
# requires-python = ">=3.12"
# dependencies = ["entsoe-py==1.0.0"]
# ///
"""entsoe-py's own time series parser on one answer: CSV rows `series,start,value`, sorted.

Each <TimeSeries> goes through entsoe-py 1.0.0's `_parse_timeseries_generic`, the function
behind its price, load and generation parsers, with `price.amount` or `quantity` as the value.
Runs as a separate process; nothing of entsoe-py is linked into the crate.
"""
import sys
from decimal import Decimal

import bs4
from entsoe import parsers


def main(path: str) -> None:
    with open(path, encoding="utf-8") as f:
        soup = bs4.BeautifulSoup(f.read(), "html.parser")
    rows = []
    for i, ts in enumerate(soup.find_all("timeseries")):
        label = "quantity" if ts.find("quantity") else "price.amount"
        s = parsers._parse_timeseries_generic(ts, label=label, merge_series=True)
        for start, value in s.items():
            if value != value:  # NaN: a position entsoe-py could not fill
                continue
            rows.append((i, start.tz_convert("UTC").strftime("%Y-%m-%dT%H:%M:%SZ"), Decimal(repr(float(value))).normalize()))
    rows.sort()
    print("series,start,value")
    for i, start, value in rows:
        print(f"{i},{start},{value:f}")


if __name__ == "__main__":
    main(sys.argv[1])
