-- Zasoby systemu — CPU, GPU, RAM, dyski i sieć (odczyt tylko do odczytu).
-- Dane pochodzą z `luna.system()` (uprawnienie `system` w manifeście):
-- libLuna czyta /proc, /sys i statvfs; wtyczka nie ma dostępu do plików.
-- Widżet pokazuje skrót, a okno szczegółów (pseudo-aplikacja) pełny podział.

local function tr(ctx, key, fallback)
    local t = ctx.i18n or {}
    return t[key] or fallback or key
end

local function sysinfo()
    if luna and luna.system then
        local ok, value = pcall(luna.system)
        if ok and type(value) == "table" then
            return value
        end
    end
    return nil
end

local function fmt_bytes(bytes)
    local value = tonumber(bytes) or 0
    local units = { "B", "KB", "MB", "GB", "TB" }
    local index = 1
    while value >= 1024 and index < #units do
        value = value / 1024
        index = index + 1
    end
    if index == 1 then
        return string.format("%d %s", math.floor(value + 0.5), units[index])
    end
    if value >= 100 then
        return string.format("%.0f %s", value, units[index])
    end
    return string.format("%.1f %s", value, units[index])
end

local function fmt_rate(bytes_per_sec)
    return fmt_bytes(bytes_per_sec) .. "/s"
end

local function fmt_percent(value)
    if type(value) ~= "number" then
        return "—"
    end
    return string.format("%d%%", math.floor(value + 0.5))
end

local function fmt_temp(value)
    if type(value) ~= "number" then
        return nil
    end
    return string.format("%.1f°C", value)
end

local function fmt_uptime(ctx, secs)
    secs = tonumber(secs) or 0
    local days = math.floor(secs / 86400)
    local hours = math.floor((secs % 86400) / 3600)
    local minutes = math.floor((secs % 3600) / 60)
    local day = tr(ctx, "unit_day", "d")
    local hour = tr(ctx, "unit_hour", "h")
    local minute = tr(ctx, "unit_min", "min")
    if days > 0 then
        return string.format("%d %s %d %s", days, day, hours, hour)
    end
    if hours > 0 then
        return string.format("%d %s %d %s", hours, hour, minutes, minute)
    end
    return string.format("%d %s", minutes, minute)
end

local function root_disk(info)
    for _, disk in ipairs(info.disks or {}) do
        if disk.mount == "/" then
            return disk
        end
    end
    local disks = info.disks or {}
    return disks[1]
end

local function gpu_list(info)
    return info.gpu or {}
end

local function gpu_summary(ctx, gpu)
    if not gpu then
        return nil
    end
    if type(gpu.busy_percent) == "number" then
        return fmt_percent(gpu.busy_percent)
    end
    return gpu.name
end

local function load_text(cpu)
    return string.format(
        "%.2f · %.2f · %.2f",
        tonumber(cpu.load1) or 0,
        tonumber(cpu.load5) or 0,
        tonumber(cpu.load15) or 0
    )
end

local function net_rates_text(net)
    local rx = fmt_rate(net.rx_rate or 0)
    local tx = fmt_rate(net.tx_rate or 0)
    return string.format("↓ %s ↑ %s", rx, tx)
end

function render(ctx)
    local info = sysinfo()
    if not info then
        return { title = tr(ctx, "title"), icon = "system", error = tr(ctx, "error_system") }
    end
    local cpu = info.cpu or {}
    local mem = info.memory or {}
    local net = info.network or {}
    local gpu = gpu_list(info)[1]
    local cpu_pct = tonumber(cpu.percent)
    local mem_pct = tonumber(mem.percent) or 0
    local body = string.format(
        "%s %s · %s %s",
        tr(ctx, "cpu", "CPU"),
        fmt_percent(cpu_pct),
        tr(ctx, "memory", "RAM"),
        fmt_percent(mem_pct)
    )
    local items = {}
    local temp = fmt_temp(cpu.temperature_c)
    if temp then
        table.insert(items, { label = tr(ctx, "temperature"), value = temp })
    end
    if gpu then
        local gpu_value = gpu_summary(ctx, gpu)
        if gpu_value then
            table.insert(items, { label = tr(ctx, "gpu"), value = gpu_value })
        end
    end
    local disk = root_disk(info)
    if disk then
        table.insert(items, {
            label = disk.mount or tr(ctx, "disks"),
            value = string.format(
                "%s / %s (%s)",
                fmt_bytes(disk.used_bytes),
                fmt_bytes(disk.total_bytes),
                fmt_percent(disk.percent)
            ),
        })
    end
    local net_text = net_rates_text(net)
    if net_text then
        table.insert(items, { label = tr(ctx, "network"), value = net_text })
    end
    local progress = (cpu_pct or mem_pct) / 100.0
    if progress < 0 then
        progress = 0
    elseif progress > 1 then
        progress = 1
    end
    return {
        title = tr(ctx, "title"),
        subtitle = info.hostname or "",
        body = body,
        icon = "system",
        progress = progress,
        items = items,
    }
end

local function cpu_rows(ctx, info)
    local cpu = info.cpu or {}
    local rows = {}
    if cpu.model and cpu.model ~= "" then
        table.insert(rows, {
            label = tr(ctx, "model"),
            value = cpu.model,
            detail = string.format("%d %s", tonumber(cpu.cores) or 0, tr(ctx, "cores")),
        })
    end
    table.insert(rows, {
        label = tr(ctx, "usage"),
        value = fmt_percent(cpu.percent),
        detail = string.format("%s: %s", tr(ctx, "load"), load_text(cpu)),
    })
    local temp = fmt_temp(cpu.temperature_c)
    if temp then
        table.insert(rows, {
            label = tr(ctx, "temperature"),
            value = temp,
        })
    end
    return rows
end

local function memory_rows(ctx, info)
    local mem = info.memory or {}
    local rows = {}
    table.insert(rows, {
        label = tr(ctx, "memory"),
        value = string.format("%s / %s", fmt_bytes(mem.used_bytes), fmt_bytes(mem.total_bytes)),
        detail = string.format(
            "%s · %s %s",
            fmt_percent(mem.percent),
            tr(ctx, "free", "free"),
            fmt_bytes(mem.available_bytes)
        ),
    })
    if (tonumber(mem.swap_total_bytes) or 0) > 0 then
        table.insert(rows, {
            label = tr(ctx, "swap"),
            value = string.format(
                "%s / %s",
                fmt_bytes(mem.swap_used_bytes),
                fmt_bytes(mem.swap_total_bytes)
            ),
            detail = fmt_percent(mem.swap_percent),
        })
    end
    return rows
end

local function disk_rows(info)
    local rows = {}
    for _, disk in ipairs(info.disks or {}) do
        table.insert(rows, {
            label = disk.mount or "?",
            value = string.format(
                "%s / %s",
                fmt_bytes(disk.used_bytes),
                fmt_bytes(disk.total_bytes)
            ),
            detail = string.format(
                "%s · %s · %s",
                fmt_percent(disk.percent),
                disk.filesystem or "",
                disk.device or ""
            ),
        })
    end
    return rows
end

local function network_rows(ctx, info)
    local net = info.network or {}
    local rows = {}
    table.insert(rows, {
        label = tr(ctx, "total"),
        value = string.format("↓ %s ↑ %s", fmt_rate(net.rx_rate or 0), fmt_rate(net.tx_rate or 0)),
        detail = string.format(
            "↓ %s ↑ %s",
            fmt_bytes(net.rx_bytes),
            fmt_bytes(net.tx_bytes)
        ),
    })
    for _, iface in ipairs(net.interfaces or {}) do
        table.insert(rows, {
            label = iface.name or tr(ctx, "interface"),
            value = string.format(
                "↓ %s ↑ %s",
                fmt_rate(iface.rx_rate or 0),
                fmt_rate(iface.tx_rate or 0)
            ),
            detail = string.format(
                "↓ %s ↑ %s",
                fmt_bytes(iface.rx_bytes),
                fmt_bytes(iface.tx_bytes)
            ),
        })
    end
    return rows
end

local function gpu_rows(ctx, info)
    local rows = {}
    for _, gpu in ipairs(gpu_list(info)) do
        local detail = {}
        if gpu.memory_total_bytes and tonumber(gpu.memory_total_bytes) > 0 then
            table.insert(
                detail,
                string.format(
                    "%s %s / %s",
                    tr(ctx, "vram"),
                    fmt_bytes(gpu.memory_used_bytes or 0),
                    fmt_bytes(gpu.memory_total_bytes)
                )
            )
        end
        local temp = fmt_temp(gpu.temperature_c)
        if temp then
            table.insert(detail, temp)
        end
        local label = tr(ctx, "gpu", "GPU")
        local value = gpu.name or gpu.pci or "GPU"
        if type(gpu.busy_percent) == "number" then
            label = gpu.name or label
            value = fmt_percent(gpu.busy_percent)
        end
        if #detail == 0 then
            table.insert(detail, gpu.driver or gpu.vendor or "")
        end
        table.insert(rows, {
            label = label,
            value = value,
            detail = table.concat(detail, " · "),
        })
    end
    return rows
end

function detail(ctx)
    local info = sysinfo()
    if not info then
        return { title = tr(ctx, "title"), icon = "system", error = tr(ctx, "error_system") }
    end
    local cpu = info.cpu or {}
    local mem = info.memory or {}
    local net = info.network or {}
    local items = {}
    table.insert(items, {
        label = tr(ctx, "usage"),
        value = fmt_percent(cpu.percent),
        icon = nil,
    })
    table.insert(items, {
        label = tr(ctx, "load"),
        value = load_text(cpu),
    })
    local temp = fmt_temp(cpu.temperature_c)
    if temp then
        table.insert(items, { label = tr(ctx, "temperature"), value = temp })
    end
    table.insert(items, {
        label = tr(ctx, "memory"),
        value = string.format("%s / %s", fmt_bytes(mem.used_bytes), fmt_bytes(mem.total_bytes)),
    })
    table.insert(items, { label = tr(ctx, "network"), value = net_rates_text(net) })
    table.insert(items, { label = tr(ctx, "uptime"), value = fmt_uptime(ctx, info.uptime_secs) })

    local sections = {}
    local function add(title, rows)
        if #rows > 0 then
            table.insert(sections, {
                title = title,
                subtitle = info.hostname or "",
                rows = rows,
            })
        end
    end
    add(tr(ctx, "processor"), cpu_rows(ctx, info))
    add(tr(ctx, "memory"), memory_rows(ctx, info))
    add(tr(ctx, "disks"), disk_rows(info))
    add(tr(ctx, "network"), network_rows(ctx, info))
    add(tr(ctx, "gpu"), gpu_rows(ctx, info))

    local cpu_pct = tonumber(cpu.percent)
    local mem_pct = tonumber(mem.percent) or 0
    local progress = (cpu_pct or mem_pct) / 100.0
    if progress < 0 then
        progress = 0
    elseif progress > 1 then
        progress = 1
    end
    return {
        title = tr(ctx, "title"),
        subtitle = info.hostname or "",
        body = string.format(
            "%s %s · %s %s",
            tr(ctx, "cpu", "CPU"),
            fmt_percent(cpu_pct),
            tr(ctx, "memory", "RAM"),
            fmt_percent(mem_pct)
        ),
        icon = "system",
        progress = progress,
        items = items,
        sections = sections,
    }
end
