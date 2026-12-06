+++
title = "entsoe"
template = "index.html"

[extra]
items = ["Day-ahead prices (12.1.D)", "Actual total load (6.1.A)", "Generation per production type (16.1.B&C)", "Load forecasts", "Installed capacity", "Cross-border flows", "Any item through Query::raw", "ESS 2.3 schedules (written)"]

[[extra.stats]]
value = "0"
label = "floats: values are exact decimals with the published scale"

[[extra.stats]]
value = "300/min"
label = "spaced evenly and shared by clones, under the platform's ban threshold"

[[extra.stats]]
value = "30"
label = "of the API guide's real answers as fixtures, checked against entsoe-py"

[[extra.stats]]
value = "no_std"
label = "value types without an allocator; the reader works with any HTTP stack"

[[extra.faq]]
q = "What is the ENTSO-E Transparency Platform?"
a = "The Transparency Platform is where the European Network of Transmission System Operators for Electricity (ENTSO-E) publishes the data of the European electricity market that EU Regulation 543/2013 requires: day-ahead prices, load, generation, cross-border flows, capacities, outages and balancing, for every bidding zone. It has a RESTful API that answers in XML documents of the IEC 62325-451 standards."

[[extra.faq]]
q = "How do I get an API token?"
a = "Register on transparency.entsoe.eu, then send an email to transparency@entsoe.eu with the subject 'Restful API access'. The token then appears under My account settings as the Web Api Security Token. Set it as the environment variable ENTSOE_TOKEN and call Client::from_env()."

[[extra.faq]]
q = "How does entsoe compare to entsoe-py?"
a = "entsoe-py is the established Python client; it returns pandas data frames indexed by timestamp. entsoe is a Rust library that returns every published series with its identity, each point with its start, end and exact decimal value, and keeps series apart that a timestamp index would merge. The project compares both on the same bytes for every fixture; the differences it found are listed in the repository."

[[extra.faq]]
q = "Why do I get two price series for Germany?"
a = "DE-LU and AT publish the single day-ahead coupling's price (sequence 1) and a second auction (sequence 2). Query::day_ahead_prices asks for sequence 1 by default; .sequence(2) asks for the second auction and .all_sequences() for both. A zone can also publish 15-, 30- and 60-minute prices side by side: each is its own series."

[[extra.faq]]
q = "Can I use it without async or without the client?"
a = "Yes. Without the client feature the crate does no I/O: Query::requests() gives the URLs (without the token), you send them with any HTTP client and the SECURITY_TOKEN header, and xml::read reads the answers from any BufRead. The value types even build without std and without an allocator."

[[extra.faq]]
q = "Why do long ranges need several requests?"
a = "The platform limits each request to a longest period per data item: one year for day-ahead prices, one month for load and generation, counted in calendar months in UTC. The client splits the range, sends the pieces one after another, clips each answer to its piece and joins each series back together. If the platform says a period is too long, the client splits by the period it names and remembers it."

[[extra.faq]]
q = "Can I republish the data?"
a = "That depends on the data item. The terms of use require naming the source (entsoe::ATTRIBUTION) and checking ENTSO-E's list of data available for free re-use before each re-use. The list served today does not include day-ahead prices, actual load or actual generation; republishing those needs the primary owner's agreement. This is not legal advice."

[[extra.faq]]
q = "How do I write an ESS schedule for a German TSO?"
a = "Enable the schedule feature and build an entsoe::schedule::ScheduleMessage: the delivery day, the sending balancing group, the TSO, the control area and one quantity per quarter hour for each trade. to_xml() checks every rule of the German internal-trade profile (the day's 92, 96 or 100 quarter hours, ids, revisions, the kind and check character of each EIC, overlapping trades) before it writes the ESS 2.3 XML, which validates against ENTSO-E's DTD and XSD."

[[extra.faq]]
q = "What is a market day, and why is it 23 or 25 hours long?"
a = "A market day is the delivery day in Central European Time. When summer time starts it has 23 hours (92 quarter hours), when it ends 25 hours (100). In UTC it runs from 23:00 to 23:00 in winter and from 22:00 to 22:00 in summer. TimeRange::market_day(date) computes it without a time zone database."

[[extra.faq]]
q = "Is entsoe an official ENTSO-E library?"
a = "No. entsoe is an independent open-source project, not affiliated with or endorsed by ENTSO-E."
+++
