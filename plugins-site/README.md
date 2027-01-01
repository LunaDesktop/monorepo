# luna.paganlinux.eu — Plugin Registry

Dependency-free Python 3 backend for verified Lua plugins. It handles account
registration with e-mail verification, disposable-address blocking, plugin
upload validation, admin approval and the public catalog consumed by
`luna-plugin` / Luna Store.

## Quick start

```bash
cd plugins-site
python3 luna_plugins_site.py init-db
python3 luna_plugins_site.py create-admin \
  --username admin --email admin@paganlinux.eu --password 'very-strong-password'

LUNA_SITE_DEV=1 python3 luna_plugins_site.py serve --host 127.0.0.1 --port 8080
```

Open `http://127.0.0.1:8080/` for the public catalog, `/register`, `/login`,
`/upload` and `/admin` (pending submissions: approve/reject).

The pages reuse the libLuna site shell and design tokens from
`/assets/styles.css`, `/assets/app.js`, `/assets/icons.svg` and
`/assets/luna.svg` (served by the main `luna.paganlinux.eu` site), so the
registry matches the project's theme, accent colour and light/dark switch.

Run the end-to-end tests (stdlib `unittest`, in-process server + temp SQLite):

```bash
cd plugins-site
python3 -m unittest test_site -v
```

With `LUNA_SITE_DEV=1` the registration API returns `verify_url` (useful for
local testing). Production must send real e-mail via SMTP.

## Environment

| Variable | Default | Meaning |
|---|---|---|
| `LUNA_SITE_DATA` | `./data` | data directory |
| `LUNA_SITE_DB` | `$DATA/registry.sqlite3` | SQLite database |
| `LUNA_SITE_STORAGE` | `$DATA/storage` | pending/approved archives |
| `LUNA_SITE_PUBLIC_URL` | `https://luna.paganlinux.eu` | canonical base URL in links |
| `LUNA_SITE_SMTP_HOST` | empty | SMTP host; when disabled/empty, delivery falls back to local `sendmail` (or logs the link in dev) |
| `LUNA_SITE_SMTP_PORT` | `587` | SMTP port |
| `LUNA_SITE_SMTP_USER` | empty | SMTP login |
| `LUNA_SITE_SMTP_PASSWORD` | empty | SMTP password |
| `LUNA_SITE_SMTP_STARTTLS` | `1` | use STARTTLS |
| `LUNA_SITE_SMTP_FROM` | `Luna Plugins <plugins@luna.paganlinux.eu>` | sender |
| `LUNA_SITE_DEV` | `0` | return verification links in API responses |
| `LUNA_SITE_DISPOSABLE_FILE` | empty | extra disposable domains (one per line) |
| `LUNA_SITE_BASE_PATH` | empty | mount under a prefix, e.g. `/plugins` on `luna.paganlinux.eu` |
| `LUNA_SITE_KEY_FILE` | `$DATA/secret.key` | master key for encrypting e-mail addresses at rest (created with mode `0600`; back it up — losing it makes stored e-mails unreadable) |

## Nginx (example)

```nginx
server {
    listen 443 ssl http2;
    server_name luna.paganlinux.eu;
    client_max_body_size 10m;

    location / {
        proxy_pass http://127.0.0.1:8080;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }
}
```

### Mounting under `/plugins` on an existing site

Set `LUNA_SITE_BASE_PATH=/plugins` and proxy the prefix plus the public API:

```nginx
location = /plugins { return 301 /plugins/; }
location ^~ /plugins/ {
    proxy_pass http://127.0.0.1:8080;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
    client_max_body_size 10m;
}
location = /api/v1/plugins.json {
    proxy_pass http://127.0.0.1:8080/plugins/api/v1/plugins.json;
}
location = /api/v1/categories.json {
    proxy_pass http://127.0.0.1:8080/plugins/api/v1/categories.json;
}
location ^~ /api/v1/plugins/ {
    rewrite ^/api/(.*)$ /plugins/api/$1 break;
    proxy_pass http://127.0.0.1:8080;
}
```

Do not expose the service without HTTPS — session tokens travel in
`Authorization: Bearer` headers. Run it as an unprivileged user with
`StateDirectory=luna-plugins` / writable `LUNA_SITE_DATA`.

Ready-to-copy production files (systemd unit + nginx snippet for `/plugins` on
`luna.paganlinux.eu`) live in [`deploy/`](deploy/). The unit keeps
`NoNewPrivileges=false` and writable postfix spool paths because the local
`sendmail` fallback uses the setgid `postdrop` helper.

## Plugin upload contract

`POST /api/plugins` with `Authorization: Bearer <session-token>` and
`Content-Type: application/gzip` or `application/zip`:

- body: `.tar.gz` or `.zip` with `plugin.json` and the Lua entry file
  (e.g. `main.lua`); uploaded ZIP archives are normalized server-side to a
  canonical `.tar.gz` so `luna-plugin` / Store need only one format,
- max archive 8 MiB, max unpacked 16 MiB, max 256 files, max 2 MiB per file,
- no absolute paths, `..`, symlinks, hard links, devices or FIFOs,
- `plugin.json`: `id` (`[a-z0-9][a-z0-9._-]*`), `name`, `version`, `entry`,
  non-empty `placements`, `category` in `Widgets/System/Media/Productivity/Development/Other`,
  `permissions` subset of `network`/`system`, `api = 1`,
- optional `network_hosts` (list of up to 16 host patterns like `api.example.com`
  or `*.example.com`; requires the `network` permission, no scheme/path/port),
- Lua sources are scanned: comments and string literals are ignored, then code
  using `os.`, `io.`, `package.`, `debug.`, `require(`, `dofile(`, `loadfile(`,
  `loadstring(`, `load(`, `collectgarbage(` or `string.dump` is rejected,
- optional `pseudo_app` (`true` registers a launcher pseudo-app that opens the
  plugin's detail window) and `app_icon` (icon hint), preserved in the catalog,
- optional `images`: up to 8 relative paths with `.png`/`.jpg`/`.jpeg`/`.webp`/`.gif`
  (served from the approved archive at
  `/api/v1/plugins/<id>/<version>/<image>` and exposed as `image_urls`),
- optional `settings`: schema `[{key, type: text|number|bool|select, label,
  label_key?, description?, description_key?, default?, options?, min?, max?,
  step?, unit?}]` validated server-side and rendered by Luna Settings,
- optional `style`: default widget style (`accent` `#rrggbb`, `compact`,
  `show_title`, `show_subtitle`, `show_body`, `show_items`, `show_progress`),
  preserved in the catalog and overridable by users.

Submissions start as `pending`. An administrator approves or rejects them
(and can ban/unban users, remove published plugins, change registration
settings and inspect the audit log) from `/plugins/admin`:

```bash
curl -X POST -H "Authorization: Bearer $ADMIN_TOKEN" \
     -H "Content-Type: application/json" -d '{}' \
     https://luna.paganlinux.eu/api/admin/submissions/1/approve
```

Approved plugins appear in `GET /api/v1/plugins.json` and are downloadable from
`/api/v1/plugins/<id>/<version>.tar.gz`. Each catalog entry includes `sha256`.

## Registration / verification

1. `POST /api/register` (`accept_terms: true` required) → account is created
   unverified and a 24 h link is e-mailed (`GET /verify?token=...` sets
   `verified = 1`). The form links to `/terms` and `/privacy`.
2. `POST /api/resend` sends a new link.
3. `POST /api/login` returns a Bearer token/cookie usable for uploads and
   (for `role = admin`) moderation endpoints.
4. Temporary e-mail domains: built-in list + optional
   `LUNA_SITE_DISPOSABLE_FILE` (one domain per line; subdomains are blocked too).
   Addresses with `+` aliases on disposable domains are rejected because the
   domain is checked.
5. E-mail addresses are encrypted at rest (`enc:v1:...`) with a keyed HMAC index
   for lookups; passwords are stored as PBKDF2-SHA256 hashes. The legacy
   plaintext migration runs automatically on startup. Logs never contain
   e-mail addresses.

## API summary

| Method | Path | Auth | Description |
|---|---|---|---|
| GET | `/api/v1/plugins.json` | — | public approved catalog (`luna-plugin` / Store) |
| GET | `/api/v1/categories.json` | — | categories |
| GET | `/api/v1/settings` | — | public registration settings |
| GET | `/api/v1/plugins/<id>/<version>.tar.gz` | — | download archive |
| GET | `/api/v1/plugins/<id>/<version>/<image>` | — | declared preview image |
| POST | `/api/register` | — | `{username,email,password,language,accept_terms:true}` |
| GET | `/verify?token=...` | — | confirm e-mail |
| POST | `/api/resend` | — | `{email}` |
| POST | `/api/login` | — | `{username|email,password}` |
| POST | `/api/logout` | Bearer | invalidate session |
| GET | `/api/me` | Bearer | current user |
| POST | `/api/plugins` | Bearer + verified | upload `.tar.gz` |
| GET | `/api/admin/overview` | admin | stats, users, published plugins, logs and settings |
| GET | `/api/admin/settings` | admin | registration settings |
| POST | `/api/admin/settings` | admin | update `registration_enabled`, `require_email_verification`, `block_disposable_emails` |
| GET | `/api/admin/logs?limit=100` | admin | audit log |
| GET | `/api/admin/submissions?status=pending` | admin | moderation queue |
| POST | `/api/admin/submissions/<id>/approve` | admin | publish |
| POST | `/api/admin/submissions/<id>/reject` | admin | reject |
| POST | `/api/admin/plugins/<id>/<version>/remove` | admin | remove a published plugin |
| POST | `/api/admin/users/<id>/ban` | admin | ban a user (invalidates sessions) |
| POST | `/api/admin/users/<id>/unban` | admin | lift a ban |

All JSON responses are UTF-8. The catalog is in the same shape expected by
`libluna-plugins` (`Manifest` fields + `download_url`, `image_urls`, `sha256`,
`size`, `approved_at`). Public HTML pages include `/terms` and `/privacy`.
