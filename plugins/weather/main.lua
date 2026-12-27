-- Pogoda — przykładowa wtyczka Lua dla Luny.
-- Korzysta z darmowego API Open-Meteo (bez klucza).
-- Konfiguracja: ~/.config/luna/plugins/weather.json
--   {"city":"Warszawa","lat":52.2297,"lon":21.0122,"units":"metric"}

local function tr(ctx, key, fallback)
    local locale = (ctx.locale or "en"):lower()
    if locale:sub(1, 2) == "pl" then
        local pl = {
            title = "Pogoda",
            humidity = "Wilgotność",
            wind = "Wiatr",
            feels = "Odczuwalna",
            clear = "Bezchmurnie",
            cloudy = "Zachmurzenie",
            rain = "Deszcz",
            snow = "Śnieg",
            storm = "Burza",
            fog = "Mgła",
            unknown = "Pogoda",
        }
        return pl[key] or fallback
    end
    if locale:sub(1, 2) == "de" then
        local de = {
            title = "Wetter",
            humidity = "Luftfeuchte",
            wind = "Wind",
            feels = "Gefühlt",
            clear = "Klar",
            cloudy = "Bewölkt",
            rain = "Regen",
            snow = "Schnee",
            storm = "Gewitter",
            fog = "Nebel",
            unknown = "Wetter",
        }
        return de[key] or fallback
    end
    local en = {
        title = "Weather",
        humidity = "Humidity",
        wind = "Wind",
        feels = "Feels like",
        clear = "Clear",
        cloudy = "Cloudy",
        rain = "Rain",
        snow = "Snow",
        storm = "Thunderstorm",
        fog = "Fog",
        unknown = "Weather",
    }
    return en[key] or fallback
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
    if not luna or not luna.http_get then
        return { title = tr(ctx, "title"), error = "Brak uprawnienia network" }
    end
    local url = string.format(
        "https://api.open-meteo.com/v1/forecast?latitude=%.4f&longitude=%.4f&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m&timezone=auto",
        lat, lon
    )
    local ok, body = pcall(luna.http_get, url)
    if not ok or type(body) ~= "string" then
        return { title = tr(ctx, "title"), subtitle = city, error = "Brak połączenia z pogodą" }
    end
    local temp = number(body, "temperature_2m")
    if not temp then
        return { title = tr(ctx, "title"), subtitle = city, error = "Nieprawidłowa odpowiedź API" }
    end
    local feels = number(body, "apparent_temperature")
    local humidity = number(body, "relative_humidity_2m")
    local wind = number(body, "wind_speed_10m")
    local code = body:match('"weather_code":(%d+)')
    local items = {}
    if humidity then
        table.insert(items, { label = tr(ctx, "humidity"), value = string.format("%d%%", math.floor(humidity)) })
    end
    if wind then
        table.insert(items, { label = tr(ctx, "wind"), value = string.format("%.0f km/h", wind) })
    end
    if feels then
        table.insert(items, { label = tr(ctx, "feels"), value = string.format("%.1f°C", feels) })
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
