#!/usr/bin/env python3
"""Luna Plugin Registry — luna.paganlinux.eu

Single-file, dependency-free (Python 3 stdlib) backend for the verified Lua
plugin registry. It provides:

* registration/login with e-mail verification links,
* a disposable/temporary e-mail domain blocklist,
* plugin archive upload (`.tar.gz` with `plugin.json` + Lua entry),
* admin moderation (approve/reject) with a small `/admin` panel,
* public catalog (`/api/v1/plugins.json`) consumed by Luna Store / luna-plugin,
* signed-off plugin downloads and category filtering.

Run:
    LUNA_SITE_SMTP_HOST=... LUNA_SITE_SMTP_FROM=... \
    python3 luna_plugins_site.py serve --host 127.0.0.1 --port 8080

Create an admin account:
    python3 luna_plugins_site.py create-admin --username admin \
        --email admin@paganlinux.eu --password '...'

Configuration (environment variables):
    LUNA_SITE_DATA           data directory (default: ./data next to this file)
    LUNA_SITE_DB             SQLite path (default: $LUNA_SITE_DATA/registry.sqlite3)
    LUNA_SITE_STORAGE        archive directory (default: $LUNA_SITE_DATA/storage)
    LUNA_SITE_PUBLIC_URL     public base URL (default: https://luna.paganlinux.eu)
    LUNA_SITE_SMTP_HOST      SMTP server (empty = log verification links only)
    LUNA_SITE_SMTP_PORT      SMTP port (default 587)
    LUNA_SITE_SMTP_USER      SMTP user (optional)
    LUNA_SITE_SMTP_PASSWORD  SMTP password (optional)
    LUNA_SITE_SMTP_STARTTLS  "1" (default) or "0"
    LUNA_SITE_SMTP_FROM      sender address
    LUNA_SITE_DEV            "1" = return verification link in API response
    LUNA_SITE_DISPOSABLE_FILE optional extra blocklist (one domain per line)
"""

from __future__ import annotations

import argparse
import hashlib
import hmac
import html
import io
import json
import os
import re
import secrets
import shutil
import sqlite3
import subprocess
import sys
import tarfile
import threading
import time
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
from email.message import EmailMessage
from http import cookies
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any, Optional
from urllib.parse import parse_qs, quote, urlparse

PLUGIN_API = 1
PLACEMENTS = {
    "desktop",
    "panel",
    "popup-calendar",
    "popup-settings",
    "popup-quick",
    "popup-notifications",
}
PERMISSIONS = {"network"}
CATEGORIES = {"Widgets", "System", "Media", "Productivity", "Development", "Other"}
ID_RE = re.compile(r"^[a-z0-9][a-z0-9._-]{0,63}$")
VERSION_RE = re.compile(r"^[0-9A-Za-z][0-9A-Za-z.+_-]{0,31}$")
EMAIL_RE = re.compile(r"^[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+$")
USER_RE = re.compile(r"^[a-z0-9][a-z0-9_.-]{2,31}$")

MAX_ARCHIVE_BYTES = 8 * 1024 * 1024
MAX_UNPACKED_BYTES = 16 * 1024 * 1024
MAX_ARCHIVE_FILES = 256
MAX_FILE_BYTES = 2 * 1024 * 1024
PBKDF2_ITERATIONS = 240_000
SESSION_DAYS = 30

# Common temporary/disposable e-mail providers. Operators can extend this list
# with LUNA_SITE_DISPOSABLE_FILE without touching the code.
DISPOSABLE_DOMAINS = {
    "0-mail.com", "10minutemail.com", "10minutemail.net", "20minutemail.com",
    "33mail.com", "anonbox.net", "burnermail.io", "byom.de", "cool.fr.nf",
    "correo.blogos.net", "curlmail.co", "deadaddress.com", "discard.email",
    "discardmail.com", "dispostable.com", "dodgemail.de", "drdrb.com",
    "einrot.com", "emailondeck.com", "emailfake.com", "emailsin.net",
    "fakeinbox.com", "fakemail.net", "filzmail.com", "fleckens.hu",
    "getairmail.com", "getnada.com", "getonemail.com", "gishpuppy.com",
    "guerrillamail.com", "guerrillamail.net", "guerrillamail.org",
    "guerrillamailblock.com", "gustr.com", "harakirimail.com", "hidemail.de",
    "incognitomail.com", "jetable.com", "jourrapide.com", "kasmail.com",
    "klassmaster.com", "linshiyouxiang.net", "lookugly.com", "m4ilweb.info",
    "mail-temp.com", "mail.tm", "mailcatch.com", "maildrop.cc", "mailinator.com",
    "mailinator.net", "mailinator2.com", "mailnesia.com", "mailnull.com",
    "mailscrap.com", "mailtemp.info", "meltmail.com", "mintemail.com",
    "mohmal.com", "mytrashmail.com", "nobulk.com", "nomail.xl.cx",
    "nospamfor.us", "notmailinator.com", "nowmymail.com", "objectmail.com",
    "obobbo.com", "oneoffemail.com", "onewaymail.com", "pookmail.com",
    "proxymail.eu", "punkass.com", "rcpt.at", "recyclemail.dk",
    "rhyta.com", "safe-mail.net", "sharklasers.com", "shieldedmail.com",
    "spam4.me", "spambox.us", "spamgourmet.com", "spamherelots.com",
    "spamhereplease.com", "spamspot.com", "spamthis.co.uk", "superrito.com",
    "temp-mail.io", "temp-mail.org", "tempail.com", "tempalias.com",
    "tempe-mail.com", "tempemail.co", "tempemail.com", "tempemail.net",
    "tempinbox.com", "tempmail.com", "tempmail.net", "tempmail.org",
    "tempr.email", "throwawaymail.com", "tmail.ws", "tmpmail.net",
    "tmpmail.org", "trash-mail.com", "trash-mail.de", "trashmail.com",
    "trashmail.de", "trashmail.net", "trashmail.org", "trbvm.com",
    "wegwerfmail.de", "wegwerfmail.net", "whyspam.me", "willhackforfood.biz",
    "yopmail.com", "yopmail.fr", "yopmail.net", "zenbytemist.com",
}


def now_utc() -> datetime:
    return datetime.now(timezone.utc)


def iso(dt: datetime) -> str:
    return dt.astimezone(timezone.utc).isoformat().replace("+00:00", "Z")


def parse_iso(value: str) -> datetime:
    return datetime.fromisoformat(value.replace("Z", "+00:00"))


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def password_hash(password: str, salt: bytes) -> str:
    digest = hashlib.pbkdf2_hmac("sha256", password.encode("utf-8"), salt, PBKDF2_ITERATIONS)
    return digest.hex()


def clean_text(value: Any, limit: int = 4096) -> str:
    if not isinstance(value, str):
        return ""
    value = "".join(ch for ch in value if ch == "\n" or ch == "\t" or ord(ch) >= 32)
    return value[:limit].strip()


@dataclass
class SiteConfig:
    data_dir: Path
    db_path: Path
    storage_dir: Path
    public_url: str
    smtp_host: str = ""
    smtp_port: int = 587
    smtp_user: str = ""
    smtp_password: str = ""
    smtp_starttls: bool = True
    smtp_from: str = "Luna Plugins <plugins@luna.paganlinux.eu>"
    dev: bool = False
    disposable_file: Optional[Path] = None
    # np. "/plugins" gdy serwis jest podpięty pod istniejącą stronę.
    base_path: str = ""

    @classmethod
    def from_env(cls) -> "SiteConfig":
        here = Path(__file__).resolve().parent
        data_dir = Path(os.environ.get("LUNA_SITE_DATA", here / "data"))
        raw_base = os.environ.get("LUNA_SITE_BASE_PATH", "").strip().strip("/")
        return cls(
            data_dir=data_dir,
            db_path=Path(os.environ.get("LUNA_SITE_DB", data_dir / "registry.sqlite3")),
            storage_dir=Path(os.environ.get("LUNA_SITE_STORAGE", data_dir / "storage")),
            public_url=os.environ.get("LUNA_SITE_PUBLIC_URL", "https://luna.paganlinux.eu").rstrip("/"),
            smtp_host=os.environ.get("LUNA_SITE_SMTP_HOST", ""),
            smtp_port=int(os.environ.get("LUNA_SITE_SMTP_PORT", "587")),
            smtp_user=os.environ.get("LUNA_SITE_SMTP_USER", ""),
            smtp_password=os.environ.get("LUNA_SITE_SMTP_PASSWORD", ""),
            smtp_starttls=os.environ.get("LUNA_SITE_SMTP_STARTTLS", "1") != "0",
            smtp_from=os.environ.get("LUNA_SITE_SMTP_FROM", "Luna Plugins <plugins@luna.paganlinux.eu>"),
            dev=os.environ.get("LUNA_SITE_DEV", "") == "1",
            disposable_file=Path(os.environ["LUNA_SITE_DISPOSABLE_FILE"])
            if os.environ.get("LUNA_SITE_DISPOSABLE_FILE")
            else None,
            base_path=f"/{raw_base}" if raw_base else "",
        )

    def public_base(self) -> str:
        return self.public_url.rstrip("/") + self.base_path

    def url(self, path: str) -> str:
        return f"{self.public_base()}/{path.lstrip('/')}"


class SiteError(Exception):
    def __init__(self, message: str, status: int = 400):
        super().__init__(message)
        self.status = status


class Registry:
    def __init__(self, config: SiteConfig):
        self.config = config
        for directory in (config.data_dir, config.db_path.parent, config.storage_dir):
            directory.mkdir(parents=True, exist_ok=True)
        (config.storage_dir / "pending").mkdir(parents=True, exist_ok=True)
        (config.storage_dir / "approved").mkdir(parents=True, exist_ok=True)
        self._lock = threading.Lock()
        self._disposable_extra: Optional[set[str]] = None
        self.init_db()

    def connect(self) -> sqlite3.Connection:
        conn = sqlite3.connect(self.config.db_path, timeout=15)
        conn.row_factory = sqlite3.Row
        conn.execute("PRAGMA foreign_keys = ON")
        return conn

    def init_db(self) -> None:
        with self.connect() as conn:
            conn.executescript(
                """
                CREATE TABLE IF NOT EXISTS users (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    username TEXT NOT NULL UNIQUE,
                    email TEXT NOT NULL UNIQUE,
                    pw_salt TEXT NOT NULL,
                    pw_hash TEXT NOT NULL,
                    role TEXT NOT NULL DEFAULT 'user',
                    language TEXT NOT NULL DEFAULT 'pl',
                    verified INTEGER NOT NULL DEFAULT 0,
                    verify_token_hash TEXT,
                    verify_expires TEXT,
                    created_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS sessions (
                    token_hash TEXT PRIMARY KEY,
                    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                    expires_at TEXT NOT NULL,
                    created_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS submissions (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    uploader_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                    plugin_id TEXT NOT NULL,
                    version TEXT NOT NULL,
                    manifest_json TEXT NOT NULL,
                    sha256 TEXT NOT NULL,
                    size INTEGER NOT NULL,
                    archive_name TEXT NOT NULL,
                    status TEXT NOT NULL DEFAULT 'pending',
                    note TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL,
                    reviewed_by INTEGER,
                    reviewed_at TEXT
                );
                CREATE TABLE IF NOT EXISTS approved_plugins (
                    plugin_id TEXT NOT NULL,
                    version TEXT NOT NULL,
                    manifest_json TEXT NOT NULL,
                    sha256 TEXT NOT NULL,
                    size INTEGER NOT NULL,
                    archive_name TEXT NOT NULL,
                    approved_at TEXT NOT NULL,
                    PRIMARY KEY (plugin_id, version)
                );
                """
            )

    # ── E-mail / accounts ───────────────────────────────────────────────────

    def disposable_extra(self) -> set[str]:
        if self._disposable_extra is None:
            extra: set[str] = set()
            if self.config.disposable_file and self.config.disposable_file.is_file():
                for line in self.config.disposable_file.read_text(encoding="utf-8", errors="replace").splitlines():
                    line = line.strip().lower()
                    if line and not line.startswith("#"):
                        extra.add(line.split()[0])
            self._disposable_extra = extra
        return self._disposable_extra

    def is_disposable_email(self, email: str) -> bool:
        domain = email.rsplit("@", 1)[-1].strip().lower().rstrip(".")
        if not domain:
            return True
        blocked = DISPOSABLE_DOMAINS | self.disposable_extra()
        if domain in blocked:
            return True
        parts = domain.split(".")
        return any(".".join(parts[i:]) in blocked for i in range(1, len(parts) - 1))

    def register(self, username: str, email: str, password: str, language: str = "pl") -> dict:
        username = username.strip().lower()
        email = email.strip().lower()
        language = language if language in ("pl", "en", "de") else "pl"
        if not USER_RE.match(username):
            raise SiteError("Nazwa użytkownika: 3–32 znaki [a-z0-9._-].", 400)
        if not EMAIL_RE.match(email):
            raise SiteError("Nieprawidłowy adres e-mail.", 400)
        if self.is_disposable_email(email):
            raise SiteError("Adresy tymczasowe/jednorazowe są zablokowane.", 400)
        if len(password) < 10:
            raise SiteError("Hasło musi mieć co najmniej 10 znaków.", 400)
        salt = secrets.token_bytes(16)
        token = secrets.token_urlsafe(32)
        token_hash = sha256_hex(token.encode("utf-8"))
        expires = iso(now_utc() + timedelta(hours=24))
        with self.connect() as conn:
            try:
                cur = conn.execute(
                    """INSERT INTO users
                       (username, email, pw_salt, pw_hash, language, verify_token_hash, verify_expires, created_at)
                       VALUES (?, ?, ?, ?, ?, ?, ?, ?)""",
                    (
                        username,
                        email,
                        salt.hex(),
                        password_hash(password, salt),
                        language,
                        token_hash,
                        expires,
                        iso(now_utc()),
                    ),
                )
            except sqlite3.IntegrityError:
                raise SiteError("Użytkownik lub e-mail już istnieje.", 409) from None
            user_id = cur.lastrowid
        verify_url = self.config.url(f"/verify?token={quote(token)}")
        self.send_verification(email, username, verify_url, language)
        result = {"id": user_id, "username": username, "email": email, "verified": False}
        if self.config.dev:
            result["verify_url"] = verify_url
        return result

    def send_verification(self, email: str, username: str, url: str, language: str) -> None:
        subject = {
            "pl": "Luna Plugins — potwierdź e-mail",
            "en": "Luna Plugins — verify your e-mail",
            "de": "Luna Plugins — E-Mail bestätigen",
        }.get(language, "Luna Plugins — verify your e-mail")
        body = (
            f"Witaj {username}!\n\n"
            f"Potwierdź konto w rejestrze wtyczek Luny:\n{url}\n\n"
            f"Link wygasa po 24 godzinach. Jeśli to nie Ty, zignoruj tę wiadomość.\n"
        )
        message = EmailMessage()
        message["From"] = self.config.smtp_from
        message["To"] = email
        message["Subject"] = subject
        message.set_content(body)
        sent = False
        if self.config.smtp_host:
            try:
                import smtplib

                with smtplib.SMTP(self.config.smtp_host, self.config.smtp_port, timeout=15) as smtp:
                    if self.config.smtp_starttls:
                        smtp.starttls()
                    if self.config.smtp_user:
                        smtp.login(self.config.smtp_user, self.config.smtp_password)
                    smtp.send_message(message)
                sent = True
            except Exception as exc:  # keep registration successful; admin can resend
                print(f"[luna-plugins] SMTP error for {email}: {exc}", file=sys.stderr, flush=True)
        if not sent and not self.config.dev:
            # Fallback to the local MTA (postfix/exim), like pagan-web-v2.
            sendmail = shutil.which("sendmail") or (
                "/usr/sbin/sendmail" if os.path.exists("/usr/sbin/sendmail") else ""
            )
            if sendmail:
                try:
                    proc = subprocess.run(
                        [sendmail, "-t", "-i"],
                        input=message.as_bytes(),
                        stdout=subprocess.PIPE,
                        stderr=subprocess.PIPE,
                        timeout=20,
                    )
                    if proc.returncode == 0:
                        sent = True
                    else:
                        print(
                            f"[luna-plugins] sendmail error for {email}: "
                            f"{proc.stderr.decode('utf-8', 'replace').strip()[:200]}",
                            file=sys.stderr,
                            flush=True,
                        )
                except Exception as exc:
                    print(f"[luna-plugins] sendmail error for {email}: {exc}", file=sys.stderr, flush=True)
        if not sent:
            # Development / no-MTA deployments: the link is logged; with
            # LUNA_SITE_DEV=1 it is also returned to the client.
            print(f"[luna-plugins] verify {email}: {url}", file=sys.stderr, flush=True)

    def verify_account(self, token: str) -> dict:
        token_hash = sha256_hex(token.encode("utf-8"))
        with self.connect() as conn:
            row = conn.execute(
                "SELECT id, username, verify_expires FROM users WHERE verify_token_hash = ?",
                (token_hash,),
            ).fetchone()
            if row is None:
                raise SiteError("Nieprawidłowy lub wygasły link weryfikacyjny.", 400)
            if parse_iso(row["verify_expires"]) < now_utc():
                raise SiteError("Link weryfikacyjny wygasł.", 400)
            conn.execute(
                "UPDATE users SET verified = 1, verify_token_hash = NULL, verify_expires = NULL WHERE id = ?",
                (row["id"],),
            )
            return {"id": row["id"], "username": row["username"], "verified": True}

    def resend_verification(self, email: str) -> dict:
        email = email.strip().lower()
        with self.connect() as conn:
            row = conn.execute(
                "SELECT id, username, verified, language FROM users WHERE email = ?", (email,)
            ).fetchone()
            if row is None:
                raise SiteError("Konto nie istnieje.", 404)
            if row["verified"]:
                return {"ok": True, "verified": True}
            token = secrets.token_urlsafe(32)
            token_hash = sha256_hex(token.encode("utf-8"))
            expires = iso(now_utc() + timedelta(hours=24))
            conn.execute(
                "UPDATE users SET verify_token_hash = ?, verify_expires = ? WHERE id = ?",
                (token_hash, expires, row["id"]),
            )
        verify_url = self.config.url(f"/verify?token={quote(token)}")
        self.send_verification(email, row["username"], verify_url, row["language"])
        result = {"ok": True}
        if self.config.dev:
            result["verify_url"] = verify_url
        return result

    def login(self, identifier: str, password: str) -> dict:
        identifier = identifier.strip().lower()
        with self.connect() as conn:
            row = conn.execute(
                "SELECT id, username, email, pw_salt, pw_hash, role, verified, language FROM users WHERE username = ? OR email = ?",
                (identifier, identifier),
            ).fetchone()
            if row is None or not hmac.compare_digest(
                row["pw_hash"], password_hash(password, bytes.fromhex(row["pw_salt"]))
            ):
                raise SiteError("Nieprawidłowa nazwa użytkownika lub hasło.", 401)
            if not row["verified"]:
                raise SiteError("Potwierdź najpierw adres e-mail.", 403)
            token = secrets.token_urlsafe(32)
            token_hash = sha256_hex(token.encode("utf-8"))
            expires = iso(now_utc() + timedelta(days=SESSION_DAYS))
            conn.execute(
                "INSERT INTO sessions (token_hash, user_id, expires_at, created_at) VALUES (?, ?, ?, ?)",
                (token_hash, row["id"], expires, iso(now_utc())),
            )
            return {
                "token": token,
                "expires_at": expires,
                "user": {
                    "id": row["id"],
                    "username": row["username"],
                    "email": row["email"],
                    "role": row["role"],
                    "language": row["language"],
                },
            }

    def logout(self, token: str) -> None:
        with self.connect() as conn:
            conn.execute("DELETE FROM sessions WHERE token_hash = ?", (sha256_hex(token.encode("utf-8")),))

    def session_user(self, token: Optional[str]) -> Optional[dict]:
        if not token:
            return None
        token_hash = sha256_hex(token.encode("utf-8"))
        with self.connect() as conn:
            row = conn.execute(
                """SELECT u.id, u.username, u.email, u.role, u.verified, u.language, s.expires_at
                   FROM sessions s JOIN users u ON u.id = s.user_id
                   WHERE s.token_hash = ?""",
                (token_hash,),
            ).fetchone()
            if row is None:
                return None
            if parse_iso(row["expires_at"]) < now_utc():
                conn.execute("DELETE FROM sessions WHERE token_hash = ?", (token_hash,))
                return None
            return {
                "id": row["id"],
                "username": row["username"],
                "email": row["email"],
                "role": row["role"],
                "verified": bool(row["verified"]),
                "language": row["language"],
            }

    def create_admin(self, username: str, email: str, password: str) -> dict:
        username = username.strip().lower()
        email = email.strip().lower()
        if not USER_RE.match(username):
            raise SiteError("Nieprawidłowa nazwa administratora.", 400)
        if not EMAIL_RE.match(email):
            raise SiteError("Nieprawidłowy e-mail administratora.", 400)
        if len(password) < 12:
            raise SiteError("Hasło administratora musi mieć co najmniej 12 znaków.", 400)
        salt = secrets.token_bytes(16)
        with self.connect() as conn:
            try:
                cur = conn.execute(
                    """INSERT INTO users
                       (username, email, pw_salt, pw_hash, role, verified, created_at)
                       VALUES (?, ?, ?, ?, 'admin', 1, ?)""",
                    (username, email, salt.hex(), password_hash(password, salt), iso(now_utc())),
                )
            except sqlite3.IntegrityError:
                conn.execute(
                    """UPDATE users SET role = 'admin', pw_salt = ?, pw_hash = ?, verified = 1
                       WHERE username = ? OR email = ?""",
                    (salt.hex(), password_hash(password, salt), username, email),
                )
                row = conn.execute(
                    "SELECT id, username, email FROM users WHERE username = ? OR email = ?",
                    (username, email),
                ).fetchone()
                return {"id": row["id"], "username": row["username"], "email": row["email"], "role": "admin"}
            return {"id": cur.lastrowid, "username": username, "email": email, "role": "admin"}

    # ── Plugin archive ──────────────────────────────────────────────────────

    def validate_manifest(self, manifest: Any) -> dict:
        if not isinstance(manifest, dict):
            raise SiteError("plugin.json must be a JSON object.", 400)
        plugin_id = manifest.get("id")
        name = manifest.get("name")
        version = manifest.get("version")
        entry = manifest.get("entry", "main.lua")
        placements = manifest.get("placements")
        if not isinstance(plugin_id, str) or not ID_RE.match(plugin_id):
            raise SiteError("plugin.json: invalid id.", 400)
        if not isinstance(name, str) or not name.strip():
            raise SiteError("plugin.json: name is required.", 400)
        if not isinstance(version, str) or not VERSION_RE.match(version):
            raise SiteError("plugin.json: invalid version.", 400)
        if not isinstance(entry, str) or not valid_relative_path(entry):
            raise SiteError("plugin.json: invalid entry path.", 400)
        if not isinstance(placements, list) or not placements:
            raise SiteError("plugin.json: placements must be a non-empty list.", 400)
        normalized = []
        for placement in placements:
            if placement == "popup-quick":
                placement = "popup-settings"
            if placement not in PLACEMENTS:
                raise SiteError(f"plugin.json: unknown placement {placement!r}.", 400)
            if placement in normalized:
                raise SiteError("plugin.json: duplicate placement.", 400)
            normalized.append(placement)
        permissions = manifest.get("permissions", [])
        if not isinstance(permissions, list) or any(p not in PERMISSIONS for p in permissions):
            raise SiteError("plugin.json: unknown permission.", 400)
        if manifest.get("api", PLUGIN_API) != PLUGIN_API:
            raise SiteError(f"plugin.json: unsupported api (expected {PLUGIN_API}).", 400)
        i18n = manifest.get("i18n", {})
        if not isinstance(i18n, dict):
            raise SiteError("plugin.json: i18n must be an object.", 400)
        for lang, values in i18n.items():
            if not isinstance(lang, str) or not isinstance(values, dict):
                raise SiteError("plugin.json: invalid i18n entry.", 400)
            for key in ("name", "description", "category"):
                if key in values and values[key] is not None and not isinstance(values[key], str):
                    raise SiteError(f"plugin.json: i18n.{lang}.{key} must be a string.", 400)
        category = clean_text(manifest.get("category", "Other"), 64) or "Other"
        if category not in CATEGORIES:
            raise SiteError(
                "plugin.json: category must be one of: " + ", ".join(sorted(CATEGORIES)),
                400,
            )
        result = {
            "id": plugin_id,
            "name": clean_text(name, 128),
            "version": version,
            "author": clean_text(manifest.get("author", ""), 128),
            "description": clean_text(manifest.get("description", ""), 2048),
            "category": category,
            "entry": entry,
            "placements": normalized,
            "refresh_secs": max(1, int(manifest.get("refresh_secs", 300) or 300)),
            "permissions": list(permissions),
            "i18n": {
                str(lang): {
                    key: clean_text(values[key], 2048)
                    for key in ("name", "description", "category")
                    if key in values and values[key] is not None
                }
                for lang, values in i18n.items()
            },
            "homepage": clean_text(manifest["homepage"], 512) if manifest.get("homepage") else None,
            "license": clean_text(manifest["license"], 64) if manifest.get("license") else None,
            "api": PLUGIN_API,
        }
        return result

    def inspect_archive(self, data: bytes) -> tuple[dict, str]:
        if not data or len(data) > MAX_ARCHIVE_BYTES:
            raise SiteError("Archive is empty or too large.", 400)
        try:
            tf = tarfile.open(fileobj=io.BytesIO(data), mode="r:gz")
        except (tarfile.TarError, OSError) as exc:
            raise SiteError(f"Invalid .tar.gz archive: {exc}", 400) from None
        files: dict[str, bytes] = {}
        total = 0
        with tf:
            for member in tf.getmembers():
                name = member.name.replace("\\", "/")
                if name.startswith("/") or any(part == ".." for part in name.split("/")):
                    raise SiteError(f"Unsafe archive path: {name}", 400)
                if member.issym() or member.islnk() or member.ischr() or member.isblk() or member.isfifo():
                    raise SiteError(f"Unsupported archive entry: {name}", 400)
                if member.isdir():
                    continue
                if not member.isfile():
                    continue
                if len(files) >= MAX_ARCHIVE_FILES or member.size > MAX_FILE_BYTES:
                    raise SiteError("Archive too large or contains too many files.", 400)
                extracted = tf.extractfile(member)
                if extracted is None:
                    continue
                content = extracted.read()
                total += len(content)
                if total > MAX_UNPACKED_BYTES:
                    raise SiteError("Archive unpacks to too much data.", 400)
                files[name] = content
        if not files:
            raise SiteError("Archive is empty.", 400)
        manifest_name = next((n for n in files if n.rsplit("/", 1)[-1] == "plugin.json"), None)
        if manifest_name is None:
            raise SiteError("Archive has no plugin.json.", 400)
        prefix = manifest_name.rsplit("/", 1)[0] + "/" if "/" in manifest_name else ""
        try:
            raw_manifest = json.loads(files[manifest_name].decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError) as exc:
            raise SiteError(f"plugin.json is not valid UTF-8 JSON: {exc}", 400) from None
        manifest = self.validate_manifest(raw_manifest)
        entry_path = prefix + manifest["entry"]
        if entry_path not in files:
            raise SiteError(f"Archive is missing entry `{manifest['entry']}`.", 400)
        # Ensure every file is under the manifest prefix (or root if prefix empty).
        if prefix and any(not name.startswith(prefix) for name in files):
            raise SiteError("Archive mixes files outside the plugin directory.", 400)
        return manifest, manifest["id"]

    def submit_plugin(self, user: dict, archive: bytes) -> dict:
        manifest, plugin_id = self.inspect_archive(archive)
        digest = sha256_hex(archive)
        archive_name = f"{plugin_id}-{manifest['version']}-{digest[:16]}.tar.gz"
        pending_path = self.config.storage_dir / "pending" / archive_name
        with self._lock:
            pending_path.write_bytes(archive)
            with self.connect() as conn:
                duplicate = conn.execute(
                    """SELECT id FROM submissions
                       WHERE plugin_id = ? AND version = ? AND status = 'pending'""",
                    (plugin_id, manifest["version"]),
                ).fetchone()
                if duplicate:
                    raise SiteError("Ta wersja wtyczki czeka już na akceptację.", 409)
                already = conn.execute(
                    "SELECT 1 FROM approved_plugins WHERE plugin_id = ? AND version = ?",
                    (plugin_id, manifest["version"]),
                ).fetchone()
                if already:
                    raise SiteError("Ta wersja wtyczki jest już opublikowana.", 409)
                cur = conn.execute(
                    """INSERT INTO submissions
                       (uploader_id, plugin_id, version, manifest_json, sha256, size, archive_name, created_at)
                       VALUES (?, ?, ?, ?, ?, ?, ?, ?)""",
                    (
                        user["id"],
                        plugin_id,
                        manifest["version"],
                        json.dumps(manifest, ensure_ascii=False),
                        digest,
                        len(archive),
                        archive_name,
                        iso(now_utc()),
                    ),
                )
                submission_id = cur.lastrowid
        return {
            "id": submission_id,
            "plugin_id": plugin_id,
            "version": manifest["version"],
            "status": "pending",
            "sha256": digest,
            "size": len(archive),
        }

    # ── Moderation / catalog ────────────────────────────────────────────────

    def admin_submissions(self, status: Optional[str] = None) -> list[dict]:
        query = "SELECT * FROM submissions"
        params: tuple = ()
        if status:
            query += " WHERE status = ?"
            params = (status,)
        query += " ORDER BY created_at DESC"
        with self.connect() as conn:
            rows = conn.execute(query, params).fetchall()
        out = []
        for row in rows:
            item = dict(row)
            item["manifest"] = json.loads(item.pop("manifest_json"))
            out.append(item)
        return out

    def moderate(self, admin: dict, submission_id: int, approve: bool, note: str = "") -> dict:
        with self._lock:
            with self.connect() as conn:
                row = conn.execute("SELECT * FROM submissions WHERE id = ?", (submission_id,)).fetchone()
                if row is None:
                    raise SiteError("Zgłoszenie nie istnieje.", 404)
                if row["status"] != "pending":
                    raise SiteError("Zgłoszenie zostało już rozpatrzone.", 409)
                status = "approved" if approve else "rejected"
                conn.execute(
                    "UPDATE submissions SET status = ?, note = ?, reviewed_by = ?, reviewed_at = ? WHERE id = ?",
                    (status, clean_text(note, 1024), admin["id"], iso(now_utc()), submission_id),
                )
                if approve:
                    source = self.config.storage_dir / "pending" / row["archive_name"]
                    if not source.is_file():
                        raise SiteError("Archive file is missing on the server.", 500)
                    data = source.read_bytes()
                    if sha256_hex(data) != row["sha256"]:
                        raise SiteError("Archive checksum mismatch.", 500)
                    dest = self.config.storage_dir / "approved" / row["archive_name"]
                    dest.write_bytes(data)
                    conn.execute(
                        """INSERT OR REPLACE INTO approved_plugins
                           (plugin_id, version, manifest_json, sha256, size, archive_name, approved_at)
                           VALUES (?, ?, ?, ?, ?, ?, ?)""",
                        (
                            row["plugin_id"],
                            row["version"],
                            row["manifest_json"],
                            row["sha256"],
                            row["size"],
                            row["archive_name"],
                            iso(now_utc()),
                        ),
                    )
                return {"id": submission_id, "status": status}

    def public_catalog(self) -> dict:
        with self.connect() as conn:
            rows = conn.execute(
                "SELECT * FROM approved_plugins ORDER BY approved_at, version"
            ).fetchall()
        # Latest approved version per plugin id (simple: last by approved_at).
        latest: dict[str, sqlite3.Row] = {}
        for row in rows:
            latest[row["plugin_id"]] = row
        plugins = []
        for row in sorted(latest.values(), key=lambda r: json.loads(r["manifest_json"])["name"].lower()):
            manifest = json.loads(row["manifest_json"])
            manifest["download_url"] = self.config.url(
                f"/api/v1/plugins/{quote(row['plugin_id'])}/"
                f"{quote(row['version'])}.tar.gz"
            )
            manifest["sha256"] = row["sha256"]
            manifest["size"] = row["size"]
            manifest["approved_at"] = row["approved_at"]
            plugins.append(manifest)
        return {"updated": iso(now_utc()), "plugins": plugins}

    def download_archive(self, plugin_id: str, version: str) -> Optional[bytes]:
        with self.connect() as conn:
            row = conn.execute(
                "SELECT archive_name FROM approved_plugins WHERE plugin_id = ? AND version = ?",
                (plugin_id, version),
            ).fetchone()
        if row is None:
            return None
        path = self.config.storage_dir / "approved" / row["archive_name"]
        if not path.is_file():
            return None
        return path.read_bytes()


def valid_relative_path(path: str) -> bool:
    if not path or path.startswith("/") or "\\" in path or "\x00" in path:
        return False
    return all(part not in ("", ".", "..") for part in path.split("/"))


# ── HTML (minimal, multilingual) ────────────────────────────────────────────

LABELS = {
    "pl": {
        "title": "Luna Plugins — zweryfikowane wtyczki Lua",
        "subtitle": "Widgety do pulpitu, kalendarza i panelu ustawień.",
        "register": "Rejestracja",
        "login": "Zaloguj",
        "admin": "Panel administratora",
        "upload": "Dodaj wtyczkę",
        "home": "Wtyczki",
        "username": "Nazwa użytkownika",
        "email": "E-mail",
        "password": "Hasło",
        "send": "Wyślij",
        "download": "Pobierz",
        "category": "Kategoria",
        "pending": "Oczekujące zgłoszenia",
        "approve": "Akceptuj",
        "reject": "Odrzuć",
        "logout": "Wyloguj",
    },
    "en": {
        "title": "Luna Plugins — verified Lua plugins",
        "subtitle": "Widgets for the desktop, calendar and settings popup.",
        "register": "Register",
        "login": "Log in",
        "admin": "Admin panel",
        "upload": "Upload plugin",
        "home": "Plugins",
        "username": "Username",
        "email": "E-mail",
        "password": "Password",
        "send": "Submit",
        "download": "Download",
        "category": "Category",
        "pending": "Pending submissions",
        "approve": "Approve",
        "reject": "Reject",
        "logout": "Log out",
    },
    "de": {
        "title": "Luna Plugins — verifizierte Lua-Plugins",
        "subtitle": "Widgets für Desktop, Kalender und Einstellungen.",
        "register": "Registrieren",
        "login": "Anmelden",
        "admin": "Adminpanel",
        "upload": "Plugin hochladen",
        "home": "Plugins",
        "username": "Benutzername",
        "email": "E-Mail",
        "password": "Passwort",
        "send": "Senden",
        "download": "Herunterladen",
        "category": "Kategorie",
        "pending": "Offene Einsendungen",
        "approve": "Akzeptieren",
        "reject": "Ablehnen",
        "logout": "Abmelden",
    },
}


def pick_lang(query: dict[str, list[str]], accept: str = "") -> str:
    value = (query.get("lang") or [""])[0].strip().lower()
    if value in LABELS:
        return value
    accept = accept.lower()
    for lang in ("pl", "de", "en"):
        if accept.startswith(lang):
            return lang
    return "pl"


def localized(manifest: dict, lang: str, key: str) -> str:
    i18n = manifest.get("i18n") or {}
    entry = i18n.get(lang) or i18n.get("en") or {}
    value = entry.get(key)
    if isinstance(value, str) and value.strip():
        return value
    return manifest.get(key, "")


def page(title: str, body: str, lang: str = "pl") -> str:
    return f"""<!doctype html>
<html lang="{lang}"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{html.escape(title)}</title>
<style>
body{{font-family:system-ui,sans-serif;background:#0f1115;color:#e6e9ef;margin:0}}
main{{max-width:920px;margin:0 auto;padding:32px 20px}}
a{{color:#7ab7ff}} .card{{background:#181c24;border:1px solid #2a3040;border-radius:12px;padding:18px;margin:12px 0}}
input,button,textarea{{font:inherit;padding:8px 10px;border-radius:8px;border:1px solid #334;background:#111620;color:#e6e9ef}}
button{{background:#2d6cdf;border-color:#2d6cdf;cursor:pointer}} .row{{display:flex;gap:8px;flex-wrap:wrap;align-items:center}}
.muted{{color:#98a2b3}} .tag{{font-size:.8em;background:#243047;padding:2px 8px;border-radius:99px}}
nav a{{margin-right:14px}} code{{color:#9cc7ff}}
</style></head><body><main>{body}</main></body></html>"""


def landing_html(catalog: dict, lang: str, config: SiteConfig) -> str:
    t = LABELS[lang]
    base = config.base_path
    plugins = catalog["plugins"]
    items = []
    for manifest in plugins:
        name = html.escape(localized(manifest, lang, "name"))
        desc = html.escape(localized(manifest, lang, "description"))
        category = html.escape(localized(manifest, lang, "category") or "General")
        url = html.escape(manifest["download_url"])
        items.append(
            f'<div class="card"><div class="row"><b>{name}</b> '
            f'<span class="tag">{category}</span><span class="muted">v{html.escape(manifest["version"])}</span></div>'
            f'<p>{desc}</p><div class="muted">{html.escape(manifest.get("author") or "")}</div>'
            f'<p><a href="{url}">{html.escape(t["download"])}</a></p></div>'
        )
    if not items:
        items.append(f'<div class="card">Brak zaakceptowanych wtyczek. {html.escape(t["pending"])}: 0.</div>')
    body = f"""
<nav><a href="{base}/?lang={lang}">{html.escape(t["home"])}</a>
<a href="{base}/register?lang={lang}">{html.escape(t["register"])}</a>
<a href="{base}/login?lang={lang}">{html.escape(t["login"])}</a>
<a href="{base}/admin?lang={lang}">{html.escape(t["admin"])}</a></nav>
<h1>{html.escape(t["title"])}</h1>
<p class="muted">{html.escape(t["subtitle"])}</p>
<p><code>curl {html.escape(config.url('/api/v1/plugins.json'))}</code></p>
{''.join(items)}
"""
    return page(t["title"], body, lang)


def auth_html(lang: str, register: bool, config: SiteConfig) -> str:
    t = LABELS[lang]
    base = config.base_path
    title = t["register"] if register else t["login"]
    action = f"{base}/api/register" if register else f"{base}/api/login"
    extra = ""
    if register:
        extra = (
            f'<label>{html.escape(t["email"])}<br><input id="email" type="email" required></label><br><br>'
        )
        lang_select = (
            '<label>Język<br><select id="language">'
            '<option value="pl">Polski</option><option value="en">English</option><option value="de">Deutsch</option>'
            "</select></label><br><br>"
        )
    else:
        lang_select = ""
    body = f"""
<nav><a href="{base}/?lang={lang}">{html.escape(t["home"])}</a><a href="{base}/login?lang={lang}">{html.escape(t["login"])}</a>
<a href="{base}/register?lang={lang}">{html.escape(t["register"])}</a></nav>
<h1>{html.escape(title)}</h1>
<form id="form" class="card">
<label>{html.escape(t["username"])}<br><input id="username" required></label><br><br>
{extra}
<label>{html.escape(t["password"])}<br><input id="password" type="password" required></label><br><br>
{lang_select}
<button type="submit">{html.escape(t["send"])}</button></form>
<pre id="out"></pre>
<script>
document.getElementById('form').addEventListener('submit', async (e) => {{
  e.preventDefault();
  const body = {{ username: username.value, password: password.value }};
  if ({str(register).lower()}) {{
    body.email = document.getElementById('email').value;
    body.language = document.getElementById('language').value;
  }}
  const r = await fetch('{action}', {{method:'POST', headers:{{'Content-Type':'application/json'}}, body: JSON.stringify(body)}});
  const data = await r.json();
  if (data.token) {{ localStorage.setItem('luna_plugin_token', data.token); }}
  document.getElementById('out').textContent = JSON.stringify(data, null, 2);
  if (r.ok && {str(not register).lower()}) location.href = '{base}/upload?lang={lang}';
}});
</script>"""
    return page(title, body, lang)


def upload_html(lang: str, base: str) -> str:
    t = LABELS[lang]
    body = f"""
<nav><a href="{base}/?lang={lang}">{html.escape(t["home"])}</a><a href="{base}/admin?lang={lang}">{html.escape(t["admin"])}</a></nav>
<h1>{html.escape(t["upload"])}</h1>
<div class="card">
<p class="muted">Archiwum <code>.tar.gz</code> z <code>plugin.json</code> i plikiem Lua (np. <code>main.lua</code>).</p>
<input id="file" type="file" accept=".gz,.tgz,application/gzip">
<button id="send">{html.escape(t["send"])}</button>
</div><pre id="out"></pre>
<script>
send.onclick = async () => {{
  const file = document.getElementById('file').files[0];
  if (!file) return;
  const token = localStorage.getItem('luna_plugin_token') || '';
  const r = await fetch('{base}/api/plugins', {{method:'POST', headers:{{'Authorization':'Bearer '+token,'Content-Type':'application/gzip','X-Plugin-Filename':file.name}}, body:file}});
  document.getElementById('out').textContent = JSON.stringify(await r.json(), null, 2);
}};
</script>"""
    return page(t["upload"], body, lang)


def admin_html(lang: str, base: str) -> str:
    t = LABELS[lang]
    body = f"""
<nav><a href="{base}/?lang={lang}">{html.escape(t["home"])}</a><a href="{base}/login?lang={lang}">{html.escape(t["login"])}</a></nav>
<h1>{html.escape(t["admin"])}</h1>
<div id="list"></div><pre id="out"></pre>
<script>
async function refresh() {{
  const token = localStorage.getItem('luna_plugin_token') || '';
  const r = await fetch('{base}/api/admin/submissions?status=pending', {{headers:{{'Authorization':'Bearer '+token}}}});
  const data = await r.json();
  const list = document.getElementById('list');
  if (!r.ok) {{ list.textContent = JSON.stringify(data); return; }}
  list.innerHTML = '';
  for (const item of data.submissions) {{
    const div = document.createElement('div'); div.className = 'card';
    const m = item.manifest;
    div.innerHTML = `<b>${{m.name}}</b> <span class="tag">${{m.category}}</span> <code>${{m.id}} v${{m.version}}</code>
      <p>${{m.description || ''}}</p>
      <button data-approve="${{item.id}}">${t["approve"]}</button>
      <button data-reject="${{item.id}}">${t["reject"]}</button>`;
    list.appendChild(div);
  }}
  list.querySelectorAll('button').forEach(btn => btn.onclick = async () => {{
    const id = btn.dataset.approve || btn.dataset.reject;
    const approve = !btn.dataset.reject;
    const r = await fetch(`{base}/api/admin/submissions/${{id}}/${{approve ? 'approve' : 'reject'}}`, {{
      method:'POST', headers:{{'Authorization':'Bearer '+token,'Content-Type':'application/json'}}, body:'{{}}'
    }});
    document.getElementById('out').textContent = JSON.stringify(await r.json(), null, 2);
    refresh();
  }});
}}
refresh();
</script>"""
    return page(t["admin"], body, lang)


# ── HTTP server ─────────────────────────────────────────────────────────────


class Handler(BaseHTTPRequestHandler):
    server_version = "LunaPlugins/1.0"
    registry: Registry  # set on subclass

    def log_message(self, fmt: str, *args: Any) -> None:
        print(f"[luna-plugins] {self.address_string()} {fmt % args}", file=sys.stderr, flush=True)

    @property
    def reg(self) -> Registry:
        return self.server.registry  # type: ignore[attr-defined]

    def _send_json(self, data: Any, status: int = 200, extra_headers: Optional[dict] = None) -> None:
        body = json.dumps(data, ensure_ascii=False, indent=2).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("X-Content-Type-Options", "nosniff")
        for key, value in (extra_headers or {}).items():
            self.send_header(key, value)
        self.end_headers()
        self.wfile.write(body)

    def _send_html(self, text: str, status: int = 200) -> None:
        body = text.encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Content-Security-Policy", "default-src 'self'; script-src 'unsafe-inline'")
        self.end_headers()
        self.wfile.write(body)

    def _read_body(self, limit: int) -> bytes:
        raw_length = self.headers.get("Content-Length", "")
        if not raw_length.isdigit():
            raise SiteError("Missing Content-Length.", 411)
        length = int(raw_length)
        if length > limit:
            raise SiteError("Request body too large.", 413)
        data = self.rfile.read(length)
        if len(data) != length:
            raise SiteError("Incomplete request body.", 400)
        return data

    def _json_body(self, limit: int = 64 * 1024) -> dict:
        raw = self._read_body(limit)
        try:
            value = json.loads(raw.decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError) as exc:
            raise SiteError(f"Invalid JSON: {exc}", 400) from None
        if not isinstance(value, dict):
            raise SiteError("JSON object expected.", 400)
        return value

    def _token(self) -> Optional[str]:
        auth = self.headers.get("Authorization", "")
        if auth.lower().startswith("bearer "):
            return auth[7:].strip() or None
        cookie_header = self.headers.get("Cookie", "")
        if cookie_header:
            jar = cookies.SimpleCookie()
            jar.load(cookie_header)
            if "luna_session" in jar:
                return jar["luna_session"].value
        return None

    def _require_user(self, admin: bool = False) -> dict:
        user = self.reg.session_user(self._token())
        if user is None:
            raise SiteError("Brak sesji — zaloguj się.", 401)
        if admin and user["role"] != "admin":
            raise SiteError("Wymagane uprawnienia administratora.", 403)
        return user

    def _dispatch_guard(self, fn) -> None:
        try:
            fn()
        except SiteError as exc:
            self._send_json({"error": str(exc)}, exc.status)
        except BrokenPipeError:
            pass
        except Exception as exc:  # pragma: no cover - defensive
            print(f"[luna-plugins] internal error: {exc!r}", file=sys.stderr, flush=True)
            self._send_json({"error": "Internal server error"}, 500)

    def do_OPTIONS(self) -> None:
        self.send_response(204)
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
        self.send_header("Access-Control-Allow-Headers", "Authorization, Content-Type, X-Plugin-Filename")
        self.end_headers()

    def do_GET(self) -> None:
        self._dispatch_guard(self._get)

    def do_POST(self) -> None:
        self._dispatch_guard(self._post)

    def _strip_base(self, path: str) -> str:
        base = self.reg.config.base_path
        if not base:
            return path
        if path == base:
            return "/"
        if path.startswith(base + "/"):
            return path[len(base):]
        raise SiteError("Not found", 404)

    def _get(self) -> None:
        parsed = urlparse(self.path)
        path = self._strip_base(parsed.path)
        query = parse_qs(parsed.query)
        lang = pick_lang(query, self.headers.get("Accept-Language", ""))
        base = self.reg.config.base_path
        if path in ("/", "/index.html"):
            self._send_html(landing_html(self.reg.public_catalog(), lang, self.reg.config))
            return
        if path == "/register":
            self._send_html(auth_html(lang, True, self.reg.config))
            return
        if path == "/login":
            self._send_html(auth_html(lang, False, self.reg.config))
            return
        if path == "/upload":
            self._send_html(upload_html(lang, base))
            return
        if path == "/admin":
            self._send_html(admin_html(lang, base))
            return
        if path == "/verify":
            token = (query.get("token") or [""])[0]
            if not token:
                raise SiteError("Brak tokenu weryfikacyjnego.", 400)
            user = self.reg.verify_account(token)
            self._send_html(
                page(
                    "E-mail potwierdzony",
                    f"<div class='card'><h1>Konto potwierdzone</h1><p>Witaj <b>{html.escape(user['username'])}</b>! Możesz się zalogować.</p>"
                    f"<p><a href='{base}/login?lang={lang}'>Zaloguj się</a></p></div>",
                    lang,
                )
            )
            return
        if path == "/api/v1/plugins.json":
            self._send_json(self.reg.public_catalog())
            return
        if path == "/api/v1/categories.json":
            catalog = self.reg.public_catalog()
            categories = sorted(
                {localized(p, lang, "category") or "General" for p in catalog["plugins"]}
            )
            self._send_json({"categories": categories})
            return
        if path == "/api/me":
            self._send_json({"user": self._require_user()})
            return
        if path == "/api/admin/submissions":
            self._require_user(admin=True)
            status = (query.get("status") or [None])[0]
            self._send_json({"submissions": self.reg.admin_submissions(status)})
            return
        if path.startswith("/api/v1/plugins/"):
            rest = path[len("/api/v1/plugins/"):]
            parts = rest.split("/")
            if len(parts) == 2 and parts[1].endswith(".tar.gz"):
                plugin_id = parts[0]
                version = parts[1][: -len(".tar.gz")]
                data = self.reg.download_archive(plugin_id, version)
                if data is None:
                    raise SiteError("Nie znaleziono wtyczki.", 404)
                self.send_response(200)
                self.send_header("Content-Type", "application/gzip")
                self.send_header(
                    "Content-Disposition",
                    f'attachment; filename="{plugin_id}-{version}.tar.gz"',
                )
                self.send_header("Content-Length", str(len(data)))
                self.send_header("X-Content-Type-Options", "nosniff")
                self.end_headers()
                self.wfile.write(data)
                return
        raise SiteError("Not found", 404)

    def _post(self) -> None:
        parsed = urlparse(self.path)
        path = self._strip_base(parsed.path)
        if path == "/api/register":
            data = self._json_body()
            user = self.reg.register(
                str(data.get("username", "")),
                str(data.get("email", "")),
                str(data.get("password", "")),
                str(data.get("language", "pl")),
            )
            message = "Konto utworzone. Sprawdź e-mail i kliknij link weryfikacyjny."
            result = {"ok": True, "message": message, **user}
            self._send_json(result, 201)
            return
        if path == "/api/resend":
            data = self._json_body()
            self._send_json(self.reg.resend_verification(str(data.get("email", ""))))
            return
        if path == "/api/login":
            data = self._json_body()
            result = self.reg.login(str(data.get("username") or data.get("email") or ""), str(data.get("password", "")))
            cookie_path = self.reg.config.base_path or "/"
            cookie = f"luna_session={result['token']}; HttpOnly; SameSite=Lax; Path={cookie_path}; Max-Age={SESSION_DAYS * 86400}"
            self._send_json(result, extra_headers={"Set-Cookie": cookie})
            return
        if path == "/api/logout":
            token = self._token()
            if token:
                self.reg.logout(token)
            self._send_json({"ok": True})
            return
        if path == "/api/plugins":
            user = self._require_user()
            if not user["verified"]:
                raise SiteError("Potwierdź e-mail przed dodaniem wtyczki.", 403)
            archive = self._read_body(MAX_ARCHIVE_BYTES)
            result = self.reg.submit_plugin(user, archive)
            self._send_json(result, 201)
            return
        if path.startswith("/api/admin/submissions/"):
            user = self._require_user(admin=True)
            rest = path[len("/api/admin/submissions/"):].split("/")
            if len(rest) == 2 and rest[1] in ("approve", "reject"):
                try:
                    submission_id = int(rest[0])
                except ValueError:
                    raise SiteError("Nieprawidłowy identyfikator zgłoszenia.", 400) from None
                data = self._json_body()
                result = self.reg.moderate(
                    user, submission_id, rest[1] == "approve", str(data.get("note", ""))
                )
                self._send_json(result)
                return
        raise SiteError("Not found", 404)


class LunaServer(ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = True

    def __init__(self, address: tuple[str, int], registry: Registry):
        self.registry = registry
        super().__init__(address, Handler)


def main(argv: Optional[list[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    serve = sub.add_parser("serve")
    serve.add_argument("--host", default="127.0.0.1")
    serve.add_argument("--port", type=int, default=int(os.environ.get("LUNA_SITE_PORT", "8080")))
    init_db = sub.add_parser("init-db")
    admin = sub.add_parser("create-admin")
    admin.add_argument("--username", required=True)
    admin.add_argument("--email", required=True)
    admin.add_argument("--password", required=True)
    args = parser.parse_args(argv)
    config = SiteConfig.from_env()
    registry = Registry(config)
    if args.command == "init-db":
        print(f"initialized {config.db_path}")
        return 0
    if args.command == "create-admin":
        try:
            user = registry.create_admin(args.username, args.email, args.password)
        except SiteError as exc:
            print(f"error: {exc}", file=sys.stderr)
            return 2
        print(json.dumps(user, ensure_ascii=False))
        return 0
    if args.command == "serve":
        server = LunaServer((args.host, args.port), registry)
        print(f"Luna Plugins listening on http://{args.host}:{args.port} (public: {config.public_url})", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
        finally:
            server.server_close()
        return 0
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
