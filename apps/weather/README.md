# Weather

The weather for one city, in one small window: now, the next 24 hours and seven days. The first thing it says is whether you need an umbrella, and from when. The picture is a small woodblock print, drawn in code, that follows the weather and the time of day in that city.

Type a city and press Enter. When several have that name, pick one, or type more: `Paris, Texas`. The city is remembered in `%APPDATA%\LyfeOS\Weather\place.json`, the only file this app writes.

## What it asks, and whom

| When | Sent to | What |
|---|---|---|
| You press Enter or Search | `geocoding-api.open-meteo.com` | The city name you typed |
| The window opens, you press Refresh, or you come back to it after 15 minutes | `api.open-meteo.com` | The position of the city's centre, from the city list |

- No account, no key, no location service, nothing about you. As with any website, [Open-Meteo](https://open-meteo.com/en/terms) sees the internet address; it says it deletes its logs after 90 days.
- Nothing runs in the background, and there is no timer. Closing the window ends the program.
- Encryption, certificates and proxy settings are Windows' own (WinHTTP).

## Terms

Forecasts are by [Open-Meteo.com](https://open-meteo.com/) and city names by [GeoNames](https://www.geonames.org/), both under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The links at the bottom of the window are required: keep them. The free service is for **non-commercial use only**.

## Not here

More than one city, °F, warnings, maps, notifications. Ask before adding: each one makes it heavier.

## Checked

Five Linux tests cover the words, the numbers, city names, gaps in an answer and the pictures. In Wine 9 the city search ran against the real service. The forecast service answered "limit used up" there (many share that address), so the pictures were made with an invented forecast in the documented format. **Never run on Windows, and never seen with a real forecast.**
