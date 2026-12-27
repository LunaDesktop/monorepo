-- Pogoda — przykładowa wtyczka Lua dla Luny.
-- Korzysta z darmowego API Open-Meteo (bez klucza).
-- Tłumaczenia: en.json / pl.json / de.json obok plugin.json (ctx.i18n).
-- Konfiguracja: ~/.config/luna/plugins/weather.json (edycja w Luna Settings)

local function tr(ctx, key, fallback)
    local t = ctx.i18n or {}
    return t[key] or fallback or key
end

local function describe(ctx, code)
    code = tonumber(code) or -1
    if code == 0 then return tr(ctx, "clear") end
    if code == 1 or code == 2 or code == 3 then return tr(ctx, "cloudy") end
    if code == 45 or code == 48 then return tr(ctx, "fog") end
    if code >= 51 and code <= 67 or code >= 80 and code <= 82 then return tr(ctx, "rain") end
    if code >= 71 and code <= 77 or code == 85 or code == 86 then return tr(ctx, "snow") end
    if code >= 95 then return tr(ctx, "storm") end
    return tr(ctx, "unknown")
end

local function number(body, key)
    return tonumber(body:match('"' .. key .. '":([%-%d%.]+)'))
end

function render(ctx)
    local config = ctx.config or {}
    local city = config.city or "Warszawa"
    local lat = tonumber(config.lat) or 52.2297
    local lon = tonumber(config.lon) or 21.0122
    local imperial = config.units == "imperial"
    if not luna or not luna.http_get then
        return { title = tr(ctx, "title"), error = tr(ctx, "error_network") }
    end
    local unit_params = ""
    if imperial then
        unit_params = "&temperature_unit=fahrenheit&wind_speed_unit=mph"
    end
    local url = string.format(
        "https://api.open-meteo.com/v1/forecast?latitude=%.4f&longitude=%.4f&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m&timezone=auto%s",
        lat, lon, unit_params
    )
    local ok, body = pcall(luna.http_get, url)
    if not ok or type(body) ~= "string" then
        return { title = tr(ctx, "title"), subtitle = city, error = tr(ctx, "error_connection") }
    end
    local temp = number(body, "temperature_2m")
    if not temp then
        return { title = tr(ctx, "title"), subtitle = city, error = tr(ctx, "error_api") }
    end
    local feels = number(body, "apparent_temperature")
    local humidity = number(body, "relative_humidity_2m")
    local wind = number(body, "wind_speed_10m")
    local code = body:match('"weather_code":(%d+)')
    local temp_suffix = imperial and "°F" or "°C"
    local wind_suffix = imperial and "mph" or "km/h"
    local items = {}
    if humidity then
        table.insert(items, { label = tr(ctx, "humidity"), value = string.format("%d%%", math.floor(humidity)) })
    end
    if wind then
        table.insert(items, { label = tr(ctx, "wind"), value = string.format("%.0f %s", wind, wind_suffix) })
    end
    if feels then
        table.insert(items, { label = tr(ctx, "feels"), value = string.format("%.1f%s", feels, temp_suffix) })
    end
    return {
        title = tr(ctx, "title"),
        subtitle = city,
        body = describe(ctx, code),
        icon = "weather",
        accent = "#4aa3ff",
        progress = humidity and math.min(1, math.max(0, humidity / 100)) or nil,
        items = items,
    }
end
