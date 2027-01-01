-- Pogoda — przykładowa wtyczka Lua dla Luny.
-- Korzysta z darmowego API Open-Meteo (bez klucza).
-- Tłumaczenia: lang/en.json, lang/pl.json, lang/de.json (ctx.i18n).
-- Konfiguracja: ~/.config/luna/plugins/weather.json (edycja w Luna Settings)
-- Wygląd (karta kompaktowa, okno szczegółów) ustala libLuna;
-- wtyczka zwraca tylko treść (`render`) i widok szczegółowy (`detail`).
-- Gdy auto_location = true, współrzędne są wykrywane po nazwie miasta.

local function tr(ctx, key, fallback)
    local t = ctx.i18n or {}
    return t[key] or fallback or key
end

local function asset(name)
    if luna and luna.asset then
        return luna.asset(name)
    end
    if name:sub(1, 7) == "assets/" then
        return name
    end
    if name:find("/") then
        return "assets/" .. name
    end
    return "assets/img/" .. name
end

local function urlencode(text)
    return (text:gsub("([^%w%-_%.~])", function(ch)
        return string.format("%%%02X", string.byte(ch))
    end))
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

local function condition_icon(code)
    code = tonumber(code) or -1
    if code == 0 then return asset("img/clear.svg") end
    if code == 1 or code == 2 or code == 3 then return asset("img/cloudy.svg") end
    if code == 45 or code == 48 then return asset("img/fog.svg") end
    if code >= 51 and code <= 67 or code >= 80 and code <= 82 then return asset("img/rain.svg") end
    if code >= 71 and code <= 77 or code == 85 or code == 86 then return asset("img/snow.svg") end
    if code >= 95 then return asset("img/storm.svg") end
    return asset("img/unknown.svg")
end

local function number(body, key)
    return tonumber(body:match('"' .. key .. '":([%-%d%.]+)'))
end

-- Host udostępnia `luna.json_decode`; na starszym hoście wracamy do prostego
-- dopasowania bieżących wartości.
local function json_decode(body)
    if luna and luna.json_decode then
        local ok, value = pcall(luna.json_decode, body)
        if ok and type(value) == "table" then
            return value
        end
    end
    return nil
end

local function current_from_legacy(body)
    local temp = number(body, "temperature_2m")
    if not temp then
        return nil
    end
    return {
        current = {
            temperature_2m = temp,
            apparent_temperature = number(body, "apparent_temperature"),
            relative_humidity_2m = number(body, "relative_humidity_2m"),
            weather_code = tonumber(body:match('"weather_code":(%d+)')),
            wind_speed_10m = number(body, "wind_speed_10m"),
            pressure_msl = number(body, "pressure_msl"),
        },
    }
end

local function geocode(ctx, config_city)
    local city = config_city or (ctx.config or {}).city or "Warszawa"
    city = tostring(city):match("^%s*(.-)%s*$")
    if city == "" then
        return nil
    end
    local lang = (ctx.locale or "en"):sub(1, 2)
    local url = string.format(
        "https://geocoding-api.open-meteo.com/v1/search?name=%s&count=1&language=%s&format=json",
        urlencode(city), urlencode(lang)
    )
    local ok, body = pcall(luna.http_get, url)
    if not ok or type(body) ~= "string" then
        return nil
    end
    local data = json_decode(body)
    local first = data and data.results and data.results[1]
    if first then
        local lat = tonumber(first.latitude)
        local lon = tonumber(first.longitude)
        if lat and lon then
            return lat, lon, first.name
        end
    end
    -- Starszy host bez `luna.json_decode`: pierwszy wynik z surowej odpowiedzi.
    local lat = tonumber(tostring(body):match('"latitude":([%-%d%.]+)'))
    local lon = tonumber(tostring(body):match('"longitude":([%-%d%.]+)'))
    if lat and lon then
        local name = tostring(body):match('"name":"([^"]+)"')
        return lat, lon, name
    end
    return nil
end

local function settings(ctx)
    local config = ctx.config or {}
    local city = tostring(config.city or "Warszawa")
    local lat = tonumber(config.lat) or 52.2297
    local lon = tonumber(config.lon) or 21.0122
    local auto = config.auto_location
    if auto == nil then
        auto = true
    end
    return {
        city = city,
        lat = lat,
        lon = lon,
        auto = auto,
        imperial = config.units == "imperial",
    }
end

local function load_weather(ctx, opts)
    if not luna or not luna.http_get then
        return nil, tr(ctx, "error_network")
    end
    opts = opts or {}
    local cfg = settings(ctx)
    local lat, lon = cfg.lat, cfg.lon
    if cfg.auto and cfg.city ~= "" then
        local glat, glon = geocode(ctx, cfg.city)
        if not glat then
            return { city = cfg.city, imperial = cfg.imperial }, tr(ctx, "error_location")
        end
        lat, lon = glat, glon
    end
    local unit_params = ""
    if cfg.imperial then
        unit_params = "&temperature_unit=fahrenheit&wind_speed_unit=mph"
    end
    local daily_fields =
        "weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,uv_index_max"
    if opts.rich then
        daily_fields = daily_fields .. ",sunrise,sunset,precipitation_sum,wind_gusts_10m_max"
    end
    local days = tonumber(opts.days) or 7
    local url = string.format(
        "https://api.open-meteo.com/v1/forecast?latitude=%.4f&longitude=%.4f"
            .. "&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,pressure_msl"
            .. "&daily=%s&timezone=auto&forecast_days=%d%s",
        lat, lon, daily_fields, days, unit_params
    )
    if opts.hourly then
        url = url .. "&hourly=temperature_2m,precipitation_probability,weather_code"
    end
    local ok, body = pcall(luna.http_get, url)
    if not ok or type(body) ~= "string" then
        return { city = cfg.city, imperial = cfg.imperial }, tr(ctx, "error_connection")
    end
    local data = json_decode(body) or current_from_legacy(body)
    if not data or not data.current then
        return { city = cfg.city, imperial = cfg.imperial }, tr(ctx, "error_api")
    end
    data.city = cfg.city
    data.imperial = cfg.imperial
    return data, nil
end

local function summaries(ctx, data)
    local current = data.current or {}
    local imperial = data.imperial
    local temp_suffix = imperial and "°F" or "°C"
    local wind_suffix = imperial and "mph" or "km/h"
    local code = tonumber(current.weather_code)
    local temp = tonumber(current.temperature_2m)
    local feels = tonumber(current.apparent_temperature)
    local humidity = tonumber(current.relative_humidity_2m)
    local wind = tonumber(current.wind_speed_10m)
    local pressure = tonumber(current.pressure_msl)
    local condition = describe(ctx, code)
    local summary = string.format("%.1f%s · %s", temp or 0, temp_suffix, condition)
    return {
        code = code,
        condition = condition,
        summary = summary,
        feels = feels,
        humidity = humidity,
        wind = wind,
        pressure = pressure,
        temp_suffix = temp_suffix,
        wind_suffix = wind_suffix,
    }
end

local function current_items(ctx, data)
    local info = summaries(ctx, data)
    local items = {}
    if info.feels then
        table.insert(items, {
            label = tr(ctx, "feels"),
            value = string.format("%.1f%s", info.feels, info.temp_suffix),
            icon = asset("img/feels.svg"),
        })
    end
    if info.humidity then
        table.insert(items, {
            label = tr(ctx, "humidity"),
            value = string.format("%d%%", math.floor(info.humidity)),
            icon = asset("img/humidity.svg"),
        })
    end
    if info.wind then
        table.insert(items, {
            label = tr(ctx, "wind"),
            value = string.format("%.0f %s", info.wind, info.wind_suffix),
            icon = asset("img/wind.svg"),
        })
    end
    return items, info
end

function render(ctx)
    if not luna or not luna.http_get then
        return { title = tr(ctx, "title"), error = tr(ctx, "error_network") }
    end
    local data, err = load_weather(ctx)
    if not data then
        return { title = tr(ctx, "title"), error = err }
    end
    if err then
        return { title = tr(ctx, "title"), subtitle = data.city, error = err }
    end
    local items, info = current_items(ctx, data)
    return {
        title = tr(ctx, "title"),
        subtitle = data.city,
        body = info.summary,
        icon = "weather",
        image = condition_icon(info.code),
        accent = "#4aa3ff",
        items = items,
    }
end

-- Indeks dnia tygodnia: 0 = niedziela .. 6 = sobota (algorytm Tomohiko Sakamoto).
local function weekday_index(year, month, day)
    local t = { 0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4 }
    if month < 3 then
        year = year - 1
    end
    return (year + math.floor(year / 4) - math.floor(year / 100) + math.floor(year / 400) + t[month] + day) % 7
end

local function day_label(ctx, date, index)
    local year, month, day = tostring(date or ""):match("(%d+)-(%d+)-(%d+)")
    local date_short = ""
    if day and month then
        date_short = string.format("%02d.%02d", tonumber(day), tonumber(month))
    end
    local prefix
    if index == 1 then
        prefix = tr(ctx, "today")
    elseif index == 2 then
        prefix = tr(ctx, "tomorrow")
    elseif year and month and day then
        local keys = {
            "weekday.sun", "weekday.mon", "weekday.tue", "weekday.wed",
            "weekday.thu", "weekday.fri", "weekday.sat",
        }
        local wd = weekday_index(tonumber(year), tonumber(month), tonumber(day))
        prefix = tr(ctx, keys[wd + 1], "")
    end
    if not prefix or prefix == "" then
        return date_short
    end
    if date_short == "" then
        return prefix
    end
    return prefix .. " " .. date_short
end

local function round0(value)
    local rounded = math.floor(value + 0.5)
    if rounded == 0 then
        return 0
    end
    return rounded
end

local function forecast_rows(ctx, data, limit)
    local rows = {}
    local daily = data.daily or {}
    local times = daily.time or {}
    local codes = daily.weather_code or {}
    local highs = daily.temperature_2m_max or {}
    local lows = daily.temperature_2m_min or {}
    local rain = daily.precipitation_probability_max or {}
    local amounts = daily.precipitation_sum or {}
    for index, date in ipairs(times) do
        if limit and index > limit then
            break
        end
        local code = tonumber(codes[index])
        local high = tonumber(highs[index])
        local low = tonumber(lows[index])
        local chance = tonumber(rain[index])
        local amount = tonumber(amounts[index])
        local detail = describe(ctx, code)
        if chance and chance > 0 then
            detail = detail .. string.format(" · %d%%", math.floor(chance))
        end
        if amount and amount >= 0.1 then
            detail = detail .. string.format(" · %.1f mm", amount)
        end
        local value = ""
        if high and low then
            value = string.format("%d° / %d°", round0(high), round0(low))
        elseif high then
            value = string.format("%d°", round0(high))
        end
        table.insert(rows, {
            label = day_label(ctx, date, index),
            value = value,
            detail = detail,
            icon = condition_icon(code),
        })
    end
    return rows
end

-- Bieżąca godzina z pola `current.time` (już w strefie miasta) — bez `os.date`,
-- bo piaskownica Lua nie udostępnia `os`.
local function current_hour_stamp(data)
    local current = data.current or {}
    local time = current.time
    if type(time) ~= "string" then
        return nil
    end
    local date, hour = time:match("^(%d+%-%d+%-%d+)T(%d+)")
    if not date or not hour then
        return nil
    end
    return string.format("%sT%02d:00", date, tonumber(hour))
end

local function hourly_rows(ctx, data, count)
    local rows = {}
    local hourly = data.hourly or {}
    local times = hourly.time or {}
    local temps = hourly.temperature_2m or {}
    local codes = hourly.weather_code or {}
    local rain = hourly.precipitation_probability or {}
    if #times == 0 then
        return rows
    end
    local start = 1
    local stamp = current_hour_stamp(data)
    if stamp then
        for index, time in ipairs(times) do
            if type(time) == "string" and time >= stamp then
                start = index
                break
            end
        end
    end
    count = tonumber(count) or 24
    for offset = 0, count - 1 do
        local index = start + offset
        local time = times[index]
        if not time then
            break
        end
        local hour = tostring(time):match("T(%d+:%d+)") or tostring(time)
        local temp = tonumber(temps[index])
        local code = tonumber(codes[index])
        local chance = tonumber(rain[index])
        local detail = describe(ctx, code)
        if chance and chance > 0 then
            detail = detail .. string.format(" · %d%%", math.floor(chance))
        end
        local value = ""
        if temp then
            value = string.format("%d°", round0(temp))
        end
        table.insert(rows, {
            label = hour,
            value = value,
            detail = detail,
            icon = condition_icon(code),
        })
    end
    return rows
end

-- Okno szczegółów (pseudo-aplikacja z launchera): prognoza 14-dniowa,
-- godzina po godzinie na najbliższe 24 h oraz dodatkowe dane dnia.
function detail(ctx)
    if not luna or not luna.http_get then
        return { title = tr(ctx, "title"), icon = "weather", error = tr(ctx, "error_network") }
    end
    local data, err = load_weather(ctx, { days = 14, rich = true, hourly = true })
    if not data then
        return { title = tr(ctx, "title"), icon = "weather", error = err }
    end
    if err then
        return {
            title = tr(ctx, "title"),
            subtitle = data.city,
            icon = "weather",
            error = err,
        }
    end
    local items, info = current_items(ctx, data)
    if info.pressure then
        table.insert(items, {
            label = tr(ctx, "pressure"),
            value = string.format("%.0f hPa", info.pressure),
            icon = asset("img/pressure.svg"),
        })
    end
    local daily = data.daily or {}
    local uv = daily.uv_index_max and tonumber(daily.uv_index_max[1])
    if uv then
        table.insert(items, {
            label = tr(ctx, "uv"),
            value = string.format("%.0f", uv),
            icon = asset("img/uv.svg"),
        })
    end
    local gusts = daily.wind_gusts_10m_max and tonumber(daily.wind_gusts_10m_max[1])
    if gusts then
        table.insert(items, {
            label = tr(ctx, "gusts"),
            value = string.format("%.0f %s", gusts, info.wind_suffix),
            icon = asset("img/gust.svg"),
        })
    end
    local precip = daily.precipitation_sum and tonumber(daily.precipitation_sum[1])
    if precip then
        table.insert(items, {
            label = tr(ctx, "precipitation"),
            value = string.format("%.1f mm", precip),
            icon = asset("img/rain_amount.svg"),
        })
    end
    local sunrise = daily.sunrise and daily.sunrise[1]
    if type(sunrise) == "string" then
        table.insert(items, {
            label = tr(ctx, "sunrise"),
            value = sunrise:match("T(%d+:%d+)") or sunrise,
            icon = asset("img/sunrise.svg"),
        })
    end
    local sunset = daily.sunset and daily.sunset[1]
    if type(sunset) == "string" then
        table.insert(items, {
            label = tr(ctx, "sunset"),
            value = sunset:match("T(%d+:%d+)") or sunset,
            icon = asset("img/sunset.svg"),
        })
    end
    local sections = {}
    local hourly = hourly_rows(ctx, data, 24)
    if #hourly > 0 then
        table.insert(sections, {
            title = tr(ctx, "hourly"),
            subtitle = data.city,
            rows = hourly,
        })
    end
    local rows = forecast_rows(ctx, data, 14)
    if #rows > 0 then
        table.insert(sections, {
            title = tr(ctx, "forecast"),
            subtitle = data.city,
            rows = rows,
        })
    end
    return {
        title = tr(ctx, "title"),
        subtitle = data.city,
        body = info.summary,
        icon = "weather",
        image = condition_icon(info.code),
        accent = "#4aa3ff",
        items = items,
        sections = sections,
    }
end
