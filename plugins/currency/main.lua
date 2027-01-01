-- Kursy walut NBP (tabela A) — widżet i tabela szczegółów.
-- Dane: https://api.nbp.pl (bez klucza API).
-- Uprawnienie: `network`, zawężone do `api.nbp.pl` przez `network_hosts`.
-- Waluty wybiera się w Ustawieniach (`codes`, np. "EUR,USD,CHF,GBP").

local NBP_URL = "https://api.nbp.pl/api/exchangerates/tables/A/?format=json"
local DEFAULT_CODES = "EUR,USD,CHF,GBP"

local function tr(ctx, key, fallback)
    local t = ctx.i18n or {}
    return t[key] or fallback or key
end

local function configured_codes(ctx)
    local raw = tostring((ctx.config or {}).codes or DEFAULT_CODES)
    local list, seen = {}, {}
    for item in raw:gmatch("[^,;%s]+") do
        local code = item:upper()
        if code ~= "" and not seen[code] and #list < 8 then
            seen[code] = true
            table.insert(list, code)
        end
    end
    if #list == 0 then
        for code in DEFAULT_CODES:gmatch("[^,]+") do
            table.insert(list, code)
        end
    end
    return list
end

local function fmt_mid(mid)
    local value = tonumber(mid) or 0
    if value >= 100 then
        return string.format("%.2f", value)
    end
    if value >= 1 then
        return string.format("%.4f", value)
    end
    return string.format("%.6f", value)
end

local function parse_rates(body, codes)
    local table_no, effective = nil, nil
    local rates = {}
    local decoded = nil
    if luna and luna.json_decode then
        local ok, value = pcall(luna.json_decode, body)
        if ok and type(value) == "table" then
            decoded = value
        end
    end
    if decoded then
        local info = decoded[1] or decoded
        table_no = info.no and tostring(info.no) or nil
        effective = info.effectiveDate and tostring(info.effectiveDate) or nil
        for _, entry in ipairs(info.rates or {}) do
            local code = tostring(entry.code or ""):upper()
            if code ~= "" then
                rates[code] = {
                    mid = tonumber(entry.mid),
                    name = entry.currency and tostring(entry.currency) or "",
                }
            end
        end
    else
        -- Starszy host bez `luna.json_decode`: pierwsze dopasowania z JSON.
        local text = tostring(body)
        table_no = text:match('"no":"([^"]+)"')
        effective = text:match('"effectiveDate":"([^"]+)"')
        for _, code in ipairs(codes) do
            local mid = text:match('"code":"' .. code .. '","mid":([%d%.]+)')
            if mid then
                rates[code] = { mid = tonumber(mid), name = "" }
            end
        end
    end
    return table_no, effective, rates
end

local function load_rates(ctx)
    if not luna or not luna.http_get then
        return nil, tr(ctx, "error_network")
    end
    local codes = configured_codes(ctx)
    local ok, body = pcall(luna.http_get, NBP_URL)
    if not ok or type(body) ~= "string" then
        return nil, tr(ctx, "error_connection")
    end
    local table_no, effective, rates = parse_rates(body, codes)
    if not table_no and next(rates) == nil then
        return nil, tr(ctx, "error_api")
    end
    return {
        codes = codes,
        table_no = table_no or "",
        effective_date = effective or "",
        rates = rates,
    }, nil
end

local function ordered_entries(info)
    local entries = {}
    for _, code in ipairs(info.codes or {}) do
        local rate = info.rates and info.rates[code]
        if rate and rate.mid then
            table.insert(entries, {
                code = code,
                mid = rate.mid,
                name = rate.name or "",
            })
        end
    end
    return entries
end

local function summary_line(entries)
    local parts = {}
    for index, entry in ipairs(entries) do
        if index > 3 then
            break
        end
        table.insert(parts, string.format("%s %s", entry.code, fmt_mid(entry.mid)))
    end
    return table.concat(parts, " · ")
end

function render(ctx)
    local info, err = load_rates(ctx)
    if not info then
        return { title = tr(ctx, "title"), icon = "currency", error = err }
    end
    local entries = ordered_entries(info)
    if #entries == 0 then
        return {
            title = tr(ctx, "title"),
            subtitle = info.effective_date,
            icon = "currency",
            error = tr(ctx, "empty"),
        }
    end
    local items = {}
    for _, entry in ipairs(entries) do
        table.insert(items, {
            label = entry.code,
            value = fmt_mid(entry.mid) .. " zł",
        })
    end
    return {
        title = tr(ctx, "title"),
        subtitle = info.effective_date,
        body = summary_line(entries),
        icon = "currency",
        items = items,
    }
end

function detail(ctx)
    local info, err = load_rates(ctx)
    if not info then
        return { title = tr(ctx, "title"), icon = "currency", error = err }
    end
    local entries = ordered_entries(info)
    if #entries == 0 then
        return {
            title = tr(ctx, "title"),
            subtitle = info.effective_date,
            icon = "currency",
            error = tr(ctx, "empty"),
        }
    end
    local items = {
        { label = tr(ctx, "table"), value = info.table_no ~= "" and info.table_no or "A" },
        { label = tr(ctx, "effective_date"), value = info.effective_date ~= "" and info.effective_date or "—" },
    }
    local rows = {}
    for _, entry in ipairs(entries) do
        local detail_text = entry.name
        if detail_text == "" then
            detail_text = string.format(
                "1 %s = %s PLN",
                entry.code,
                fmt_mid(entry.mid)
            )
        end
        table.insert(rows, {
            label = entry.code,
            value = fmt_mid(entry.mid) .. " zł",
            detail = detail_text,
        })
    end
    return {
        title = tr(ctx, "title"),
        subtitle = info.effective_date,
        body = summary_line(entries),
        icon = "currency",
        items = items,
        sections = {
            {
                title = tr(ctx, "rates"),
                subtitle = info.effective_date,
                rows = rows,
            },
        },
    }
end
