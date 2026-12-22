# Offline country data

IP geolocation by [DB-IP.com](https://db-ip.com/). The December 2026 [IP to Country Lite](https://db-ip.com/db/download/ip-to-country-lite) snapshot is licensed under [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/).

KadooBerry converted the published IPv4 and IPv6 intervals to CIDR prefixes, skipped the unknown location code ZZ, added a separate PRIVATE group for local and reserved networks, and encoded the result as an Xray GeoIPList. The searchable English names come from Unicode CLDR via Babel. The catalog contains 250 countries and territories and 1,393,599 country prefixes. Germany accounts for 56,159.

Both clients use the same local files. Android ships the application assets in preference to the library's default GeoIP data. Rust embeds those assets and writes the binary to the local app data directory for Xray. Country matching has no CDN, online geolocation lookup, or scheduled download. DNS resolution can still be needed to obtain an IP for a hostname. A destination address can belong to a hosting provider far from its website's operator. Locations are approximate and assignments change over time.

The IP address on the home screen is separate. To show it, the apps ask Cloudflare's trace page, or Amazon's address service if that fails, once for each connection. The reply holds the address and usually its country. Ultra Low Usage turns this off until the refresh button is pressed. The optional leak test also contacts bash.ws and the STUN servers of Cloudflare and Google from the default browser.

## Offline route map

The home screen uses the [DB-IP City Lite December 2026 snapshot](https://download.db-ip.com/free/dbip-city-lite-2026-12.csv.gz) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The data was converted to indexed gzip blocks, with rounded city coordinates and a deduplicated place table. The map uses simplified [Natural Earth 1:50m country boundaries](https://www.naturalearthdata.com/downloads/50m-cultural-vectors/50m-admin-0-countries-2/) in the public domain. Run `python scripts/pack_atlas.py dbip-city-lite-2026-12.csv.gz ne_50m_admin_0_countries.geojson` with Pillow installed to regenerate the shared files.

Country markers represent a common network location within each country. The eye control reveals approximate city estimates where available. The origin comes from a previous direct IP check in memory. Without a recorded origin the map shows only the available endpoint. A destination marked “Server” comes from the server label. The curve illustrates endpoints and does not trace intermediate hops. No map tiles, city lookups or GPS data are requested.

## Files and provenance

- [December 2026 source CSV](https://download.db-ip.com/free/dbip-country-lite-2026-12.csv.gz)
- Published SHA-1 of the uncompressed CSV is `54e57bdfda449e0be2dc91c3331e1a6aa6f5d7ac`.
- SHA-256 of the converted [geoip.dat](app/src/main/assets/geoip.dat) is `6640e4dcd6580256cf360f44ae08706dbd4a6c28b9a5ef85b439c114183ee71d`.
- [countries.json](app/src/main/assets/countries.json) contains the UI index. The adjacent `geoip.version` identifies the extracted snapshot.

## Maintenance

The packaged data is ready to use. To regenerate from the original CSV with Python and Babel installed, run the following from the repository root.

```sh
python scripts/pack_countries.py path/to/dbip-country-lite-2026-12.csv.gz
python scripts/verify_countries.py path/to/dbip-country-lite-2026-12.csv.gz
```

The independent verifier decodes every country prefix and checks exact coverage against each input interval. For a new release, first verify the publisher's new CSV checksum, then update the expected digest, snapshot labels and count assertions. Ship the regenerated files together.
