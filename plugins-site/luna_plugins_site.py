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
import base64
import hashlib
import hmac
import html
import io
import json
import math
import os
import re
import secrets
import shutil
import sqlite3
import stat
import subprocess
import sys
import tarfile
import threading
import time
import zipfile
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
from email.message import EmailMessage
from http import cookies
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any, Optional
from urllib.parse import parse_qs, quote, unquote, urlparse

PLUGIN_API = 1
IMAGE_EXTENSIONS = {".png", ".jpg", ".jpeg", ".webp", ".gif"}
IMAGE_MIME = {
    ".png": "image/png",
    ".jpg": "image/jpeg",
    ".jpeg": "image/jpeg",
    ".webp": "image/webp",
    ".gif": "image/gif",
}
SETTING_TYPES = {"text", "number", "bool", "select"}
PLACEMENTS = {
    "desktop",
    "panel",
    "popup-calendar",
    "popup-settings",
    "popup-quick",
    "popup-notifications",
}
PERMISSIONS = {"network", "system"}
MAX_NETWORK_HOSTS = 16


def valid_host_pattern(pattern: str) -> bool:
    """Host pattern for `network_hosts`: `api.example.com` or `*.example.com`."""
    if not isinstance(pattern, str):
        return False
    host = pattern[2:] if pattern.startswith("*.") else pattern
    if not host or len(host) > 253 or host.startswith(".") or host.endswith(".") or "*" in host:
        return False
    for label in host.split("."):
        if not label or len(label) > 63 or label.startswith("-") or label.endswith("-"):
            return False
        if not all(ch.isascii() and (ch.isalnum() or ch == "-") for ch in label):
            return False
    return True


# Defence in depth on upload: the client sandbox removes these globals, so a
# plugin reaching for them is either broken or hostile.
FORBIDDEN_LUA_RE = re.compile(
    r"(?:\b(?:os|io|package|debug)\s*\.|"
    r"\b(?:require|dofile|loadfile|loadstring|load|collectgarbage)\s*\(|"
    r"\bstring\s*\.\s*dump)"
)


def strip_lua_comments_and_strings(source: str) -> str:
    """Blank out Lua comments and string literals before scanning the code."""
    out: list[str] = []
    i = 0
    n = len(source)

    def long_bracket(pos: int):
        if pos >= n or source[pos] != "[":
            return None
        j = pos + 1
        level = 0
        while j < n and source[j] == "=":
            level += 1
            j += 1
        if j < n and source[j] == "[":
            return level, j + 1
        return None

    while i < n:
        ch = source[i]
        if ch == "-" and source.startswith("--", i):
            bracket = long_bracket(i + 2)
            if bracket:
                level, start = bracket
                close = "]" + "=" * level + "]"
                end = source.find(close, start)
                i = n if end == -1 else end + len(close)
            else:
                end = source.find("\n", i)
                i = n if end == -1 else end
            out.append(" ")
            continue
        if ch in ("'", '"'):
            quote = ch
            i += 1
            while i < n:
                if source[i] == "\\":
                    i += 2
                    continue
                if source[i] == quote:
                    i += 1
                    break
                if source[i] == "\n":
                    i += 1
                    break
                i += 1
            out.append(" ")
            continue
        if ch == "[":
            bracket = long_bracket(i)
            if bracket:
                level, start = bracket
                close = "]" + "=" * level + "]"
                end = source.find(close, start)
                i = n if end == -1 else end + len(close)
                out.append(" ")
                continue
        out.append(ch)
        i += 1
    return "".join(out)
CATEGORIES = {"Widgets", "System", "Media", "Productivity", "Development", "Other"}
ID_RE = re.compile(r"^[a-z0-9][a-z0-9._-]{0,63}$")
SETTING_KEY_RE = re.compile(r"^[a-z][a-z0-9_.-]{0,63}$")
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


class FieldCipher:
    """Small stdlib-only envelope cipher for sensitive fields at rest.

    Uses HMAC-SHA256 as a counter-mode stream PRF (separate encryption and MAC
    keys) with encrypt-then-MAC and a random 128-bit nonce. Tokens are prefixed
    with ``enc:v1:`` so legacy plaintext values remain readable during migration.
    """

    PREFIX = "enc:v1:"

    def __init__(self, master_key: bytes):
        if len(master_key) < 32:
            raise SiteError("Encryption key must be at least 32 bytes.", 500)
        self._enc_key = hmac.new(master_key, b"luna-plugins:enc", hashlib.sha256).digest()
        self._mac_key = hmac.new(master_key, b"luna-plugins:mac", hashlib.sha256).digest()
        self._index_key = hmac.new(master_key, b"luna-plugins:index", hashlib.sha256).digest()

    def is_encrypted(self, value: str) -> bool:
        return value.startswith(self.PREFIX)

    def _keystream(self, nonce: bytes, length: int) -> bytes:
        out = bytearray()
        counter = 0
        while len(out) < length:
            block = hmac.new(
                self._enc_key, nonce + counter.to_bytes(8, "big"), hashlib.sha256
            ).digest()
            out.extend(block)
            counter += 1
        return bytes(out[:length])

    def encrypt(self, plaintext: str) -> str:
        raw = plaintext.encode("utf-8")
        nonce = os.urandom(16)
        stream = self._keystream(nonce, len(raw))
        ciphertext = bytes(a ^ b for a, b in zip(raw, stream))
        tag = hmac.new(self._mac_key, nonce + ciphertext, hashlib.sha256).digest()[:16]
        token = base64.urlsafe_b64encode(nonce + tag + ciphertext).decode("ascii")
        return self.PREFIX + token

    def decrypt(self, value: str) -> str:
        if not self.is_encrypted(value):
            return value
        try:
            blob = base64.urlsafe_b64decode(value[len(self.PREFIX):].encode("ascii"))
            if len(blob) < 32:
                raise ValueError("short token")
            nonce, tag, ciphertext = blob[:16], blob[16:32], blob[32:]
            expected = hmac.new(self._mac_key, nonce + ciphertext, hashlib.sha256).digest()[:16]
            if not hmac.compare_digest(tag, expected):
                raise ValueError("authentication failed")
            stream = self._keystream(nonce, len(ciphertext))
            return bytes(a ^ b for a, b in zip(ciphertext, stream)).decode("utf-8")
        except Exception as exc:
            raise SiteError(f"Cannot decrypt stored field: {exc}", 500) from None

    def lookup(self, value: str) -> str:
        return hmac.new(self._index_key, value.encode("utf-8"), hashlib.sha256).hexdigest()

    @staticmethod
    def load_or_create(path: Path) -> "FieldCipher":
        if path.is_file():
            key = path.read_bytes().strip()
            if len(key) < 32:
                raise SiteError(f"Encryption key file too short: {path}", 500)
            return FieldCipher(key)
        path.parent.mkdir(parents=True, exist_ok=True)
        key = os.urandom(32)
        path.write_bytes(key)
        try:
            os.chmod(path, 0o600)
        except OSError:
            pass
        return FieldCipher(key)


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
    # Klucz szyfrowania danych wrażliwych (domyślnie $LUNA_SITE_DATA/secret.key).
    key_file: Optional[Path] = None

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
            key_file=Path(os.environ["LUNA_SITE_KEY_FILE"])
            if os.environ.get("LUNA_SITE_KEY_FILE")
            else None,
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
        key_path = config.key_file or (config.data_dir / "secret.key")
        self.cipher = FieldCipher.load_or_create(key_path)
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
                    banned INTEGER NOT NULL DEFAULT 0,
                    ban_reason TEXT NOT NULL DEFAULT '',
                    email_hash TEXT,
                    terms_accepted_at TEXT,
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
                CREATE TABLE IF NOT EXISTS settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS logs (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    created_at TEXT NOT NULL,
                    actor TEXT NOT NULL DEFAULT '',
                    action TEXT NOT NULL,
                    target TEXT NOT NULL DEFAULT '',
                    detail TEXT NOT NULL DEFAULT ''
                );
                """
            )
            columns = {row["name"] for row in conn.execute("PRAGMA table_info(users)")}
            if "banned" not in columns:
                conn.execute("ALTER TABLE users ADD COLUMN banned INTEGER NOT NULL DEFAULT 0")
            if "ban_reason" not in columns:
                conn.execute("ALTER TABLE users ADD COLUMN ban_reason TEXT NOT NULL DEFAULT ''")
            if "email_hash" not in columns:
                conn.execute("ALTER TABLE users ADD COLUMN email_hash TEXT")
            if "terms_accepted_at" not in columns:
                conn.execute("ALTER TABLE users ADD COLUMN terms_accepted_at TEXT")
            # Encrypt legacy plaintext emails and populate keyed lookup hashes.
            for row in conn.execute("SELECT id, email, email_hash FROM users").fetchall():
                plain = self.cipher.decrypt(row["email"])
                stored = row["email"] if self.cipher.is_encrypted(row["email"]) else self.cipher.encrypt(plain)
                digest = self.cipher.lookup(plain)
                if stored != row["email"] or digest != row["email_hash"]:
                    conn.execute(
                        "UPDATE users SET email = ?, email_hash = ? WHERE id = ?",
                        (stored, digest, row["id"]),
                    )
            conn.execute(
                "CREATE UNIQUE INDEX IF NOT EXISTS idx_users_email_hash ON users(email_hash)"
            )
            # Older builds logged the plaintext e-mail in the register event.
            conn.execute(
                "UPDATE logs SET detail = 'registration' "
                "WHERE action = 'register' AND detail LIKE '%@%'"
            )

    # ── Settings / logs ────────────────────────────────────────────────────

    DEFAULT_SETTINGS = {
        "registration_enabled": "1",
        "require_email_verification": "1",
        "block_disposable_emails": "1",
    }

    def _settings_raw(self, conn: sqlite3.Connection) -> dict[str, str]:
        raw = dict(self.DEFAULT_SETTINGS)
        for row in conn.execute("SELECT key, value FROM settings").fetchall():
            raw[row["key"]] = row["value"]
        return raw

    def get_settings(self) -> dict:
        with self.connect() as conn:
            raw = self._settings_raw(conn)
        return {key: raw.get(key, default) == "1" for key, default in self.DEFAULT_SETTINGS.items()}

    def public_settings(self) -> dict:
        settings = self.get_settings()
        return {
            "registration_enabled": settings["registration_enabled"],
            "require_email_verification": settings["require_email_verification"],
        }

    def update_settings(self, actor: dict, values: dict) -> dict:
        def as_bool(value) -> bool:
            if isinstance(value, bool):
                return value
            if isinstance(value, (int, float)):
                return value != 0
            if isinstance(value, str):
                return value.strip().lower() in ("1", "true", "yes", "on", "tak")
            return False

        with self._lock:
            with self.connect() as conn:
                for key in self.DEFAULT_SETTINGS:
                    if key in values:
                        val = "1" if as_bool(values[key]) else "0"
                        conn.execute(
                            "INSERT OR REPLACE INTO settings (key, value) VALUES (?, ?)",
                            (key, val),
                        )
        updated = self.get_settings()
        self.log(actor["username"], "settings.update", "settings", json.dumps(updated))
        return updated

    def log(self, actor: str, action: str, target: str = "", detail: str = "") -> None:
        with self.connect() as conn:
            conn.execute(
                "INSERT INTO logs (created_at, actor, action, target, detail) VALUES (?, ?, ?, ?, ?)",
                (iso(now_utc()), actor or "", action, target or "", detail or ""),
            )

    def admin_logs(self, limit: int = 100) -> list[dict]:
        safe_limit = max(1, min(int(limit), 500))
        with self.connect() as conn:
            rows = conn.execute(
                "SELECT id, created_at, actor, action, target, detail FROM logs "
                "ORDER BY id DESC LIMIT ?",
                (safe_limit,),
            ).fetchall()
        return [dict(row) for row in rows]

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

    def register(
        self,
        username: str,
        email: str,
        password: str,
        language: str = "pl",
        accept_terms: bool = True,
    ) -> dict:
        username = username.strip().lower()
        email = email.strip().lower()
        language = language if language in ("pl", "en", "de") else "pl"
        settings = self.get_settings()
        if not accept_terms:
            raise SiteError("Musisz zaakceptować regulamin i politykę prywatności.", 400)
        if not settings["registration_enabled"]:
            raise SiteError("Rejestracja jest obecnie wyłączona.", 403)
        if not USER_RE.match(username):
            raise SiteError("Nazwa użytkownika: 3–32 znaki [a-z0-9._-].", 400)
        if not EMAIL_RE.match(email):
            raise SiteError("Nieprawidłowy adres e-mail.", 400)
        if settings["block_disposable_emails"] and self.is_disposable_email(email):
            raise SiteError("Adresy tymczasowe/jednorazowe są zablokowane.", 400)
        if len(password) < 10:
            raise SiteError("Hasło musi mieć co najmniej 10 znaków.", 400)
        salt = secrets.token_bytes(16)
        require_verification = settings["require_email_verification"]
        token = secrets.token_urlsafe(32) if require_verification else None
        token_hash = sha256_hex(token.encode("utf-8")) if token else None
        expires = iso(now_utc() + timedelta(hours=24)) if require_verification else None
        now = iso(now_utc())
        encrypted_email = self.cipher.encrypt(email)
        email_hash = self.cipher.lookup(email)
        with self.connect() as conn:
            try:
                cur = conn.execute(
                    """INSERT INTO users
                       (username, email, email_hash, pw_salt, pw_hash, language, verified,
                        terms_accepted_at, verify_token_hash, verify_expires, created_at)
                       VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
                    (
                        username,
                        encrypted_email,
                        email_hash,
                        salt.hex(),
                        password_hash(password, salt),
                        language,
                        0 if require_verification else 1,
                        now,
                        token_hash,
                        expires,
                        now,
                    ),
                )
            except sqlite3.IntegrityError:
                raise SiteError("Użytkownik lub e-mail już istnieje.", 409) from None
            user_id = cur.lastrowid
        self.log(username, "register", username, "registration")
        result = {
            "id": user_id,
            "username": username,
            "email": email,
            "verified": not require_verification,
        }
        if require_verification and token:
            verify_url = self.config.url(f"/verify?token={quote(token)}")
            self.send_verification(email, username, verify_url, language)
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
            username = row["username"]
        self.log(username, "verify_email", username)
        return {"id": row["id"], "username": username, "verified": True}

    def resend_verification(self, email: str) -> dict:
        email = email.strip().lower()
        email_hash = self.cipher.lookup(email)
        with self.connect() as conn:
            row = conn.execute(
                "SELECT id, username, verified, language FROM users WHERE email_hash = ?",
                (email_hash,),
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
        identifier_hash = self.cipher.lookup(identifier)
        with self.connect() as conn:
            row = conn.execute(
                "SELECT id, username, email, pw_salt, pw_hash, role, verified, banned, language "
                "FROM users WHERE username = ? OR email_hash = ?",
                (identifier, identifier_hash),
            ).fetchone()
            if row is None or not hmac.compare_digest(
                row["pw_hash"], password_hash(password, bytes.fromhex(row["pw_salt"]))
            ):
                raise SiteError("Nieprawidłowa nazwa użytkownika lub hasło.", 401)
            if row["banned"]:
                raise SiteError("Konto zostało zablokowane.", 403)
            if not row["verified"]:
                raise SiteError("Potwierdź najpierw adres e-mail.", 403)
            token = secrets.token_urlsafe(32)
            token_hash = sha256_hex(token.encode("utf-8"))
            expires = iso(now_utc() + timedelta(days=SESSION_DAYS))
            conn.execute(
                "INSERT INTO sessions (token_hash, user_id, expires_at, created_at) VALUES (?, ?, ?, ?)",
                (token_hash, row["id"], expires, iso(now_utc())),
            )
            result = {
                "token": token,
                "expires_at": expires,
                "user": {
                    "id": row["id"],
                    "username": row["username"],
                    "email": self.cipher.decrypt(row["email"]),
                    "role": row["role"],
                    "language": row["language"],
                },
            }
            log_actor = row["username"]
            log_role = row["role"]
        self.log(log_actor, "login", log_actor, log_role)
        return result

    def logout(self, token: str) -> None:
        with self.connect() as conn:
            conn.execute("DELETE FROM sessions WHERE token_hash = ?", (sha256_hex(token.encode("utf-8")),))

    def session_user(self, token: Optional[str]) -> Optional[dict]:
        if not token:
            return None
        token_hash = sha256_hex(token.encode("utf-8"))
        with self.connect() as conn:
            row = conn.execute(
                """SELECT u.id, u.username, u.email, u.role, u.verified, u.banned,
                          u.ban_reason, u.language, u.created_at, s.expires_at
                   FROM sessions s JOIN users u ON u.id = s.user_id
                   WHERE s.token_hash = ?""",
                (token_hash,),
            ).fetchone()
            if row is None:
                return None
            if row["banned"]:
                conn.execute("DELETE FROM sessions WHERE token_hash = ?", (token_hash,))
                return None
            if parse_iso(row["expires_at"]) < now_utc():
                conn.execute("DELETE FROM sessions WHERE token_hash = ?", (token_hash,))
                return None
            return {
                "id": row["id"],
                "username": row["username"],
                "email": self.cipher.decrypt(row["email"]),
                "role": row["role"],
                "verified": bool(row["verified"]),
                "language": row["language"],
                "created_at": row["created_at"],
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
        encrypted_email = self.cipher.encrypt(email)
        email_hash = self.cipher.lookup(email)
        with self.connect() as conn:
            try:
                cur = conn.execute(
                    """INSERT INTO users
                       (username, email, email_hash, pw_salt, pw_hash, role, verified, created_at)
                       VALUES (?, ?, ?, ?, ?, 'admin', 1, ?)""",
                    (
                        username,
                        encrypted_email,
                        email_hash,
                        salt.hex(),
                        password_hash(password, salt),
                        iso(now_utc()),
                    ),
                )
            except sqlite3.IntegrityError:
                conn.execute(
                    """UPDATE users SET role = 'admin', pw_salt = ?, pw_hash = ?, verified = 1,
                              email = ?, email_hash = ?, banned = 0, ban_reason = ''
                       WHERE username = ? OR email_hash = ?""",
                    (
                        salt.hex(),
                        password_hash(password, salt),
                        encrypted_email,
                        email_hash,
                        username,
                        email_hash,
                    ),
                )
                row = conn.execute(
                    "SELECT id, username FROM users WHERE username = ? OR email_hash = ?",
                    (username, email_hash),
                ).fetchone()
                return {
                    "id": row["id"],
                    "username": row["username"],
                    "email": email,
                    "role": "admin",
                }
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
        raw_hosts = manifest.get("network_hosts", [])
        if raw_hosts is None:
            raw_hosts = []
        if not isinstance(raw_hosts, list) or len(raw_hosts) > MAX_NETWORK_HOSTS:
            raise SiteError(
                f"plugin.json: network_hosts must be a list (max {MAX_NETWORK_HOSTS}).", 400
            )
        network_hosts: list[str] = []
        for host in raw_hosts:
            if not valid_host_pattern(host):
                raise SiteError(f"plugin.json: invalid network host {host!r}.", 400)
            if host in network_hosts:
                raise SiteError("plugin.json: duplicate network host.", 400)
            network_hosts.append(host)
        if network_hosts and "network" not in permissions:
            raise SiteError("plugin.json: network_hosts requires the network permission.", 400)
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

        pseudo_app = manifest.get("pseudo_app", manifest.get("app", False))
        if not isinstance(pseudo_app, bool):
            raise SiteError("plugin.json: pseudo_app must be a bool.", 400)
        raw_app_icon = manifest.get("app_icon")
        if raw_app_icon is not None and not isinstance(raw_app_icon, str):
            raise SiteError("plugin.json: app_icon must be a string.", 400)
        app_icon = clean_text(raw_app_icon, 64) if raw_app_icon else None

        raw_images = manifest.get("images", manifest.get("screenshots", []))
        if raw_images is None:
            raw_images = []
        if not isinstance(raw_images, list):
            raise SiteError("plugin.json: images must be a list.", 400)
        if len(raw_images) > 8:
            raise SiteError("plugin.json: too many images (max 8).", 400)
        images: list[str] = []
        for image in raw_images:
            if not isinstance(image, str) or not valid_relative_path(image):
                raise SiteError("plugin.json: invalid image path.", 400)
            if Path(image).suffix.lower() not in IMAGE_EXTENSIONS:
                raise SiteError(f"plugin.json: unsupported image type {image!r}.", 400)
            if image in images:
                raise SiteError("plugin.json: duplicate image.", 400)
            images.append(image)

        raw_settings = manifest.get("settings", [])
        if raw_settings is None:
            raw_settings = []
        if not isinstance(raw_settings, list):
            raise SiteError("plugin.json: settings must be a list.", 400)
        if len(raw_settings) > 32:
            raise SiteError("plugin.json: too many settings (max 32).", 400)

        def number_field(item: dict, name: str) -> Optional[float]:
            value = item.get(name)
            if value is None:
                return None
            if isinstance(value, bool) or not isinstance(value, (int, float)):
                raise SiteError(f"plugin.json: setting {name} must be a number.", 400)
            number = float(value)
            if not math.isfinite(number):
                raise SiteError(f"plugin.json: setting {name} must be finite.", 400)
            return number

        settings: list[dict] = []
        seen_keys: set[str] = set()
        for item in raw_settings:
            if not isinstance(item, dict):
                raise SiteError("plugin.json: each setting must be an object.", 400)
            key = item.get("key")
            if not isinstance(key, str) or not SETTING_KEY_RE.match(key):
                raise SiteError("plugin.json: invalid setting key.", 400)
            if key in seen_keys:
                raise SiteError(f"plugin.json: duplicate setting key {key!r}.", 400)
            seen_keys.add(key)
            kind = item.get("type", "text")
            if kind not in SETTING_TYPES:
                raise SiteError(
                    f"plugin.json: setting {key!r}: unknown type {kind!r}.", 400
                )
            options: list[dict] = []
            if kind == "select":
                raw_options = item.get("options")
                if not isinstance(raw_options, list) or not raw_options:
                    raise SiteError(
                        f"plugin.json: select setting {key!r} requires options.", 400
                    )
                if len(raw_options) > 64:
                    raise SiteError("plugin.json: too many setting options.", 400)
                for option in raw_options:
                    if isinstance(option, str):
                        opt_value = clean_text(option, 64)
                        opt_label = opt_value
                    elif isinstance(option, dict):
                        opt_value = clean_text(option.get("value", ""), 64)
                        opt_label = clean_text(option.get("label", ""), 128) or opt_value
                    else:
                        raise SiteError("plugin.json: invalid setting option.", 400)
                    if not opt_value:
                        raise SiteError("plugin.json: empty setting option.", 400)
                    if any(existing["value"] == opt_value for existing in options):
                        raise SiteError("plugin.json: duplicate setting option.", 400)
                    options.append({"value": opt_value, "label": opt_label})
            default = item.get("default")
            if default is not None:
                if kind == "bool":
                    if not isinstance(default, bool):
                        raise SiteError(
                            f"plugin.json: setting {key!r} default must be a bool.", 400
                        )
                elif kind == "number":
                    if isinstance(default, bool) or not isinstance(default, (int, float)):
                        raise SiteError(
                            f"plugin.json: setting {key!r} default must be a number.", 400
                        )
                    if not math.isfinite(float(default)):
                        raise SiteError(
                            f"plugin.json: setting {key!r} default must be finite.", 400
                        )
                else:
                    if not isinstance(default, str):
                        raise SiteError(
                            f"plugin.json: setting {key!r} default must be a string.", 400
                        )
                    default = clean_text(default, 512)
                    if kind == "select" and not any(
                        opt["value"] == default for opt in options
                    ):
                        raise SiteError(
                            f"plugin.json: setting {key!r} default is not an option.", 400
                        )
            minimum = number_field(item, "min")
            maximum = number_field(item, "max")
            step = number_field(item, "step")
            if minimum is not None and maximum is not None and minimum > maximum:
                raise SiteError(f"plugin.json: setting {key!r}: min > max.", 400)
            label_key = item.get("label_key")
            description_key = item.get("description_key")
            settings.append(
                {
                    "key": key,
                    "type": kind,
                    "label": clean_text(item.get("label", ""), 128) or key,
                    "label_key": clean_text(label_key, 128) if label_key else None,
                    "description": clean_text(item.get("description", ""), 512) or None,
                    "description_key": clean_text(description_key, 128)
                    if description_key
                    else None,
                    "default": default,
                    "options": options,
                    "min": minimum,
                    "max": maximum,
                    "step": step,
                    "unit": clean_text(item.get("unit", ""), 16) if item.get("unit") else None,
                }
            )

        raw_style = manifest.get("style", {})
        if raw_style is None:
            raw_style = {}
        if not isinstance(raw_style, dict):
            raise SiteError("plugin.json: style must be an object.", 400)
        style: dict[str, Any] = {}
        if raw_style.get("accent") is not None:
            accent = raw_style["accent"]
            if not isinstance(accent, str):
                raise SiteError("plugin.json: style.accent must be a string.", 400)
            accent = accent.strip()
            if accent and not re.match(r"^#[0-9A-Fa-f]{6}$", accent):
                raise SiteError("plugin.json: style.accent must be #rrggbb.", 400)
            style["accent"] = accent
        for style_key in (
            "compact",
            "show_title",
            "show_subtitle",
            "show_body",
            "show_items",
            "show_progress",
        ):
            if style_key in raw_style:
                if not isinstance(raw_style[style_key], bool):
                    raise SiteError(
                        f"plugin.json: style.{style_key} must be a bool.", 400
                    )
                style[style_key] = raw_style[style_key]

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
            "network_hosts": network_hosts,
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
            "images": images,
            "pseudo_app": pseudo_app,
            "app_icon": app_icon,
            "settings": settings,
            "style": style,
            "api": PLUGIN_API,
        }
        return result

    def _extract_archive_files(self, data: bytes) -> tuple[dict[str, bytes], bool]:
        """Extract a .tar.gz or .zip archive into a safe {name: bytes} map."""

        def clean_name(raw: str) -> str:
            name = raw.replace("\\", "/")
            while name.startswith("./"):
                name = name[2:]
            return name

        files: dict[str, bytes] = {}
        seen: set[str] = set()
        total = 0
        if data[:2] == b"\x1f\x8b":
            try:
                tf = tarfile.open(fileobj=io.BytesIO(data), mode="r:gz")
            except (tarfile.TarError, OSError) as exc:
                raise SiteError(f"Invalid .tar.gz archive: {exc}", 400) from None
            with tf:
                for member in tf.getmembers():
                    name = clean_name(member.name)
                    if name.startswith("/") or any(part == ".." for part in name.split("/")):
                        raise SiteError(f"Unsafe archive path: {name}", 400)
                    if (
                        member.issym()
                        or member.islnk()
                        or member.ischr()
                        or member.isblk()
                        or member.isfifo()
                    ):
                        raise SiteError(f"Unsupported archive entry: {name}", 400)
                    if member.isdir() or not member.isfile():
                        continue
                    if not name or name.startswith("__MACOSX/") or name.endswith("/.DS_Store"):
                        continue
                    if name in seen:
                        raise SiteError(f"Duplicate archive entry: {name}", 400)
                    if len(files) >= MAX_ARCHIVE_FILES or member.size > MAX_FILE_BYTES:
                        raise SiteError("Archive too large or contains too many files.", 400)
                    extracted = tf.extractfile(member)
                    if extracted is None:
                        continue
                    content = extracted.read(MAX_FILE_BYTES + 1)
                    if len(content) > MAX_FILE_BYTES:
                        raise SiteError("Archive contains a file that is too large.", 400)
                    total += len(content)
                    if total > MAX_UNPACKED_BYTES:
                        raise SiteError("Archive unpacks to too much data.", 400)
                    files[name] = content
                    seen.add(name)
            if not files:
                raise SiteError("Archive is empty.", 400)
            return files, False

        if not zipfile.is_zipfile(io.BytesIO(data)):
            raise SiteError("Invalid archive — expected .tar.gz or .zip.", 400)
        try:
            zf = zipfile.ZipFile(io.BytesIO(data))
        except (zipfile.BadZipFile, OSError) as exc:
            raise SiteError(f"Invalid .zip archive: {exc}", 400) from None
        with zf:
            infos = zf.infolist()
            if len(infos) > MAX_ARCHIVE_FILES * 2:
                raise SiteError("Archive contains too many files.", 400)
            for info in infos:
                name = clean_name(info.filename)
                if info.is_dir() or name.endswith("/"):
                    if name.startswith("/") or any(part == ".." for part in name.split("/")):
                        raise SiteError(f"Unsafe archive path: {name}", 400)
                    continue
                if not name or name.startswith("/") or any(part == ".." for part in name.split("/")):
                    raise SiteError(f"Unsafe archive path: {name}", 400)
                if name.startswith("__MACOSX/") or name.endswith("/.DS_Store"):
                    continue
                if info.flag_bits & 0x1:
                    raise SiteError(f"Encrypted archive entries are not supported: {name}", 400)
                mode = info.external_attr >> 16
                if mode and (
                    stat.S_ISLNK(mode)
                    or stat.S_ISCHR(mode)
                    or stat.S_ISBLK(mode)
                    or stat.S_ISFIFO(mode)
                    or stat.S_ISSOCK(mode)
                ):
                    raise SiteError(f"Unsupported archive entry: {name}", 400)
                if name in seen:
                    raise SiteError(f"Duplicate archive entry: {name}", 400)
                if len(files) >= MAX_ARCHIVE_FILES or info.file_size > MAX_FILE_BYTES:
                    raise SiteError("Archive too large or contains too many files.", 400)
                try:
                    with zf.open(info) as entry:
                        content = entry.read(MAX_FILE_BYTES + 1)
                except (zipfile.BadZipFile, RuntimeError, OSError) as exc:
                    raise SiteError(f"Cannot read .zip entry {name}: {exc}", 400) from None
                if len(content) > MAX_FILE_BYTES:
                    raise SiteError("Archive contains a file that is too large.", 400)
                total += len(content)
                if total > MAX_UNPACKED_BYTES:
                    raise SiteError("Archive unpacks to too much data.", 400)
                files[name] = content
                seen.add(name)
        if not files:
            raise SiteError("Archive is empty.", 400)
        return files, True

    @staticmethod
    def _files_to_targz(files: dict[str, bytes]) -> bytes:
        buffer = io.BytesIO()
        with tarfile.open(fileobj=buffer, mode="w:gz") as tf:
            for name in sorted(files):
                content = files[name]
                info = tarfile.TarInfo(name)
                info.size = len(content)
                info.mode = 0o644
                info.mtime = 0
                tf.addfile(info, io.BytesIO(content))
        return buffer.getvalue()

    def _scan_lua_forbidden(self, files: dict[str, bytes], prefix: str) -> None:
        """Reject Lua code that touches APIs removed by the plugin sandbox."""
        for name, content in files.items():
            if not name.lower().endswith(".lua"):
                continue
            if prefix and not name.startswith(prefix):
                continue
            try:
                source = content.decode("utf-8")
            except UnicodeDecodeError:
                raise SiteError(f"Lua script {name!r} is not valid UTF-8.", 400) from None
            match = FORBIDDEN_LUA_RE.search(strip_lua_comments_and_strings(source))
            if match:
                raise SiteError(
                    f"Lua script {name!r} uses blocked API {match.group(0)!r}. "
                    "Plugins run in a sandbox without os, io, package, debug, require or load.",
                    400,
                )

    def inspect_archive(self, data: bytes) -> tuple[dict, str]:
        manifest, plugin_id, _, _ = self._inspect_archive(data)
        return manifest, plugin_id

    def _inspect_archive(self, data: bytes) -> tuple[dict, str, bytes, str]:
        if not data or len(data) > MAX_ARCHIVE_BYTES:
            raise SiteError("Archive is empty or too large.", 400)
        files, is_zip = self._extract_archive_files(data)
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
        self._scan_lua_forbidden(files, prefix)
        canonical = self._files_to_targz(files) if is_zip else data
        return manifest, manifest["id"], canonical, "zip" if is_zip else "tar.gz"

    def submit_plugin(self, user: dict, archive: bytes) -> dict:
        manifest, plugin_id, canonical, source_format = self._inspect_archive(archive)
        digest = sha256_hex(canonical)
        archive_name = f"{plugin_id}-{manifest['version']}-{digest[:16]}.tar.gz"
        pending_path = self.config.storage_dir / "pending" / archive_name
        with self._lock:
            pending_path.write_bytes(canonical)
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
                        len(canonical),
                        archive_name,
                        iso(now_utc()),
                    ),
                )
                submission_id = cur.lastrowid
        self.log(
            user["username"],
            "plugin.submit",
            f"{plugin_id}@{manifest['version']}",
            f"{source_format} {len(canonical)}B",
        )
        return {
            "id": submission_id,
            "plugin_id": plugin_id,
            "version": manifest["version"],
            "status": "pending",
            "sha256": digest,
            "size": len(canonical),
            "source_format": source_format,
        }

    # ── Moderation / catalog ────────────────────────────────────────────────

    def admin_submissions(self, status: Optional[str] = None) -> list[dict]:
        query = (
            "SELECT s.*, u.username AS uploader_username, u.email AS uploader_email "
            "FROM submissions s LEFT JOIN users u ON u.id = s.uploader_id"
        )
        params: tuple = ()
        if status:
            query += " WHERE s.status = ?"
            params = (status,)
        query += " ORDER BY s.created_at DESC"
        with self.connect() as conn:
            rows = conn.execute(query, params).fetchall()
        out = []
        for row in rows:
            item = dict(row)
            if item.get("uploader_email"):
                item["uploader_email"] = self.cipher.decrypt(item["uploader_email"])
            item["manifest"] = json.loads(item.pop("manifest_json"))
            out.append(item)
        return out

    def user_submissions(self, user_id: int) -> list[dict]:
        with self.connect() as conn:
            rows = conn.execute(
                "SELECT id, plugin_id, version, manifest_json, status, note, created_at "
                "FROM submissions WHERE uploader_id = ? ORDER BY id DESC LIMIT 100",
                (user_id,),
            ).fetchall()
        out = []
        for row in rows:
            item = dict(row)
            item["manifest"] = json.loads(item.pop("manifest_json"))
            out.append(item)
        return out

    def admin_overview(self, me: Optional[dict] = None) -> dict:
        with self.connect() as conn:
            one = lambda sql: conn.execute(sql).fetchone()[0]
            counts = {
                "users": one("SELECT COUNT(*) FROM users"),
                "verified_users": one("SELECT COUNT(*) FROM users WHERE verified = 1"),
                "admins": one("SELECT COUNT(*) FROM users WHERE role = 'admin'"),
                "pending_submissions": one("SELECT COUNT(*) FROM submissions WHERE status = 'pending'"),
                "approved_submissions": one("SELECT COUNT(*) FROM submissions WHERE status = 'approved'"),
                "rejected_submissions": one("SELECT COUNT(*) FROM submissions WHERE status = 'rejected'"),
                "approved_plugins": one("SELECT COUNT(*) FROM approved_plugins"),
                "banned_users": one("SELECT COUNT(*) FROM users WHERE banned = 1"),
            }
            users = []
            for row in conn.execute(
                "SELECT id, username, email, role, verified, banned, ban_reason, "
                "language, created_at FROM users ORDER BY id DESC LIMIT 200"
            ).fetchall():
                item = dict(row)
                item["email"] = self.cipher.decrypt(item["email"])
                users.append(item)
            rows = conn.execute(
                "SELECT * FROM approved_plugins ORDER BY approved_at DESC"
            ).fetchall()
        approved = []
        for row in rows:
            manifest = json.loads(row["manifest_json"])
            approved.append(
                {
                    "id": row["plugin_id"],
                    "version": row["version"],
                    "name": manifest.get("name") or row["plugin_id"],
                    "description": manifest.get("description") or "",
                    "category": manifest.get("category") or "Other",
                    "approved_at": row["approved_at"],
                    "sha256": row["sha256"],
                    "size": row["size"],
                    "download_url": self.config.url(
                        f"/api/v1/plugins/{quote(row['plugin_id'])}/{quote(row['version'])}.tar.gz"
                    ),
                }
            )
        return {
            "counts": counts,
            "users": users,
            "approved": approved,
            "logs": self.admin_logs(100),
            "settings": self.get_settings(),
            "me": me,
        }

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
                result = {"id": submission_id, "status": status}
                plugin_ref = f"{row['plugin_id']}@{row['version']}"
        self.log(
            admin["username"],
            "plugin.approve" if approve else "plugin.reject",
            plugin_ref,
            clean_text(note, 1024),
        )
        return result

    def delete_plugin(self, admin: dict, plugin_id: str, version: str) -> dict:
        with self._lock:
            with self.connect() as conn:
                row = conn.execute(
                    "SELECT archive_name FROM approved_plugins WHERE plugin_id = ? AND version = ?",
                    (plugin_id, version),
                ).fetchone()
                if row is None:
                    raise SiteError("Nie znaleziono wtyczki w katalogu.", 404)
                conn.execute(
                    "DELETE FROM approved_plugins WHERE plugin_id = ? AND version = ?",
                    (plugin_id, version),
                )
                archive_name = row["archive_name"]
        path = self.config.storage_dir / "approved" / archive_name
        try:
            path.unlink(missing_ok=True)
        except OSError:
            pass
        self.log(admin["username"], "plugin.delete", f"{plugin_id}@{version}")
        return {"ok": True, "plugin_id": plugin_id, "version": version}

    def set_user_ban(
        self, admin: dict, user_id: int, banned: bool, reason: str = ""
    ) -> dict:
        reason = clean_text(reason, 256)
        with self._lock:
            with self.connect() as conn:
                row = conn.execute(
                    "SELECT id, username, role FROM users WHERE id = ?", (user_id,)
                ).fetchone()
                if row is None:
                    raise SiteError("Użytkownik nie istnieje.", 404)
                if row["id"] == admin["id"]:
                    raise SiteError("Nie można zablokować własnego konta.", 400)
                if row["role"] == "admin":
                    raise SiteError("Nie można zablokować konta administratora.", 400)
                conn.execute(
                    "UPDATE users SET banned = ?, ban_reason = ? WHERE id = ?",
                    (1 if banned else 0, reason if banned else "", user_id),
                )
                if banned:
                    conn.execute("DELETE FROM sessions WHERE user_id = ?", (user_id,))
                username = row["username"]
        action = "user.ban" if banned else "user.unban"
        self.log(admin["username"], action, username, reason if banned else "")
        return {"ok": True, "id": user_id, "username": username, "banned": banned, "ban_reason": reason if banned else ""}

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
            base = (
                f"/api/v1/plugins/{quote(row['plugin_id'])}/"
                f"{quote(row['version'])}/"
            )
            manifest["image_urls"] = [
                self.config.url(base + quote(str(image)))
                for image in (manifest.get("images") or [])
            ]
            manifest["sha256"] = row["sha256"]
            manifest["size"] = row["size"]
            manifest["approved_at"] = row["approved_at"]
            plugins.append(manifest)
        return {"updated": iso(now_utc()), "plugins": plugins}

    def plugin_image(
        self, plugin_id: str, version: str, image_path: str
    ) -> Optional[tuple[bytes, str]]:
        with self.connect() as conn:
            row = conn.execute(
                "SELECT archive_name, manifest_json FROM approved_plugins "
                "WHERE plugin_id = ? AND version = ?",
                (plugin_id, version),
            ).fetchone()
        if row is None:
            return None
        manifest = json.loads(row["manifest_json"])
        if image_path not in (manifest.get("images") or []):
            return None
        path = self.config.storage_dir / "approved" / row["archive_name"]
        if not path.is_file():
            return None
        try:
            with tarfile.open(path, mode="r:gz") as tf:
                members = tf.getmembers()

                def clean_name(raw: str) -> str:
                    name = raw.replace("\\", "/")
                    while name.startswith("./"):
                        name = name[2:]
                    return name

                manifest_name = next(
                    (
                        clean_name(member.name)
                        for member in members
                        if member.isfile()
                        and clean_name(member.name).rsplit("/", 1)[-1] == "plugin.json"
                    ),
                    None,
                )
                if manifest_name is None:
                    return None
                prefix = (
                    manifest_name.rsplit("/", 1)[0] + "/"
                    if "/" in manifest_name
                    else ""
                )
                target = prefix + image_path
                for member in members:
                    if not member.isfile() or clean_name(member.name) != target:
                        continue
                    extracted = tf.extractfile(member)
                    if extracted is None:
                        return None
                    data = extracted.read(MAX_FILE_BYTES + 1)
                    if len(data) > MAX_FILE_BYTES:
                        return None
                    mime = IMAGE_MIME.get(
                        Path(image_path).suffix.lower(), "application/octet-stream"
                    )
                    return data, mime
        except (tarfile.TarError, OSError, KeyError):
            return None
        return None

    def published_version(self, plugin_id: str) -> Optional[str]:
        with self.connect() as conn:
            row = conn.execute(
                "SELECT version FROM approved_plugins WHERE plugin_id = ? "
                "ORDER BY approved_at DESC LIMIT 1",
                (plugin_id,),
            ).fetchone()
        return row["version"] if row else None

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
        "skip": "Przejdź do treści",
        "title": "Luna Plugins — zweryfikowane wtyczki Lua",
        "subtitle": "Widgety do pulpitu, kalendarza i panelu ustawień.",
        "register": "Rejestracja",
        "terms_title": "Regulamin",
        "privacy_title": "Polityka prywatności",
        "accept_terms": "Akceptuję {terms} i {privacy}.",
        "legal_updated": "Ostatnia aktualizacja: 27 grudnia 2026",
        "login": "Zaloguj",
        "admin": "Panel administratora",
        "upload": "Dodaj wtyczkę",
        "home": "Wtyczki",
        "username": "Nazwa użytkownika",
        "email": "E-mail",
        "password": "Hasło",
        "send": "Wyślij",
        "download": "Pobierz .tar.gz",
        "category": "Kategoria",
        "pending": "Oczekujące zgłoszenia",
        "approve": "Akceptuj",
        "reject": "Odrzuć",
        "logout": "Wyloguj",
        "brand": "Luna",
        "crumb": "Wtyczki",
        "titlebar_center": "Luna · libLuna · Wtyczki",
        "docs": "Dokumentacja",
        "theme_light": "Jasny",
        "theme_dark": "Ciemny",
        "theme_auto": "Auto",
        "accent_label": "Kolor akcentu",
        "accent_title": "Kolor akcentu",
        "accent_sub": "tak jak w Ustawieniach Luny",
        "accent_note": "Wygląd to tokeny, nie stałe rozsiane po kodzie. Zmiana akcentu tutaj działa tak samo jak w Lunie — tylko na tej stronie.",
        "nav_registry": "Rejestr",
        "nav_account": "Konto",
        "nav_developer": "Dla deweloperów",
        "nav_catalog": "Katalog wtyczek",
        "nav_upload": "Dodaj wtyczkę",
        "nav_login": "Zaloguj się",
        "nav_register": "Utwórz konto",
        "nav_admin": "Panel administratora",
        "nav_docs": "Dokumentacja wtyczek",
        "nav_git": "Kod źródłowy",
        "nav_main": "Strona Luny",
        "status_title": "Zweryfikowany rejestr",
        "status_text": "Każda wtyczka ma potwierdzonego autora i akceptację administratora.",
        "status_link": "Zobacz katalog",
        "repo_git": "git.paganlinux.eu/luna",
        "repo_github": "GitHub (mirror)",
        "hero_eyebrow": "Rejestr wtyczek Lua",
        "hero_title": "Wtyczki, które ożywiają pulpit.",
        "hero_lead": "<strong>Luna Plugins</strong> to zweryfikowany rejestr wtyczek Lua 5.4 do środowiska Luna. Widgety trafiają na pulpit, panel, kalendarz, ustawienia i powiadomienia — w motywie i języku użytkownika.",
        "cta_upload": "Dodaj wtyczkę",
        "cta_register": "Utwórz konto",
        "cta_repo": "Kod projektu",
        "hero_note": "Lua 5.4 · sandbox bez os/io/package · weryfikacja e-mail i akceptacja administratora",
        "catalog_eyebrow": "Katalog",
        "catalog_title": "Zweryfikowane wtyczki",
        "catalog_lead": "Katalog jest tym samym plikiem JSON, który pobiera luna-plugin i Luna Store. Kategorie działają też jako filtr na stronie Plugins w sklepie.",
        "catalog_empty_title": "Katalog jest jeszcze pusty",
        "catalog_empty_text": "Pierwsza wtyczka pojawi się tutaj po przesłaniu archiwum, weryfikacji autora i akceptacji administratora.",
        "catalog_empty_cta": "Dodaj pierwszą wtyczkę",
        "all_categories": "Wszystkie",
        "cat_Widgets": "Widgety",
        "cat_System": "System",
        "cat_Media": "Media",
        "cat_Productivity": "Produktywność",
        "cat_Development": "Programowanie",
        "cat_Other": "Inne",
        "author": "Autor",
        "license": "Licencja",
        "feat_widgets_title": "Widgety wszędzie",
        "feat_widgets_text": "Desktop, panel, kalendarz, szybkie ustawienia i powiadomienia — jedno miejsce deklaracji w plugin.json.",
        "feat_sandbox_title": "Bezpieczny sandbox",
        "feat_sandbox_text": "Lua 5.4 bez dostępu do plików, procesów i modułów. Sieć tylko wtedy, gdy manifest deklaruje uprawnienie network.",
        "feat_store_title": "Sklep i CLI",
        "feat_store_text": "luna-plugin instaluje, aktualizuje i usuwa wtyczki; Luna Store pokazuje je na stronie Plugins z filtrem kategorii.",
        "api_eyebrow": "Dla twórców",
        "api_title": "Zainstaluj i przetestuj",
        "api_lead": "Opublikowane wtyczki są w jednym katalogu JSON. Do instalacji wystarczy luna-plugin, a do podglądu widgetu — zwykły CLI.",
        "api_card_label": "bash · luna-plugin",
        "api_copy": "Kopiuj",
        "api_copied": "Skopiowano",
        "api_toast": "Komendy skopiowane do schowka.",
        "api_notes_title": "Jak oddać wtyczkę",
        "api_note_1": "Zarejestruj konto i potwierdź e-mail (adresy tymczasowe są blokowane).",
        "api_note_2": "Przygotuj archiwum .tar.gz z plugin.json i plikiem Lua.",
        "api_note_3": "Wyślij je w panelu, a administrator zaakceptuje wersję.",
        "api_note_4": "Po akceptacji wtyczka pojawi się w katalogu i w Luna Store.",
        "auth_lead_register": "Konto autora jest potrzebne do wysyłania wtyczek. Po rejestracji sprawdź e-mail i kliknij link weryfikacyjny.",
        "auth_lead_login": "Zaloguj się, aby wysłać wtyczkę lub wejść do panelu administratora.",
        "auth_lang": "Język",
        "login_submit": "Zaloguj się",
        "register_submit": "Utwórz konto",
        "auth_success_login": "Zalogowano. Przenoszę do panelu wtyczek…",
        "auth_success_register": "Konto utworzone. Sprawdź e-mail i kliknij link weryfikacyjny.",
        "auth_error": "Nie udało się wykonać żądania.",
        "upload_lead": "Wgraj archiwum .tar.gz lub .zip z manifestem plugin.json i skryptem Lua. Archiwum ZIP jest automatycznie normalizowane do .tar.gz. Nowa wersja czeka na akceptację administratora.",
        "upload_req_0": "archiwum .tar.gz lub .zip z plugin.json w katalogu głównym lub jednym katalogu najwyższego poziomu",
        "upload_file": "Archiwum wtyczki",
        "upload_submit": "Wyślij do akceptacji",
        "upload_need_login": "Najpierw zaloguj się jako autor wtyczki.",
        "upload_success": "Wysłano {id} w wersji {version}. Status: oczekuje na akceptację.",
        "upload_error": "Nie udało się wysłać wtyczki.",
        "update_plugin": "Aktualizuj wtyczkę",
        "upload_update_hint": "Aktualizujesz wtyczkę {id} (wersja w rejestrze: {version}). Podnieś version w plugin.json i wgraj nowe archiwum — nowa wersja trafi do akceptacji.",
        "upload_requirements_title": "Wymagania archiwum",
        "upload_req_1": "plugin.json z polami id, name, version, entry, placements, category i api = 1",
        "upload_req_2": "kategoria: Widgets, System, Media, Productivity, Development lub Other",
        "upload_req_3": "bez ścieżek .., dowiązań symbolicznych i urządzeń",
        "upload_req_4": "maks. 8 MiB archiwum, 16 MiB po rozpakowaniu, 256 plików",
        "upload_req_5": "opcjonalnie: pseudo_app (true) i app_icon — pseudo-aplikacja w launcherze, a także images, settings i style",
        "upload_req_6": "skrypt Lua bez os, io, package, debug, require, dofile, load, loadstring i collectgarbage (piaskownica); sieć tylko z uprawnieniem network, opcjonalnie zawężona przez network_hosts",
        "admin_lead": "Przegląd rejestru: statystyki, zgłoszenia do akceptacji, opublikowane wtyczki i konta autorów.",
        "admin_need_login": "Zaloguj się kontem administratora, aby zobaczyć zgłoszenia.",
        "admin_empty": "Brak oczekujących zgłoszeń.",
        "admin_loading": "Ładowanie zgłoszeń…",
        "admin_approved": "Zaakceptowano wtyczkę.",
        "admin_rejected": "Odrzucono zgłoszenie.",
        "admin_action_error": "Nie udało się zaktualizować zgłoszenia.",
        "admin_submitted": "Wysłano",
        "session_as": "Zalogowano jako {username} ({role})",
        "stat_users": "Konta",
        "stat_verified": "Zweryfikowane e-maile",
        "stat_pending": "Oczekujące zgłoszenia",
        "stat_published": "Opublikowane wtyczki",
        "published_title": "Opublikowane wtyczki",
        "published_empty": "Nie ma jeszcze opublikowanych wtyczek.",
        "users_title": "Konta autorów",
        "users_empty": "Brak kont.",
        "verified_badge": "E-mail potwierdzony",
        "unverified_badge": "E-mail niepotwierdzony",
        "admin_forbidden": "To konto nie ma uprawnień administratora.",
        "admin_refresh": "Odśwież",
        "admin_login_link": "Przejdź do logowania",
        "verify_ok_title": "E-mail potwierdzony",
        "verify_ok_text": "Konto {username} jest aktywne. Możesz się zalogować i wysyłać wtyczki.",
        "verify_login": "Zaloguj się",
        "footer_note": "Wtyczki Lua dla Luny · weryfikacja i moderacja · bez trackerów",
        "footer_catalog": "Katalog",
        "footer_git": "Git",
        "footer_github": "GitHub",
        "footer_main": "luna.paganlinux.eu",
        "footer_docs": "Dokumentacja",
        "nav_profile": "Mój profil",
        "role_admin": "administrator",
        "role_user": "autor",
        "profile_title": "Mój profil",
        "profile_member_since": "Konto utworzone",
        "profile_language": "Język",
        "profile_login_needed": "Zaloguj się, aby zobaczyć swój profil.",
        "profile_submissions_title": "Moje zgłoszenia",
        "profile_no_submissions": "Brak zgłoszeń.",
        "settings_title": "Ustawienia rejestracji",
        "setting_registration": "Rejestracja otwarta",
        "setting_verify": "Wymagaj potwierdzenia e-mail",
        "setting_disposable": "Blokuj tymczasowe e-maile",
        "settings_save": "Zapisz ustawienia",
        "settings_saved": "Ustawienia zapisane.",
        "logs_title": "Logi",
        "logs_empty": "Brak logów.",
        "ban": "Zablokuj",
        "unban": "Odblokuj",
        "banned_badge": "Zablokowany",
        "ban_prompt": "Powód blokady (opcjonalnie):",
        "user_banned": "Konto zablokowane.",
        "user_unbanned": "Konto odblokowane.",
        "delete_plugin": "Usuń z katalogu",
        "admin_deleted": "Usunięto wtyczkę z katalogu.",
        "confirm_delete": "Usunąć tę wtyczkę z katalogu?",
        "registration_closed_title": "Rejestracja jest wyłączona",
        "registration_closed_text": "Administrator wyłączył tworzenie nowych kont. Wróć później lub skontaktuj się z administratorem.",
        "already_logged_in": "Jesteś zalogowany jako {username}.",
    },
    "en": {
        "skip": "Skip to content",
        "title": "Luna Plugins — verified Lua plugins",
        "subtitle": "Widgets for the desktop, calendar and settings popup.",
        "register": "Register",
        "terms_title": "Terms of Service",
        "privacy_title": "Privacy Policy",
        "accept_terms": "I accept the {terms} and the {privacy}.",
        "legal_updated": "Last updated: 27 December 2026",
        "login": "Log in",
        "admin": "Admin panel",
        "upload": "Upload plugin",
        "home": "Plugins",
        "username": "Username",
        "email": "E-mail",
        "password": "Password",
        "send": "Submit",
        "download": "Download .tar.gz",
        "category": "Category",
        "pending": "Pending submissions",
        "approve": "Approve",
        "reject": "Reject",
        "logout": "Log out",
        "brand": "Luna",
        "crumb": "Plugins",
        "titlebar_center": "Luna · libLuna · Plugins",
        "docs": "Documentation",
        "theme_light": "Light",
        "theme_dark": "Dark",
        "theme_auto": "Auto",
        "accent_label": "Accent colour",
        "accent_title": "Accent colour",
        "accent_sub": "same as Luna Settings",
        "accent_note": "Appearance is tokens, not constants scattered through the code. Changing the accent here works like in Luna — for this page only.",
        "nav_registry": "Registry",
        "nav_account": "Account",
        "nav_developer": "For developers",
        "nav_catalog": "Plugin catalog",
        "nav_upload": "Upload plugin",
        "nav_login": "Log in",
        "nav_register": "Create account",
        "nav_admin": "Admin panel",
        "nav_docs": "Plugin documentation",
        "nav_git": "Source code",
        "nav_main": "Luna website",
        "status_title": "Verified registry",
        "status_text": "Every plugin has a confirmed author and administrator approval.",
        "status_link": "Browse the catalog",
        "repo_git": "git.paganlinux.eu/luna",
        "repo_github": "GitHub (mirror)",
        "hero_eyebrow": "Lua plugin registry",
        "hero_title": "Plugins that bring the desktop to life.",
        "hero_lead": "<strong>Luna Plugins</strong> is a verified registry of Lua 5.4 plugins for the Luna environment. Widgets appear on the desktop, panel, calendar, settings and notifications — in the user's theme and language.",
        "cta_upload": "Upload a plugin",
        "cta_register": "Create account",
        "cta_repo": "Project source",
        "hero_note": "Lua 5.4 · sandbox without os/io/package · e-mail verification and admin approval",
        "catalog_eyebrow": "Catalog",
        "catalog_title": "Verified plugins",
        "catalog_lead": "This catalog is the same JSON consumed by luna-plugin and Luna Store. Categories also work as a filter on the Store's Plugins page.",
        "catalog_empty_title": "The catalog is still empty",
        "catalog_empty_text": "The first plugin will appear here after its archive is uploaded, the author is verified and an administrator approves it.",
        "catalog_empty_cta": "Submit the first plugin",
        "all_categories": "All",
        "cat_Widgets": "Widgets",
        "cat_System": "System",
        "cat_Media": "Media",
        "cat_Productivity": "Productivity",
        "cat_Development": "Development",
        "cat_Other": "Other",
        "author": "Author",
        "license": "License",
        "feat_widgets_title": "Widgets everywhere",
        "feat_widgets_text": "Desktop, panel, calendar, quick settings and notifications — declared once in plugin.json.",
        "feat_sandbox_title": "Safe sandbox",
        "feat_sandbox_text": "Lua 5.4 without filesystem, process or module access. Network only when the manifest declares the network permission.",
        "feat_store_title": "Store and CLI",
        "feat_store_text": "luna-plugin installs, updates and removes plugins; Luna Store lists them on its Plugins page with category filters.",
        "api_eyebrow": "For creators",
        "api_title": "Install and test",
        "api_lead": "Published plugins live in a single JSON catalog. luna-plugin handles installation and the CLI lets you preview a widget.",
        "api_card_label": "bash · luna-plugin",
        "api_copy": "Copy",
        "api_copied": "Copied",
        "api_toast": "Commands copied to the clipboard.",
        "api_notes_title": "How to submit a plugin",
        "api_note_1": "Register an account and verify your e-mail (temporary addresses are blocked).",
        "api_note_2": "Create a .tar.gz archive with plugin.json and the Lua entry file.",
        "api_note_3": "Upload it in the panel; an administrator approves the version.",
        "api_note_4": "Once approved, the plugin appears in the catalog and Luna Store.",
        "auth_lead_register": "An author account is required to submit plugins. After registering, check your e-mail and follow the verification link.",
        "auth_lead_login": "Log in to upload a plugin or open the administrator panel.",
        "auth_lang": "Language",
        "login_submit": "Log in",
        "register_submit": "Create account",
        "auth_success_login": "Logged in. Redirecting to the plugin panel…",
        "auth_success_register": "Account created. Check your e-mail and follow the verification link.",
        "auth_error": "The request failed.",
        "upload_lead": "Upload a .tar.gz or .zip archive containing plugin.json and the Lua entry script. ZIP archives are normalized to .tar.gz automatically. New versions wait for administrator approval.",
        "upload_req_0": ".tar.gz or .zip archive with plugin.json at root or inside one top-level directory",
        "upload_file": "Plugin archive",
        "upload_submit": "Submit for approval",
        "upload_need_login": "Log in as a plugin author first.",
        "upload_success": "Uploaded {id} version {version}. Status: pending approval.",
        "upload_error": "Could not upload the plugin.",
        "update_plugin": "Update plugin",
        "upload_update_hint": "You are updating plugin {id} (registry version: {version}). Bump `version` in plugin.json and upload a new archive — the new version goes to review.",
        "upload_requirements_title": "Archive requirements",
        "upload_req_1": "plugin.json with id, name, version, entry, placements, category and api = 1",
        "upload_req_2": "category: Widgets, System, Media, Productivity, Development or Other",
        "upload_req_3": "no .. paths, symlinks or device nodes",
        "upload_req_4": "max 8 MiB archive, 16 MiB unpacked, 256 files",
        "upload_req_5": "optional: pseudo_app (true) and app_icon for a launcher pseudo-app, plus images, settings and style",
        "upload_req_6": "Lua script without os, io, package, debug, require, dofile, load, loadstring or collectgarbage (sandbox); network only with the network permission, optionally narrowed by network_hosts",
        "admin_lead": "Registry overview: stats, pending submissions, published plugins and author accounts.",
        "admin_need_login": "Log in with an administrator account to view submissions.",
        "admin_empty": "No pending submissions.",
        "admin_loading": "Loading submissions…",
        "admin_approved": "Plugin approved.",
        "admin_rejected": "Submission rejected.",
        "admin_action_error": "Could not update the submission.",
        "admin_submitted": "Submitted",
        "session_as": "Signed in as {username} ({role})",
        "stat_users": "Accounts",
        "stat_verified": "Verified e-mails",
        "stat_pending": "Pending submissions",
        "stat_published": "Published plugins",
        "published_title": "Published plugins",
        "published_empty": "No published plugins yet.",
        "users_title": "Author accounts",
        "users_empty": "No accounts.",
        "verified_badge": "E-mail verified",
        "unverified_badge": "E-mail not verified",
        "admin_forbidden": "This account has no administrator permissions.",
        "admin_refresh": "Refresh",
        "admin_login_link": "Go to login",
        "verify_ok_title": "E-mail confirmed",
        "verify_ok_text": "Account {username} is active. You can log in and submit plugins.",
        "verify_login": "Log in",
        "footer_note": "Lua plugins for Luna · verification and moderation · no trackers",
        "footer_catalog": "Catalog",
        "footer_git": "Git",
        "footer_github": "GitHub",
        "footer_main": "luna.paganlinux.eu",
        "footer_docs": "Documentation",
        "nav_profile": "My profile",
        "role_admin": "administrator",
        "role_user": "author",
        "profile_title": "My profile",
        "profile_member_since": "Member since",
        "profile_language": "Language",
        "profile_login_needed": "Log in to view your profile.",
        "profile_submissions_title": "My submissions",
        "profile_no_submissions": "No submissions yet.",
        "settings_title": "Registration settings",
        "setting_registration": "Registration open",
        "setting_verify": "Require e-mail verification",
        "setting_disposable": "Block disposable e-mails",
        "settings_save": "Save settings",
        "settings_saved": "Settings saved.",
        "logs_title": "Logs",
        "logs_empty": "No logs yet.",
        "ban": "Ban",
        "unban": "Unban",
        "banned_badge": "Banned",
        "ban_prompt": "Ban reason (optional):",
        "user_banned": "Account banned.",
        "user_unbanned": "Account unbanned.",
        "delete_plugin": "Remove from catalog",
        "admin_deleted": "Plugin removed from the catalog.",
        "confirm_delete": "Remove this plugin from the catalog?",
        "registration_closed_title": "Registration is closed",
        "registration_closed_text": "The administrator has disabled new accounts. Try again later or contact the administrator.",
        "already_logged_in": "You are signed in as {username}.",
    },
    "de": {
        "skip": "Zum Inhalt springen",
        "title": "Luna Plugins — verifizierte Lua-Plugins",
        "subtitle": "Widgets für Desktop, Kalender und Einstellungen.",
        "register": "Registrieren",
        "terms_title": "Nutzungsbedingungen",
        "privacy_title": "Datenschutzerklärung",
        "accept_terms": "Ich akzeptiere die {terms} und die {privacy}.",
        "legal_updated": "Zuletzt aktualisiert: 27. Dezember 2026",
        "login": "Anmelden",
        "admin": "Adminpanel",
        "upload": "Plugin hochladen",
        "home": "Plugins",
        "username": "Benutzername",
        "email": "E-Mail",
        "password": "Passwort",
        "send": "Senden",
        "download": "Download .tar.gz",
        "category": "Kategorie",
        "pending": "Offene Einsendungen",
        "approve": "Akzeptieren",
        "reject": "Ablehnen",
        "logout": "Abmelden",
        "brand": "Luna",
        "crumb": "Plugins",
        "titlebar_center": "Luna · libLuna · Plugins",
        "docs": "Dokumentation",
        "theme_light": "Hell",
        "theme_dark": "Dunkel",
        "theme_auto": "Auto",
        "accent_label": "Akzentfarbe",
        "accent_title": "Akzentfarbe",
        "accent_sub": "wie in den Luna-Einstellungen",
        "accent_note": "Aussehen besteht aus Tokens, nicht aus im Code verstreuten Konstanten. Die Akzentfarbe hier wirkt wie in Luna — nur für diese Seite.",
        "nav_registry": "Register",
        "nav_account": "Konto",
        "nav_developer": "Für Entwickler",
        "nav_catalog": "Plugin-Katalog",
        "nav_upload": "Plugin hochladen",
        "nav_login": "Anmelden",
        "nav_register": "Konto erstellen",
        "nav_admin": "Adminpanel",
        "nav_docs": "Plugin-Dokumentation",
        "nav_git": "Quellcode",
        "nav_main": "Luna-Website",
        "status_title": "Verifiziertes Register",
        "status_text": "Jedes Plugin hat einen bestätigten Autor und Admin-Freigabe.",
        "status_link": "Katalog ansehen",
        "repo_git": "git.paganlinux.eu/luna",
        "repo_github": "GitHub (Mirror)",
        "hero_eyebrow": "Lua-Plugin-Register",
        "hero_title": "Plugins, die den Desktop beleben.",
        "hero_lead": "<strong>Luna Plugins</strong> ist ein verifiziertes Register für Lua-5.4-Plugins der Luna-Umgebung. Widgets erscheinen auf Desktop, Panel, Kalender, Einstellungen und Benachrichtigungen — im Design und in der Sprache des Nutzers.",
        "cta_upload": "Plugin hochladen",
        "cta_register": "Konto erstellen",
        "cta_repo": "Projektquellcode",
        "hero_note": "Lua 5.4 · Sandbox ohne os/io/package · E-Mail-Bestätigung und Admin-Freigabe",
        "catalog_eyebrow": "Katalog",
        "catalog_title": "Verifizierte Plugins",
        "catalog_lead": "Der Katalog ist dieselbe JSON, die luna-plugin und Luna Store nutzen. Kategorien dienen auch als Filter auf der Plugins-Seite im Store.",
        "catalog_empty_title": "Der Katalog ist noch leer",
        "catalog_empty_text": "Das erste Plugin erscheint hier, sobald das Archiv hochgeladen, der Autor bestätigt und es von einem Admin freigegeben wurde.",
        "catalog_empty_cta": "Erstes Plugin einreichen",
        "all_categories": "Alle",
        "cat_Widgets": "Widgets",
        "cat_System": "System",
        "cat_Media": "Medien",
        "cat_Productivity": "Produktivität",
        "cat_Development": "Entwicklung",
        "cat_Other": "Sonstige",
        "author": "Autor",
        "license": "Lizenz",
        "feat_widgets_title": "Widgets überall",
        "feat_widgets_text": "Desktop, Panel, Kalender, Schnelleinstellungen und Benachrichtigungen — einmal in plugin.json deklariert.",
        "feat_sandbox_title": "Sichere Sandbox",
        "feat_sandbox_text": "Lua 5.4 ohne Datei-, Prozess- oder Modulzugriff. Netzwerk nur, wenn das Manifest die Berechtigung network angibt.",
        "feat_store_title": "Store und CLI",
        "feat_store_text": "luna-plugin installiert, aktualisiert und entfernt Plugins; Luna Store listet sie auf der Plugins-Seite mit Kategoriefilter.",
        "api_eyebrow": "Für Entwickler",
        "api_title": "Installieren und testen",
        "api_lead": "Veröffentlichte Plugins liegen in einem JSON-Katalog. Für die Installation genügt luna-plugin, für die Vorschau die CLI.",
        "api_card_label": "bash · luna-plugin",
        "api_copy": "Kopieren",
        "api_copied": "Kopiert",
        "api_toast": "Befehle in die Zwischenablage kopiert.",
        "api_notes_title": "So reichst du ein Plugin ein",
        "api_note_1": "Konto registrieren und E-Mail bestätigen (Wegwerf-Adressen sind gesperrt).",
        "api_note_2": "Ein .tar.gz-Archiv mit plugin.json und der Lua-Datei erstellen.",
        "api_note_3": "Im Panel hochladen; ein Admin genehmigt die Version.",
        "api_note_4": "Nach der Freigabe erscheint das Plugin im Katalog und in Luna Store.",
        "auth_lead_register": "Für das Einreichen von Plugins ist ein Autorenkonto nötig. Nach der Registrierung die E-Mail prüfen und den Bestätigungslink öffnen.",
        "auth_lead_login": "Melde dich an, um ein Plugin hochzuladen oder das Adminpanel zu öffnen.",
        "auth_lang": "Sprache",
        "login_submit": "Anmelden",
        "register_submit": "Konto erstellen",
        "auth_success_login": "Angemeldet. Weiterleitung zum Plugin-Panel…",
        "auth_success_register": "Konto erstellt. Prüfe die E-Mail und öffne den Bestätigungslink.",
        "auth_error": "Die Anfrage ist fehlgeschlagen.",
        "upload_lead": "Lade ein .tar.gz- oder .zip-Archiv mit plugin.json und Lua-Skript hoch. ZIP-Archive werden automatisch in .tar.gz umgewandelt. Neue Versionen warten auf die Admin-Freigabe.",
        "upload_req_0": ".tar.gz- oder .zip-Archiv mit plugin.json im Wurzelverzeichnis oder einem obersten Ordner",
        "upload_file": "Plugin-Archiv",
        "upload_submit": "Zur Freigabe senden",
        "upload_need_login": "Melde dich zuerst als Plugin-Autor an.",
        "upload_success": "{id} Version {version} gesendet. Status: wartet auf Freigabe.",
        "upload_error": "Das Plugin konnte nicht hochgeladen werden.",
        "update_plugin": "Plugin aktualisieren",
        "upload_update_hint": "Du aktualisierst das Plugin {id} (Version im Register: {version}). Erhöhe `version` in plugin.json und lade ein neues Archiv hoch — die neue Version wird geprüft.",
        "upload_requirements_title": "Anforderungen an das Archiv",
        "upload_req_1": "plugin.json mit id, name, version, entry, placements, category und api = 1",
        "upload_req_2": "Kategorie: Widgets, System, Media, Productivity, Development oder Other",
        "upload_req_3": "keine ..-Pfade, Symlinks oder Gerätedateien",
        "upload_req_4": "max. 8 MiB Archiv, 16 MiB entpackt, 256 Dateien",
        "upload_req_5": "optional: pseudo_app (true) und app_icon für eine Launcher-App, sowie images, settings und style",
        "upload_req_6": "Lua-Skript ohne os, io, package, debug, require, dofile, load, loadstring oder collectgarbage (Sandbox); Netzwerk nur mit der Berechtigung network, optional eingeschränkt durch network_hosts",
        "admin_lead": "Registerübersicht: Statistiken, offene Einsendungen, veröffentlichte Plugins und Autorenkonten.",
        "admin_need_login": "Melde dich mit einem Admin-Konto an, um Einsendungen zu sehen.",
        "admin_empty": "Keine offenen Einsendungen.",
        "admin_loading": "Einsendungen werden geladen…",
        "admin_approved": "Plugin freigegeben.",
        "admin_rejected": "Einsendung abgelehnt.",
        "admin_action_error": "Einsendung konnte nicht aktualisiert werden.",
        "admin_submitted": "Gesendet",
        "session_as": "Angemeldet als {username} ({role})",
        "stat_users": "Konten",
        "stat_verified": "Bestätigte E-Mails",
        "stat_pending": "Offene Einsendungen",
        "stat_published": "Veröffentlichte Plugins",
        "published_title": "Veröffentlichte Plugins",
        "published_empty": "Noch keine veröffentlichten Plugins.",
        "users_title": "Autorenkonten",
        "users_empty": "Keine Konten.",
        "verified_badge": "E-Mail bestätigt",
        "unverified_badge": "E-Mail nicht bestätigt",
        "admin_forbidden": "Dieses Konto hat keine Administratorrechte.",
        "admin_refresh": "Aktualisieren",
        "admin_login_link": "Zur Anmeldung",
        "verify_ok_title": "E-Mail bestätigt",
        "verify_ok_text": "Konto {username} ist aktiv. Du kannst dich anmelden und Plugins einreichen.",
        "verify_login": "Anmelden",
        "footer_note": "Lua-Plugins für Luna · Verifizierung und Moderation · keine Tracker",
        "footer_catalog": "Katalog",
        "footer_git": "Git",
        "footer_github": "GitHub",
        "footer_main": "luna.paganlinux.eu",
        "footer_docs": "Dokumentation",
        "nav_profile": "Mein Profil",
        "role_admin": "Administrator",
        "role_user": "Autor",
        "profile_title": "Mein Profil",
        "profile_member_since": "Konto seit",
        "profile_language": "Sprache",
        "profile_login_needed": "Melde dich an, um dein Profil zu sehen.",
        "profile_submissions_title": "Meine Einsendungen",
        "profile_no_submissions": "Noch keine Einsendungen.",
        "settings_title": "Registrierungseinstellungen",
        "setting_registration": "Registrierung geöffnet",
        "setting_verify": "E-Mail-Bestätigung erforderlich",
        "setting_disposable": "Wegwerf-E-Mails blockieren",
        "settings_save": "Einstellungen speichern",
        "settings_saved": "Einstellungen gespeichert.",
        "logs_title": "Protokolle",
        "logs_empty": "Keine Protokolle.",
        "ban": "Sperren",
        "unban": "Entsperren",
        "banned_badge": "Gesperrt",
        "ban_prompt": "Sperrgrund (optional):",
        "user_banned": "Konto gesperrt.",
        "user_unbanned": "Konto entsperrt.",
        "delete_plugin": "Aus Katalog entfernen",
        "admin_deleted": "Plugin aus dem Katalog entfernt.",
        "confirm_delete": "Dieses Plugin aus dem Katalog entfernen?",
        "registration_closed_title": "Registrierung ist geschlossen",
        "registration_closed_text": "Der Administrator hat neue Konten deaktiviert. Versuche es später oder kontaktiere den Administrator.",
        "already_logged_in": "Du bist als {username} angemeldet.",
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


LEGAL: dict[str, dict[str, list[tuple[str, list[str]]]]] = {
    "pl": {
        "privacy": [
            (
                "Administrator",
                [
                    "Serwis Luna Plugins (luna.paganlinux.eu/plugins) działa w ramach projektu Luna. "
                    "Kontakt w sprawach danych osobowych: admin@paganlinux.eu.",
                ],
            ),
            (
                "Jakie dane przetwarzamy",
                [
                    "Nazwa użytkownika, adres e-mail, hash hasła (PBKDF2-SHA256), język interfejsu, "
                    "informacja o weryfikacji konta i dacie akceptacji regulaminu.",
                    "Przesłane archiwa wtyczek, ich manifesty, sumy kontrolne i historia moderacji.",
                    "Logi techniczne zdarzeń (logowanie, zgłoszenia, działania administratorów).",
                ],
            ),
            (
                "Szyfrowanie i bezpieczeństwo",
                [
                    "Adresy e-mail są szyfrowane w bazie danych (szyfrogram z uwierzytelnieniem), "
                    "a do wyszukiwania służy wyłącznie kluczowany skrót HMAC. Hasła nigdy nie są "
                    "przechowywane w postaci jawnej.",
                    "Sesje używają ciasteczka HttpOnly i tokenu przechowywanego jako skrót SHA-256.",
                ],
            ),
            (
                "Ciasteczka",
                [
                    "Używamy wyłącznie ciasteczka sesji potrzebnego do zalogowania. "
                    "Nie stosujemy trackerów ani reklam.",
                ],
            ),
            (
                "Twoje prawa",
                [
                    "Możesz zażądać wglądu, poprawienia lub usunięcia konta i danych, a także "
                    "wycofać zgodę — napisz na admin@paganlinux.eu. Dane konta usuwamy po "
                    "weryfikacji tożsamości.",
                ],
            ),
        ],
        "terms": [
            (
                "Konto autora",
                [
                    "Rejestracja jest bezpłatna i wymaga prawdziwego adresu e-mail oraz akceptacji "
                    "regulaminu i polityki prywatności. Adresy tymczasowe są blokowane.",
                    "Konto jest osobiste. Administrator może zablokować lub usunąć konto naruszające "
                    "regulamin, w tym wtyczki zawierające złośliwy kod.",
                ],
            ),
            (
                "Publikacja wtyczek",
                [
                    "Każda wersja wtyczki przed publikacją przechodzi weryfikację administratora. "
                    "Autor zachowuje prawa autorskie i musi wskazać licencję w manifeście plugin.json.",
                    "Zabronione są wtyczki naruszające prawo, zbierające dane bez zgody użytkownika "
                    "lub próbujące obejść sandbox Lua.",
                ],
            ),
            (
                "Odpowiedzialność",
                [
                    "Serwis udostępnia katalog i archiwa w stanie „jak jest”. Administrator nie "
                    "gwarantuje działania wtyczek osób trzecich ani dostępności usługi.",
                    "Regulamin może się zmieniać; istotne zmiany będą ogłaszane w serwisie.",
                ],
            ),
        ],
    },
    "en": {
        "privacy": [
            (
                "Data controller",
                [
                    "Luna Plugins (luna.paganlinux.eu/plugins) is part of the Luna project. "
                    "Data protection contact: admin@paganlinux.eu.",
                ],
            ),
            (
                "What we process",
                [
                    "Username, e-mail address, password hash (PBKDF2-SHA256), interface language, "
                    "e-mail verification flag and the date the terms were accepted.",
                    "Uploaded plugin archives, manifests, checksums and moderation history.",
                    "Technical event logs (logins, submissions, administrator actions).",
                ],
            ),
            (
                "Encryption and security",
                [
                    "E-mail addresses are encrypted at rest (authenticated ciphertext) and looked up "
                    "only through a keyed HMAC digest. Passwords are never stored in plaintext.",
                    "Sessions use an HttpOnly cookie and a SHA-256-hashed token.",
                ],
            ),
            (
                "Cookies",
                [
                    "We use only the session cookie required to stay logged in. No trackers or ads.",
                ],
            ),
            (
                "Your rights",
                [
                    "You may request access, correction or deletion of your account and data, or "
                    "withdraw consent — write to admin@paganlinux.eu. Accounts are deleted after "
                    "identity verification.",
                ],
            ),
        ],
        "terms": [
            (
                "Author account",
                [
                    "Registration is free and requires a real e-mail address plus acceptance of the "
                    "terms and privacy policy. Disposable addresses are blocked.",
                    "Accounts are personal. Administrators may ban or remove accounts that violate "
                    "these terms, including plugins containing malicious code.",
                ],
            ),
            (
                "Publishing plugins",
                [
                    "Every plugin version is reviewed by an administrator before publishing. Authors "
                    "keep copyright and must declare a license in plugin.json.",
                    "Plugins that break the law, collect data without consent or attempt to escape the "
                    "Lua sandbox are forbidden.",
                ],
            ),
            (
                "Liability",
                [
                    "The catalog and archives are provided “as is”. The administrator does not "
                    "guarantee third-party plugin behaviour or service availability.",
                    "These terms may change; material changes will be announced on the site.",
                ],
            ),
        ],
    },
    "de": {
        "privacy": [
            (
                "Verantwortliche Stelle",
                [
                    "Luna Plugins (luna.paganlinux.eu/plugins) ist Teil des Luna-Projekts. "
                    "Kontakt für Datenschutz: admin@paganlinux.eu.",
                ],
            ),
            (
                "Welche Daten wir verarbeiten",
                [
                    "Benutzername, E-Mail-Adresse, Passwort-Hash (PBKDF2-SHA256), Sprache, "
                    "Bestätigungsstatus und Datum der Zustimmung zu den Bedingungen.",
                    "Hochgeladene Plugin-Archive, Manifeste, Prüfsummen und Moderationsverlauf.",
                    "Technische Ereignisprotokolle (Anmeldungen, Einsendungen, Admin-Aktionen).",
                ],
            ),
            (
                "Verschlüsselung und Sicherheit",
                [
                    "E-Mail-Adressen werden verschlüsselt gespeichert und nur über einen "
                    "HMAC-Schlüssel gesucht. Passwörter werden nie im Klartext gespeichert.",
                    "Sitzungen nutzen ein HttpOnly-Cookie und einen SHA-256-gehashten Token.",
                ],
            ),
            (
                "Cookies",
                [
                    "Wir verwenden nur das für die Anmeldung nötige Sitzungs-Cookie. Keine Tracker.",
                ],
            ),
            (
                "Deine Rechte",
                [
                    "Du kannst Auskunft, Berichtigung oder Löschung deines Kontos verlangen — "
                    "schreibe an admin@paganlinux.eu. Löschung nach Identitätsprüfung.",
                ],
            ),
        ],
        "terms": [
            (
                "Autorenkonto",
                [
                    "Die Registrierung ist kostenlos und erfordert eine echte E-Mail-Adresse sowie "
                    "die Zustimmung zu den Bedingungen und der Datenschutzerklärung. "
                    "Wegwerf-Adressen sind blockiert.",
                    "Konten sind persönlich. Administratoren können Konten sperren oder löschen, "
                    "die gegen diese Bedingungen verstoßen.",
                ],
            ),
            (
                "Veröffentlichung von Plugins",
                [
                    "Jede Plugin-Version wird vor der Veröffentlichung vom Administrator geprüft. "
                    "Autoren behalten das Urheberrecht und müssen eine Lizenz in plugin.json angeben.",
                    "Plugins, die gegen Gesetze verstoßen, Daten ohne Zustimmung sammeln oder die "
                    "Lua-Sandbox umgehen, sind verboten.",
                ],
            ),
            (
                "Haftung",
                [
                    "Katalog und Archive werden „wie besehen“ bereitgestellt. Der Administrator "
                    "haftet nicht für das Verhalten von Drittanbieter-Plugins.",
                    "Diese Bedingungen können sich ändern; Änderungen werden auf der Site bekanntgegeben.",
                ],
            ),
        ],
    },
}


def legal_html(
    lang: str,
    kind: str,
    config: SiteConfig,
    viewer: Optional[dict] = None,
) -> str:
    t = LABELS[lang]
    base = config.base_path
    title = t["privacy_title"] if kind == "privacy" else t["terms_title"]
    sections = LEGAL.get(lang, LEGAL["en"])[kind]
    parts = []
    for heading, paragraphs in sections:
        inner = "".join(f"<p>{html.escape(p)}</p>" for p in paragraphs)
        parts.append(
            f'<section class="admin-section"><h2 style="font-size:18px;margin:0 0 8px">'
            f'{html.escape(heading)}</h2><div class="card" style="padding:16px 18px">'
            f'{inner}</div></section>'
        )
    other_kind = "terms" if kind == "privacy" else "privacy"
    other_label = t["terms_title"] if other_kind == "terms" else t["privacy_title"]
    body = f"""
<section class="section" style="max-width:860px;margin-bottom:0">
  <p class="eyebrow"><span class="eyebrow-dot" aria-hidden="true"></span>{html.escape(t["nav_registry"])}</p>
  <h1 class="page-title">{html.escape(title)}</h1>
  <p class="page-lead">{html.escape(t["legal_updated"])}</p>
  <div class="legal-body">{''.join(parts)}</div>
  <div class="actions">
    <a class="btn" href="{base}/{other_kind}?lang={lang}">{_icon("book")}{html.escape(other_label)}</a>
    <a class="btn" href="{base}/register?lang={lang}">{_icon("spark")}{html.escape(t["register"])}</a>
  </div>
</section>
"""
    return page(
        f"{title} — Luna Plugins",
        body,
        lang,
        config,
        active="legal",
        route=f"/{kind}",
        viewer=viewer,
    )


def _icon(name: str, cls: str = "icon") -> str:
    return (
        f'<svg class="{cls}" aria-hidden="true" focusable="false">'
        f'<use href="/assets/icons.svg#i-{name}"/></svg>'
    )


def page(
    title: str,
    body: str,
    lang: str = "pl",
    config: Optional[SiteConfig] = None,
    active: str = "home",
    route: str = "",
    viewer: Optional[dict] = None,
) -> str:
    t = LABELS[lang]
    base = config.base_path if config else ""
    route_path = route if route.startswith("/") or not route else f"/{route}"
    if not route_path:
        route_path = "/"

    docs_href = "/en/docs/plugins.html" if lang in ("en", "de") else "/docs/plugins.html"

    def nav_href(path: str) -> str:
        return f"{base}{path}?lang={lang}"

    def lang_href(code: str) -> str:
        return f"{base}{route_path}?lang={code}"

    def nav_item(href: str, icon: str, label: str, key: str) -> str:
        current = ' class="nav-item is-active" aria-current="page"' if active == key else ' class="nav-item"'
        return f'<a{current} href="{html.escape(href)}">{_icon(icon)}{html.escape(label)}</a>'

    if viewer:
        role_label = t["role_admin"] if viewer.get("role") == "admin" else t["role_user"]
        initial = html.escape((viewer.get("username") or "?")[:1].upper())
        account_parts = [
            f'<p class="nav-label">{html.escape(t["nav_profile"])}</p>',
            '<div class="account-card">'
            f'<span class="account-avatar">{initial}</span>'
            '<div class="account-info">'
            f'<strong>{html.escape(viewer.get("username") or "")}</strong>'
            f'<span>{html.escape(viewer.get("email") or "")}</span>'
            f'<span class="tag">{html.escape(role_label)}</span>'
            '</div></div>',
            nav_item(nav_href("/profile"), "lock", t["profile_title"], "profile"),
        ]
        if viewer.get("role") == "admin":
            account_parts.append(nav_item(nav_href("/admin"), "settings", t["nav_admin"], "admin"))
        account_parts.append(
            f'<button class="nav-item nav-logout" id="nav-logout" type="button">'
            f'{_icon("close")}{html.escape(t["logout"])}</button>'
        )
    else:
        account_parts = [
            f'<p class="nav-label">{html.escape(t["nav_account"])}</p>',
            nav_item(nav_href("/login"), "lock", t["nav_login"], "login"),
            nav_item(nav_href("/register"), "spark", t["nav_register"], "register"),
        ]

    nav = "".join(
        [
            f'<p class="nav-label">{html.escape(t["nav_registry"])}</p>',
            nav_item(nav_href("/"), "grid", t["nav_catalog"], "home"),
            nav_item(nav_href("/upload"), "code", t["nav_upload"], "upload"),
            *account_parts,
            f'<p class="nav-label">{html.escape(t["nav_developer"])}</p>',
            f'<a class="nav-item" href="{docs_href}">{_icon("book")}{html.escape(t["nav_docs"])}</a>',
            f'<a class="nav-item" href="https://git.paganlinux.eu/luna">{_icon("git")}{html.escape(t["nav_git"])}</a>',
            f'<a class="nav-item" href="https://luna.paganlinux.eu/">{_icon("monitor")}{html.escape(t["nav_main"])}</a>',
        ]
    )
    nav_script = ""
    if viewer:
        logout_url = f"{base}/api/logout"
        home_url = nav_href("/")
        nav_script = """<script>
(() => {
  const btn = document.getElementById('nav-logout');
  if (!btn) return;
  btn.addEventListener('click', async () => {
    try {
      await fetch(__LOGOUT_URL__, { method: 'POST' });
    } catch (err) {}
    localStorage.removeItem('luna_plugin_token');
    window.location.href = __HOME_URL__;
  });
})();
</script>""".replace("__LOGOUT_URL__", json.dumps(logout_url)).replace(
            "__HOME_URL__", json.dumps(home_url)
        )

    theme_buttons = "".join(
        f'<button class="seg-btn" type="button" data-theme-pref="{pref}" aria-pressed="false" title="{html.escape(label)}">'
        f'{_icon(icon)}<span>{html.escape(label)}</span></button>'
        for pref, icon, label in (
            ("light", "sun", t["theme_light"]),
            ("dark", "moon", t["theme_dark"]),
            ("auto", "auto", t["theme_auto"]),
        )
    )
    accents = (
        ("blue", "#3584e4", "Niebieski"),
        ("teal", "#2190a4", "Morski"),
        ("green", "#3a944a", "Zielony"),
        ("yellow", "#c88800", "Żółty"),
        ("orange", "#ed5b00", "Pomarańczowy"),
        ("red", "#e62d42", "Czerwony"),
        ("pink", "#d56199", "Różowy"),
        ("purple", "#9141ac", "Fioletowy"),
        ("slate", "#6f8396", "Szary"),
    )
    accent_dots = "".join(
        f'<button class="accent-dot" type="button" data-accent="{name}" style="--dot:{color}" '
        f'aria-label="{label}" aria-pressed="{str(name == "blue").lower()}"></button>'
        for name, color, label in accents
    )

    return f"""<!doctype html>
<html lang="{lang}" data-theme="light" data-theme-pref="auto">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{html.escape(title)}</title>
  <meta name="description" content="{html.escape(t["subtitle"])}">
  <meta name="theme-color" content="#fafafa">
  <link rel="icon" href="/assets/luna.svg" type="image/svg+xml">
  <link rel="stylesheet" href="/assets/styles.css">
  <style>
    [hidden] {{ display: none !important; }}
    .page-title {{ margin: 0 0 10px; font-size: clamp(30px, 3.4vw, 44px); line-height: 1.08; letter-spacing: -0.03em; }}
    .page-lead {{ max-width: 64ch; margin: 0 0 22px; color: var(--dim); font-size: 16px; line-height: 1.62; }}
    .page-lead strong {{ color: var(--text); font-weight: 600; }}
    .plugin-grid {{ display: grid; grid-template-columns: repeat(auto-fill, minmax(270px, 1fr)); gap: 14px; }}
    .plugin-card {{ display: flex; flex-direction: column; padding: 18px; transition: transform 0.18s ease, box-shadow 0.18s ease, border-color 0.18s ease; }}
    .plugin-card:hover {{ transform: translateY(-2px); box-shadow: var(--shadow-md); border-color: var(--accent-line); }}
    .plugin-card[hidden] {{ display: none; }}
    .plugin-head {{ display: flex; align-items: flex-start; justify-content: space-between; gap: 10px; margin-bottom: 8px; }}
    .plugin-head h3 {{ margin: 0; font-size: 18px; line-height: 1.25; letter-spacing: -0.02em; }}
    .plugin-id {{ margin-top: 2px; color: var(--dim); font-family: var(--mono); font-size: 11px; }}
    .plugin-desc {{ margin: 0 0 12px; color: var(--dim); font-size: 13.5px; line-height: 1.56; }}
    .plugin-cover {{ display: block; margin: 0 0 12px; border: 1px solid var(--border); border-radius: var(--radius-md); overflow: hidden; background: var(--view-bg); }}
    .plugin-cover img {{ display: block; width: 100%; height: 140px; object-fit: cover; }}
    .plugin-thumbs {{ display: flex; gap: 6px; margin: 0 0 12px; }}
    .plugin-thumbs a {{ flex: 1 1 0; min-width: 0; border: 1px solid var(--border); border-radius: 6px; overflow: hidden; background: var(--view-bg); }}
    .plugin-thumbs img {{ display: block; width: 100%; height: 48px; object-fit: cover; }}
    .plugin-meta {{ display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: auto; padding-top: 12px; border-top: 1px solid var(--border); color: var(--dim); font-size: 11.5px; }}
    .plugin-meta .spacer {{ flex: 1; }}
    .plugin-meta .btn {{ min-height: 32px; padding: 5px 11px; font-size: 12px; }}
    .filter-chips {{ display: flex; flex-wrap: wrap; gap: 6px; margin: 0 0 18px; }}
    .filter-chip {{ min-height: 29px; padding: 4px 11px; border: 1px solid var(--border); border-radius: 999px; background: var(--card-bg); color: var(--dim); font-size: 11.5px; font-weight: 600; cursor: pointer; transition: background 0.15s ease, color 0.15s ease, border-color 0.15s ease; }}
    .filter-chip:hover {{ background: var(--shade); color: var(--text); }}
    .filter-chip[aria-pressed="true"] {{ border-color: var(--accent-line); background: var(--accent-soft); color: var(--accent); }}
    .empty-state {{ display: flex; align-items: flex-start; gap: 16px; padding: 22px; }}
    .empty-state > div:last-child {{ flex: 1 1 360px; min-width: 0; }}
    .empty-state h3 {{ margin: 0 0 4px; font-size: 18px; letter-spacing: -0.02em; }}
    .empty-state p {{ margin: 0 0 10px; color: var(--dim); font-size: 13.5px; max-width: 62ch; }}
    .form-card {{ max-width: 520px; padding: 22px; }}
    .form-card.is-wide {{ max-width: 100%; }}
    .field {{ margin-bottom: 14px; }}
    .field label {{ display: block; margin: 0 0 6px; color: var(--dim); font-size: 12px; font-weight: 600; }}
    .field input, .field select {{ width: 100%; min-height: 38px; padding: 7px 11px; border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--view-bg); color: var(--text); font: inherit; font-size: 13.5px; box-shadow: var(--shadow-sm); }}
    .field input:focus, .field select:focus {{ outline: 2px solid var(--accent); outline-offset: 0; }}
    .field input[type="file"] {{ padding: 9px; }}
    .notice {{ margin-top: 14px; padding: 11px 13px; border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--shade); color: var(--text); font-size: 13px; white-space: pre-wrap; word-break: break-word; }}
    .notice.ok {{ border-color: var(--accent-line); background: var(--accent-soft); }}
    .notice.err {{ border-color: rgba(230, 45, 66, 0.5); background: rgba(230, 45, 66, 0.12); }}
    .notice[hidden] {{ display: none; }}
    .hero-code {{ width: 100%; max-width: 520px; margin: 0; }}
    .submission-card {{ display: flex; flex-direction: column; padding: 18px; }}
    .submission-actions {{ display: flex; flex-wrap: wrap; gap: 8px; margin-top: 12px; }}
    .muted {{ color: var(--dim); font-size: 12px; }}
    .account-card {{ display: flex; align-items: center; gap: 10px; margin: 2px 4px 10px; padding: 10px; border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--card-bg); box-shadow: var(--shadow-sm); min-width: 0; }}
    .account-avatar {{ display: inline-flex; align-items: center; justify-content: center; width: 32px; height: 32px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); font-weight: 700; flex: 0 0 auto; }}
    .account-info {{ display: flex; flex-direction: column; min-width: 0; gap: 2px; }}
    .account-info strong {{ font-size: 12.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}
    .account-info span:not(.tag) {{ color: var(--dim); font-size: 10.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}
    .account-info .tag {{ align-self: flex-start; }}
    .nav-item.nav-logout {{ width: 100%; border: 0; background: transparent; cursor: pointer; text-align: left; }}
    .admin-top {{ display: flex; flex-wrap: wrap; align-items: flex-end; justify-content: space-between; gap: 14px; }}
    .admin-actions {{ display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }}
    .admin-actions .btn {{ min-height: 32px; padding: 5px 11px; font-size: 12px; }}
    .stats-grid {{ display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 12px; margin: 8px 0 26px; }}
    .stat-card {{ padding: 14px 16px; border: 1px solid var(--border); border-radius: var(--radius-md); background: color-mix(in srgb, var(--window-bg) 65%, transparent); }}
    .stat-card strong {{ display: block; font-size: 26px; line-height: 1.15; letter-spacing: -0.02em; }}
    .stat-card span {{ color: var(--dim); font-size: 11.5px; }}
    .admin-section {{ margin-bottom: 30px; }}
    .admin-section-head {{ display: flex; align-items: center; gap: 8px; margin: 0 0 12px; }}
    .admin-section-head h2 {{ margin: 0; font-size: 20px; letter-spacing: -0.02em; }}
    .admin-list {{ padding: 8px 14px; }}
    .admin-settings {{ display: flex; flex-direction: column; gap: 10px; padding: 16px 18px; }}
    .switch-row {{ display: flex; align-items: center; gap: 10px; font-size: 13px; cursor: pointer; }}
    .switch-row input {{ width: 16px; height: 16px; accent-color: var(--accent); }}
    .admin-row {{ display: grid; grid-template-columns: minmax(110px, 0.8fr) minmax(150px, 1.2fr) auto minmax(140px, auto) auto; gap: 10px; align-items: center; padding: 8px 0; border-bottom: 1px solid var(--border); font-size: 12.5px; }}
    .admin-row:last-child {{ border-bottom: 0; }}
    .admin-row .email {{ color: var(--dim); overflow-wrap: anywhere; }}
    .admin-row .meta {{ color: var(--dim); font-size: 11px; white-space: nowrap; }}
    .admin-badges {{ display: flex; flex-wrap: wrap; gap: 6px; justify-content: flex-end; }}
    .log-row {{ display: grid; grid-template-columns: 150px 110px 150px 170px minmax(0, 1fr); gap: 8px; align-items: start; padding: 6px 0; border-bottom: 1px solid var(--border); font-size: 11.5px; }}
    .log-row:last-child {{ border-bottom: 0; }}
    .log-row .log-time {{ color: var(--dim); font-family: var(--mono); }}
    .log-row .log-actor {{ font-weight: 600; }}
    .log-row .log-action {{ color: var(--accent); font-weight: 600; overflow-wrap: anywhere; }}
    .log-row .log-target, .log-row .log-detail {{ overflow-wrap: anywhere; }}
    @media (max-width: 1000px) {{
      .log-row {{ grid-template-columns: 1fr; gap: 2px; }}
    }}
    @media (max-width: 800px) {{
      .stats-grid {{ grid-template-columns: repeat(2, minmax(0, 1fr)); }}
      .admin-row {{ grid-template-columns: 1fr; gap: 3px; }}
      .admin-badges {{ justify-content: flex-start; }}
    }}
    @media (max-width: 700px) {{
      .empty-state {{ flex-direction: column; }}
      .empty-state > div:last-child {{ flex: 0 1 auto; }}
    }}
  </style>
  <script>
    (function () {{
      var pref = "auto";
      try {{ pref = localStorage.getItem("luna-theme") || "auto"; }} catch (e) {{}}
      var dark = pref === "dark" || (pref !== "light" && window.matchMedia("(prefers-color-scheme: dark)").matches);
      var root = document.documentElement;
      root.dataset.themePref = pref;
      root.dataset.theme = dark ? "dark" : "light";
    }})();
  </script>
</head>
<body>
  <a class="skip-link" href="#main">{html.escape(t["skip"])}</a>
  <div class="app" id="top">
    <header class="titlebar">
      <div class="titlebar-left">
        <button class="icon-btn menu-btn" type="button" aria-label="Menu" aria-expanded="false" aria-controls="sidebar" data-label-open="Menu" data-label-close="Menu">
          {_icon("menu")}
        </button>
        <a class="brand" href="{base}/?lang={lang}" aria-label="Luna Plugins">
          <img src="/assets/luna.svg" alt="" width="22" height="22">
          <span>{html.escape(t["brand"])}</span>
        </a>
        <span class="crumb">{html.escape(t["crumb"])}</span>
      </div>
      <div class="titlebar-right">
        <a class="btn docs-top-link" href="{docs_href}" title="{html.escape(t["docs"])}">
          {_icon("book")}<span>{html.escape(t["docs"])}</span>
        </a>
        <div class="seg theme-seg" role="group" aria-label="{html.escape(t["theme_light"])}/{html.escape(t["theme_dark"])}/{html.escape(t["theme_auto"])}">
          {theme_buttons}
        </div>
        <button class="icon-btn accent-btn" type="button" popovertarget="appearance-popover" aria-label="{html.escape(t["accent_label"])}" title="{html.escape(t["accent_label"])}">
          <span class="accent-swatch" aria-hidden="true"></span>
        </button>
        <div class="popover" id="appearance-popover" popover>
          <div class="popover-head">
            <strong>{html.escape(t["accent_title"])}</strong>
            <span>{html.escape(t["accent_sub"])}</span>
          </div>
          <div class="accent-grid" role="group" aria-label="{html.escape(t["accent_title"])}">
            {accent_dots}
          </div>
          <p class="popover-note">{html.escape(t["accent_note"])}</p>
        </div>
        <div class="seg lang-seg" role="group" aria-label="{html.escape(t["auth_lang"])}">
          <a class="seg-btn{' is-active' if lang == 'pl' else ''}" href="{lang_href('pl')}" hreflang="pl"{' aria-current="page"' if lang == 'pl' else ''}>PL</a>
          <a class="seg-btn{' is-active' if lang == 'en' else ''}" href="{lang_href('en')}" hreflang="en"{' aria-current="page"' if lang == 'en' else ''}>EN</a>
          <a class="seg-btn{' is-active' if lang == 'de' else ''}" href="{lang_href('de')}" hreflang="de"{' aria-current="page"' if lang == 'de' else ''}>DE</a>
        </div>
        <div class="window-controls" aria-hidden="true">
          <span class="win-dot" title="Min"> {_icon("minimize")} </span>
          <span class="win-dot" title="Max"> {_icon("maximize")} </span>
          <button class="win-dot win-close" type="button" aria-label="Close" data-toast="{html.escape(t["status_title"])}">
            {_icon("close")}
          </button>
        </div>
      </div>
    </header>
    <div class="app-body">
      <aside class="sidebar" id="sidebar">
        <nav aria-label="{html.escape(t["nav_registry"])}">
          {nav}
        </nav>
        <div class="sidebar-foot">
          <div class="status-card">
            <div class="status-line"><span class="status-dot" aria-hidden="true"></span><strong>{html.escape(t["status_title"])}</strong></div>
            <p>{html.escape(t["status_text"])}</p>
            <a href="{nav_href('/')}">{html.escape(t["status_link"])} →</a>
          </div>
          <a class="repo-link" href="https://git.paganlinux.eu/luna">{_icon("git")}{html.escape(t["repo_git"])}</a>
          <a class="repo-link" href="https://github.com/LunaDesktop">{_icon("github")}{html.escape(t["repo_github"])}</a>
        </div>
      </aside>
      <div class="scrim" hidden></div>
      <main class="content" id="main">
        {body}
      </main>
    </div>
    <footer class="site-footer">
      <div class="footer-brand">
        <img src="/assets/luna.svg" alt="" width="18" height="18">
        Luna Plugins <span>· {html.escape(t["footer_note"])}</span>
      </div>
      <div class="footer-links">
        <a href="{nav_href('/')}">{html.escape(t["footer_catalog"])}</a>
        <a href="https://git.paganlinux.eu/luna">{html.escape(t["footer_git"])}</a>
        <a href="https://github.com/LunaDesktop">{html.escape(t["footer_github"])}</a>
        <a href="{docs_href}">{html.escape(t["footer_docs"])}</a>
        <a href="{base}/privacy?lang={lang}">{html.escape(t["privacy_title"])}</a>
        <a href="{base}/terms?lang={lang}">{html.escape(t["terms_title"])}</a>
        <a href="https://luna.paganlinux.eu/">{html.escape(t["footer_main"])}</a>
      </div>
    </footer>
  </div>
  <div class="toast" role="status" aria-live="polite"></div>
  {nav_script}
  <script src="/assets/app.js" defer></script>
</body>
</html>"""


def landing_html(
    catalog: dict,
    lang: str,
    config: SiteConfig,
    viewer: Optional[dict] = None,
    settings: Optional[dict] = None,
) -> str:
    t = LABELS[lang]
    base = config.base_path
    plugins = catalog["plugins"]
    registration_open = True if settings is None else bool(settings.get("registration_enabled", True))
    if viewer:
        if viewer.get("role") == "admin":
            secondary_cta = (
                f'<a class="btn" href="{base}/admin?lang={lang}">{_icon("settings")}'
                f'{html.escape(t["nav_admin"])}</a>'
            )
        else:
            secondary_cta = (
                f'<a class="btn" href="{base}/profile?lang={lang}">{_icon("lock")}'
                f'{html.escape(t["profile_title"])}</a>'
            )
    elif registration_open:
        secondary_cta = (
            f'<a class="btn" href="{base}/register?lang={lang}">{_icon("spark")}'
            f'{html.escape(t["cta_register"])}</a>'
        )
    else:
        secondary_cta = (
            f'<a class="btn" href="{base}/login?lang={lang}">{_icon("lock")}'
            f'{html.escape(t["nav_login"])}</a>'
        )
    category_order = ["Widgets", "System", "Media", "Productivity", "Development", "Other"]

    def cat_label(category: str) -> str:
        return t.get(f"cat_{category}", category or t["cat_Other"])

    present: list[str] = []
    for manifest in plugins:
        category = str(manifest.get("category") or "Other")
        if category not in present:
            present.append(category)
    present.sort(key=lambda c: (category_order.index(c) if c in category_order else len(category_order), c.lower()))

    chips = ""
    if plugins:
        chips_parts = [f'<button class="filter-chip" type="button" data-cat="*" aria-pressed="true">{html.escape(t["all_categories"])}</button>']
        for category in present:
            chips_parts.append(
                f'<button class="filter-chip" type="button" data-cat="{html.escape(category, quote=True)}" aria-pressed="false">'
                f'{html.escape(cat_label(category))}</button>'
            )
        chips = f'<div class="filter-chips" role="group">{"".join(chips_parts)}</div>'

    cards = []
    for manifest in plugins:
        name = html.escape(localized(manifest, lang, "name"))
        desc = html.escape(localized(manifest, lang, "description"))
        category = str(manifest.get("category") or "Other")
        category_label = html.escape(cat_label(category))
        author = html.escape(manifest.get("author") or "")
        plugin_id = html.escape(str(manifest.get("id", "")))
        version = html.escape(str(manifest.get("version", "")))
        url = html.escape(manifest["download_url"], quote=True)
        author_html = (
            f'<span>{html.escape(t["author"])}: {author}</span>' if author else ""
        )
        license_value = manifest.get("license") or ""
        license_html = (
            f'<span>{html.escape(t["license"])}: {html.escape(str(license_value))}</span>'
            if license_value
            else ""
        )
        image_urls = manifest.get("image_urls") or []
        cover_html = ""
        if image_urls:
            cover = html.escape(str(image_urls[0]), quote=True)
            cover_html = (
                f'<a class="plugin-cover" href="{cover}" target="_blank" rel="noopener">'
                f'<img src="{cover}" alt="" loading="lazy"></a>'
            )
            extra = [
                f'<a href="{html.escape(str(url), quote=True)}" target="_blank" rel="noopener">'
                f'<img src="{html.escape(str(url), quote=True)}" alt="" loading="lazy"></a>'
                for url in image_urls[1:5]
            ]
            if extra:
                cover_html += f'<div class="plugin-thumbs">{"".join(extra)}</div>'
        cards.append(
            f'<article class="card plugin-card" data-category="{html.escape(category, quote=True)}">'
            f'{cover_html}'
            f'<div class="plugin-head"><div><h3>{name}</h3>'
            f'<div class="plugin-id">{plugin_id} · v{version}</div></div>'
            f'<span class="tag">{category_label}</span></div>'
            f'<p class="plugin-desc">{desc}</p>'
            f'<div class="plugin-meta">{author_html}{license_html}<span class="spacer"></span>'
            f'<a class="btn btn-primary" href="{url}">{_icon("folder")}{html.escape(t["download"])}</a>'
            f"</div></article>"
        )

    if cards:
        catalog_body = f"{chips}<div class=\"plugin-grid\">{''.join(cards)}</div>"
        filter_script = """<script>
(() => {
  const chips = document.querySelectorAll('.filter-chip');
  const cards = document.querySelectorAll('.plugin-card');
  chips.forEach((chip) => chip.addEventListener('click', () => {
    const cat = chip.dataset.cat;
    chips.forEach((c) => c.setAttribute('aria-pressed', String(c === chip)));
    cards.forEach((card) => { card.hidden = !(cat === '*' || card.dataset.category === cat); });
  }));
})();
</script>"""
    else:
        filter_script = ""
        catalog_body = f"""<div class="card empty-state">
          <div class="layer-icon">{_icon("apps")}</div>
          <div>
            <h3>{html.escape(t["catalog_empty_title"])}</h3>
            <p>{html.escape(t["catalog_empty_text"])}</p>
            <div class="actions" style="margin:0">
              <a class="btn btn-primary" href="{base}/upload?lang={lang}">{_icon("code")}{html.escape(t["catalog_empty_cta"])}</a>
              {secondary_cta}
            </div>
          </div>
        </div>"""

    code = (
        f"luna-plugin catalog\n"
        f"luna-plugin install weather\n"
        f"luna-plugin run weather --placement desktop\n"
        f"curl {config.url('/api/v1/plugins.json')}"
    )
    body = f"""
<section class="hero">
  <div class="hero-copy">
    <p class="eyebrow"><span class="eyebrow-dot" aria-hidden="true"></span>{html.escape(t["hero_eyebrow"])}</p>
    <h1>{html.escape(t["hero_title"])}</h1>
    <p class="lead">{t["hero_lead"]}</p>
    <div class="actions">
      <a class="btn btn-primary" href="{base}/upload?lang={lang}">{_icon("code")}{html.escape(t["cta_upload"])}</a>
      {secondary_cta}
      <a class="btn" href="https://git.paganlinux.eu/luna">{_icon("git")}{html.escape(t["cta_repo"])}</a>
    </div>
    <p class="hero-note">{html.escape(t["hero_note"])}</p>
  </div>
  <div class="hero-visual">
    <div class="code-card hero-code">
      <div class="code-head"><span>Lua 5.4 · plugin.json</span></div>
      <pre><code><span class="c">-- widget deklaruje miejsce i renderuje widok</span>
function render(ctx)
  return {{
    title = "Pogoda",
    value = "12°C",
    subtitle = "Open-Meteo",
    items = {{
      {{ label = "Wilgotność", value = "64%" }},
    }},
  }}
end</code></pre>
    </div>
  </div>
</section>

<section class="section" id="katalog">
  <header class="section-head">
    <p class="eyebrow">{html.escape(t["catalog_eyebrow"])}</p>
    <h2>{html.escape(t["catalog_title"])}</h2>
    <p>{html.escape(t["catalog_lead"])}</p>
  </header>
  {catalog_body}
  {filter_script}
</section>

<section class="section" id="mozliwosci">
  <div class="layer-grid">
    <article class="card layer-card">
      <div class="layer-top"><div class="layer-icon">{_icon("layers")}</div><span class="tag">Widgets</span></div>
      <h3>{html.escape(t["feat_widgets_title"])}</h3>
      <p>{html.escape(t["feat_widgets_text"])}</p>
    </article>
    <article class="card layer-card">
      <div class="layer-top"><div class="layer-icon">{_icon("lock")}</div><span class="tag">Sandbox</span></div>
      <h3>{html.escape(t["feat_sandbox_title"])}</h3>
      <p>{html.escape(t["feat_sandbox_text"])}</p>
    </article>
    <article class="card layer-card">
      <div class="layer-top"><div class="layer-icon">{_icon("store")}</div><span class="tag">Store · CLI</span></div>
      <h3>{html.escape(t["feat_store_title"])}</h3>
      <p>{html.escape(t["feat_store_text"])}</p>
    </article>
  </div>
</section>

<section class="section" id="api">
  <header class="section-head">
    <p class="eyebrow">{html.escape(t["api_eyebrow"])}</p>
    <h2>{html.escape(t["api_title"])}</h2>
    <p>{html.escape(t["api_lead"])}</p>
  </header>
  <div class="run-grid">
    <div class="code-card">
      <div class="code-head">
        <span>{html.escape(t["api_card_label"])}</span>
        <button class="copy-btn" type="button" data-copied="{html.escape(t["api_copied"])}" data-toast="{html.escape(t["api_toast"])}">
          {_icon("copy")}{html.escape(t["api_copy"])}
        </button>
      </div>
      <pre><code>{html.escape(code)}</code></pre>
    </div>
    <div class="card run-notes">
      <h3>{html.escape(t["api_notes_title"])}</h3>
      <ul>
        <li>{html.escape(t["api_note_1"])}</li>
        <li>{html.escape(t["api_note_2"])}</li>
        <li>{html.escape(t["api_note_3"])}</li>
        <li>{html.escape(t["api_note_4"])}</li>
      </ul>
    </div>
  </div>
</section>
"""
    return page(t["title"], body, lang, config, active="home", route="", viewer=viewer)


def auth_html(
    lang: str,
    register: bool,
    config: SiteConfig,
    viewer: Optional[dict] = None,
    settings: Optional[dict] = None,
) -> str:
    t = LABELS[lang]
    base = config.base_path
    title = t["register"] if register else t["login"]
    submit = t["register_submit"] if register else t["login_submit"]
    lead = t["auth_lead_register"] if register else t["auth_lead_login"]
    action = f"{base}/api/register" if register else f"{base}/api/login"
    upload_url = f"{base}/upload?lang={lang}"
    admin_url = f"{base}/admin?lang={lang}"
    if viewer:
        username = html.escape(viewer.get("username") or "")
        role_label = t["role_admin"] if viewer.get("role") == "admin" else t["role_user"]
        target = admin_url if viewer.get("role") == "admin" else upload_url
        target_label = t["nav_admin"] if viewer.get("role") == "admin" else t["nav_upload"]
        body = f"""
<section class="section" style="max-width:820px;margin-bottom:0">
  <p class="eyebrow"><span class="eyebrow-dot" aria-hidden="true"></span>{html.escape(t["nav_profile"])}</p>
  <h1 class="page-title">{html.escape(t["profile_title"])}</h1>
  <p class="page-lead">{html.escape(t["already_logged_in"].replace("{username}", viewer.get("username") or ""))}</p>
  <div class="card empty-state">
    <span class="account-avatar">{(viewer.get("username") or "?")[:1].upper()}</span>
    <div>
      <h3>{username} <span class="tag">{html.escape(role_label)}</span></h3>
      <p>{html.escape(viewer.get("email") or "")}</p>
      <div class="actions" style="margin:0">
        <a class="btn btn-primary" href="{base}/profile?lang={lang}">{_icon("lock")}{html.escape(t["profile_title"])}</a>
        <a class="btn" href="{target}">{_icon("code")}{html.escape(target_label)}</a>
      </div>
    </div>
  </div>
</section>
"""
        return page(
            f'{t["profile_title"]} — Luna Plugins',
            body,
            lang,
            config,
            active="profile",
            route="/login" if not register else "/register",
            viewer=viewer,
        )
    registration_open = True if settings is None else bool(settings.get("registration_enabled", True))
    if register and not registration_open:
        body = f"""
<section class="section" style="max-width:820px;margin-bottom:0">
  <p class="eyebrow"><span class="eyebrow-dot" aria-hidden="true"></span>{html.escape(t["nav_account"])}</p>
  <h1 class="page-title">{html.escape(t["registration_closed_title"])}</h1>
  <p class="page-lead">{html.escape(t["registration_closed_text"])}</p>
  <div class="actions">
    <a class="btn btn-primary" href="{base}/login?lang={lang}">{_icon("lock")}{html.escape(t["nav_login"])}</a>
  </div>
</section>
"""
        return page(
            f'{t["registration_closed_title"]} — Luna Plugins',
            body,
            lang,
            config,
            active="register",
            route="/register",
            viewer=None,
        )
    extra = ""
    if register:
        terms_link = f'<a href="{base}/terms?lang={lang}">{html.escape(t["terms_title"])}</a>'
        privacy_link = f'<a href="{base}/privacy?lang={lang}">{html.escape(t["privacy_title"])}</a>'
        accept_label = (
            html.escape(t["accept_terms"])
            .replace("{terms}", terms_link)
            .replace("{privacy}", privacy_link)
        )
        extra = (
            f'<div class="field"><label for="email">{html.escape(t["email"])}</label>'
            f'<input id="email" type="email" autocomplete="email" required></div>'
            f'<div class="field"><label for="language">{html.escape(t["auth_lang"])}</label>'
            f'<select id="language"><option value="pl"{' selected' if lang == 'pl' else ''}>Polski</option>'
            f'<option value="en"{' selected' if lang == 'en' else ''}>English</option>'
            f'<option value="de"{' selected' if lang == 'de' else ''}>Deutsch</option></select></div>'
            f'<div class="field"><label class="switch-row" for="accept_terms">'
            f'<input id="accept_terms" type="checkbox" required>'
            f'<span>{accept_label}</span>'
            f'</label></div>'
        )
    else:
        extra = '<input id="language" type="hidden" value="pl">'
    body = f"""
<section class="section" style="max-width:820px;margin-bottom:0">
  <p class="eyebrow"><span class="eyebrow-dot" aria-hidden="true"></span>{html.escape(t["nav_account"])}</p>
  <h1 class="page-title">{html.escape(title)}</h1>
  <p class="page-lead">{html.escape(lead)}</p>
  <form id="form" class="card form-card">
    <div class="field">
      <label for="username">{html.escape(t["username"])}</label>
      <input id="username" autocomplete="username" required>
    </div>
    {extra}
    <div class="field">
      <label for="password">{html.escape(t["password"])}</label>
      <input id="password" type="password" autocomplete="{'new-password' if register else 'current-password'}" required>
    </div>
    <button class="btn btn-primary" type="submit">{_icon("spark")}{html.escape(submit)}</button>
  </form>
  <div id="out" class="notice" hidden></div>
  <p class="hero-note" style="margin-top:16px">
    <a href="{base}/{'login' if register else 'register'}?lang={lang}">{html.escape(t["login"] if register else t["register"])}</a>
  </p>
</section>
"""
    script = """<script>
(() => {
  const form = document.getElementById('form');
  const out = document.getElementById('out');
  const MSG = {
    action: __ACTION__,
    register: __REGISTER__,
    upload: __UPLOAD__,
    admin: __ADMIN__,
    okLogin: __OK_LOGIN__,
    okRegister: __OK_REGISTER__,
    error: __ERROR__,
  };
  function show(ok, text) {
    out.hidden = false;
    out.className = 'notice ' + (ok ? 'ok' : 'err');
    out.textContent = text;
  }
  form.addEventListener('submit', async (event) => {
    event.preventDefault();
    const body = { username: document.getElementById('username').value, password: document.getElementById('password').value };
    if (MSG.register) {
      body.email = document.getElementById('email').value;
      body.language = document.getElementById('language').value;
      body.accept_terms = document.getElementById('accept_terms').checked;
    }
    try {
      const response = await fetch(MSG.action, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      });
      const data = await response.json();
      if (data.token) localStorage.setItem('luna_plugin_token', data.token);
      if (response.ok) {
        show(true, MSG.register ? (data.message || MSG.okRegister) : MSG.okLogin);
        if (!MSG.register) {
          const dest = data.user && data.user.role === 'admin' ? MSG.admin : MSG.upload;
          window.setTimeout(() => { window.location.href = dest; }, 700);
        }
      } else {
        show(false, data.error || MSG.error);
      }
    } catch (err) {
      show(false, MSG.error);
    }
  });
})();
</script>"""
    script = (
        script.replace("__ACTION__", json.dumps(action))
        .replace("__REGISTER__", "true" if register else "false")
        .replace("__UPLOAD__", json.dumps(upload_url))
        .replace("__ADMIN__", json.dumps(admin_url))
        .replace("__OK_LOGIN__", json.dumps(t["auth_success_login"]))
        .replace("__OK_REGISTER__", json.dumps(t["auth_success_register"]))
        .replace("__ERROR__", json.dumps(t["auth_error"]))
    )
    body += script
    return page(
        f'{title} — Luna Plugins',
        body,
        lang,
        config,
        active="register" if register else "login",
        route="/register" if register else "/login",
        viewer=None,
    )


def upload_html(
    lang: str,
    config: SiteConfig,
    viewer: Optional[dict] = None,
    update_hint: Optional[tuple[str, str]] = None,
) -> str:
    t = LABELS[lang]
    base = config.base_path
    upload_url = f"{base}/api/plugins"
    login_url = f"{base}/login?lang={lang}"
    hint_html = ""
    if update_hint:
        hint_id, hint_version = update_hint
        hint_text = t["upload_update_hint"].replace("{id}", hint_id).replace(
            "{version}", hint_version
        )
        hint_html = (
            f'<div class="notice ok" style="margin:0 0 14px">{html.escape(hint_text)}</div>'
        )
    body = f"""
<section class="section" style="max-width:860px;margin-bottom:0">
  <p class="eyebrow"><span class="eyebrow-dot" aria-hidden="true"></span>{html.escape(t["nav_upload"])}</p>
  <h1 class="page-title">{html.escape(t["upload"])}</h1>
  <p class="page-lead">{html.escape(t["upload_lead"])}</p>
  {hint_html}
  <div class="card form-card is-wide">
    <div class="field">
      <label for="file">{html.escape(t["upload_file"])}</label>
      <input id="file" type="file" accept=".gz,.tgz,.zip,application/gzip,application/zip">
    </div>
    <button id="send" class="btn btn-primary" type="button">{_icon("code")}{html.escape(t["upload_submit"])}</button>
  </div>
  <div id="out" class="notice" hidden></div>
  <div class="card run-notes" style="margin-top:14px">
    <h3>{html.escape(t["upload_requirements_title"])}</h3>
    <ul>
      <li>{html.escape(t["upload_req_0"])}</li>
      <li>{html.escape(t["upload_req_1"])}</li>
      <li>{html.escape(t["upload_req_2"])}</li>
      <li>{html.escape(t["upload_req_3"])}</li>
      <li>{html.escape(t["upload_req_4"])}</li>
      <li>{html.escape(t["upload_req_5"])}</li>
      <li>{html.escape(t["upload_req_6"])}</li>
    </ul>
    <p>{html.escape(t["upload_need_login"])} <a href="{login_url}">{html.escape(t["nav_login"])}</a></p>
  </div>
</section>
"""
    script = """<script>
(() => {
  const out = document.getElementById('out');
  const send = document.getElementById('send');
  const MSG = {
    url: __URL__,
    needLogin: __NEED_LOGIN__,
    success: __SUCCESS__,
    error: __ERROR__,
    loggedIn: __LOGGED_IN__,
  };
  function show(ok, text) {
    out.hidden = false;
    out.className = 'notice ' + (ok ? 'ok' : 'err');
    out.textContent = text;
  }
  send.addEventListener('click', async () => {
    const file = document.getElementById('file').files[0];
    const token = localStorage.getItem('luna_plugin_token') || '';
    if (!token && !MSG.loggedIn) { show(false, MSG.needLogin); return; }
    if (!file) { show(false, MSG.error); return; }
    const headers = {
      'Content-Type': 'application/gzip',
      'X-Plugin-Filename': file.name,
    };
    if (!MSG.loggedIn && token) headers['Authorization'] = 'Bearer ' + token;
    try {
      const response = await fetch(MSG.url, {
        method: 'POST',
        headers,
        body: file,
      });
      const data = await response.json();
      if (response.ok) {
        show(true, MSG.success.replace('{id}', data.plugin_id).replace('{version}', data.version));
      } else {
        show(false, data.error || MSG.error);
      }
    } catch (err) {
      show(false, MSG.error);
    }
  });
})();
</script>"""
    script = (
        script.replace("__URL__", json.dumps(upload_url))
        .replace("__NEED_LOGIN__", json.dumps(t["upload_need_login"]))
        .replace("__SUCCESS__", json.dumps(t["upload_success"]))
        .replace("__ERROR__", json.dumps(t["upload_error"]))
        .replace("__LOGGED_IN__", "true" if viewer else "false")
    )
    body += script
    return page(
        f'{t["upload"]} — Luna Plugins',
        body,
        lang,
        config,
        active="upload",
        route="/upload",
        viewer=viewer,
    )


def admin_html(lang: str, config: SiteConfig, viewer: Optional[dict] = None) -> str:
    t = LABELS[lang]
    base = config.base_path
    list_url = f"{base}/api/admin/submissions?status=pending"
    overview_url = f"{base}/api/admin/overview"
    approve_url = f"{base}/api/admin/submissions/"
    logout_url = f"{base}/api/logout"
    login_url = f"{base}/login?lang={lang}"
    admin_url = f"{base}/admin?lang={lang}"
    settings_url = f"{base}/api/admin/settings"
    plugins_url = f"{base}/api/admin/plugins/"
    users_url = f"{base}/api/admin/users/"
    body = f"""
<section class="section" style="margin-bottom:0">
  <div class="admin-top">
    <div>
      <p class="eyebrow"><span class="eyebrow-dot" aria-hidden="true"></span>{html.escape(t["nav_admin"])}</p>
      <h1 class="page-title">{html.escape(t["admin"])}</h1>
      <p class="page-lead">{html.escape(t["admin_lead"])}</p>
    </div>
    <div class="admin-actions">
      <span id="session" class="muted"></span>
      <button id="refresh" class="btn" type="button" hidden>{_icon("activity")}{html.escape(t["admin_refresh"])}</button>
      <button id="logout" class="btn" type="button" hidden>{_icon("close")}{html.escape(t["logout"])}</button>
    </div>
  </div>
  <div id="out" class="notice" hidden></div>
  <div id="login-note" class="card empty-state" hidden style="margin-top:16px">
    <div class="layer-icon">{_icon("lock")}</div>
    <div>
      <h3>{html.escape(t["admin_need_login"])}</h3>
      <div class="actions" style="margin:12px 0 0">
        <a class="btn btn-primary" href="{login_url}">{_icon("lock")}{html.escape(t["admin_login_link"])}</a>
      </div>
    </div>
  </div>
  <div id="panel" hidden>
    <div id="stats" class="stats-grid"></div>

    <section class="admin-section">
      <header class="admin-section-head"><h2>{html.escape(t["settings_title"])}</h2></header>
      <div class="card admin-settings">
        <label class="switch-row"><input id="set-registration" type="checkbox"><span>{html.escape(t["setting_registration"])}</span></label>
        <label class="switch-row"><input id="set-verify" type="checkbox"><span>{html.escape(t["setting_verify"])}</span></label>
        <label class="switch-row"><input id="set-disposable" type="checkbox"><span>{html.escape(t["setting_disposable"])}</span></label>
        <div class="actions" style="margin:12px 0 0">
          <button id="save-settings" class="btn btn-primary" type="button">{_icon("settings")}{html.escape(t["settings_save"])}</button>
        </div>
      </div>
    </section>

    <section class="admin-section">
      <header class="admin-section-head">
        <h2>{html.escape(t["pending"])}</h2>
        <span id="pending-count" class="tag">0</span>
      </header>
      <div id="pending" class="plugin-grid"></div>
    </section>

    <section class="admin-section">
      <header class="admin-section-head">
        <h2>{html.escape(t["published_title"])}</h2>
        <span id="published-count" class="tag">0</span>
      </header>
      <div id="published" class="plugin-grid"></div>
    </section>

    <section class="admin-section">
      <header class="admin-section-head">
        <h2>{html.escape(t["users_title"])}</h2>
        <span id="users-count" class="tag">0</span>
      </header>
      <div id="users" class="card admin-list"></div>
    </section>

    <section class="admin-section">
      <header class="admin-section-head">
        <h2>{html.escape(t["logs_title"])}</h2>
        <span id="logs-count" class="tag">0</span>
      </header>
      <div id="logs" class="card admin-list admin-logs"></div>
    </section>
  </div>
</section>
"""
    script = """<script>
(() => {
  const SERVER_VIEWER = __SERVER_VIEWER__;
  const out = document.getElementById('out');
  const panel = document.getElementById('panel');
  const loginNote = document.getElementById('login-note');
  const sessionEl = document.getElementById('session');
  const refreshBtn = document.getElementById('refresh');
  const logoutBtn = document.getElementById('logout');
  const statsEl = document.getElementById('stats');
  const pendingEl = document.getElementById('pending');
  const publishedEl = document.getElementById('published');
  const usersEl = document.getElementById('users');
  const logsEl = document.getElementById('logs');
  const pendingCount = document.getElementById('pending-count');
  const publishedCount = document.getElementById('published-count');
  const usersCount = document.getElementById('users-count');
  const logsCount = document.getElementById('logs-count');
  const setRegistration = document.getElementById('set-registration');
  const setVerify = document.getElementById('set-verify');
  const setDisposable = document.getElementById('set-disposable');
  const saveSettingsBtn = document.getElementById('save-settings');
  const MSG = {
    overviewUrl: __OVERVIEW_URL__,
    listUrl: __LIST_URL__,
    approveUrl: __APPROVE_URL__,
    logoutUrl: __LOGOUT_URL__,
    adminUrl: __ADMIN_URL__,
    settingsUrl: __SETTINGS_URL__,
    pluginsUrl: __PLUGINS_URL__,
    usersUrl: __USERS_URL__,
    empty: __EMPTY__,
    needLogin: __NEED_LOGIN__,
    forbidden: __FORBIDDEN__,
    approved: __APPROVED__,
    rejected: __REJECTED__,
    actionError: __ACTION_ERROR__,
    submitted: __SUBMITTED__,
    approve: __APPROVE__,
    reject: __REJECT__,
    sessionAs: __SESSION_AS__,
    statUsers: __STAT_USERS__,
    statVerified: __STAT_VERIFIED__,
    statPending: __STAT_PENDING__,
    statPublished: __STAT_PUBLISHED__,
    publishedEmpty: __PUBLISHED_EMPTY__,
    usersEmpty: __USERS_EMPTY__,
    logsEmpty: __LOGS_EMPTY__,
    verifiedBadge: __VERIFIED_BADGE__,
    unverifiedBadge: __UNVERIFIED_BADGE__,
    bannedBadge: __BANNED_BADGE__,
    author: __AUTHOR__,
    download: __DOWNLOAD__,
    deletePlugin: __DELETE_PLUGIN__,
    confirmDelete: __CONFIRM_DELETE__,
    adminDeleted: __ADMIN_DELETED__,
    ban: __BAN__,
    unban: __UNBAN__,
    banPrompt: __BAN_PROMPT__,
    userBanned: __USER_BANNED__,
    userUnbanned: __USER_UNBANNED__,
    settingsSaved: __SETTINGS_SAVED__,
    cats: __CATS__,
  };
  function token() {
    return localStorage.getItem('luna_plugin_token') || '';
  }
  function authHeaders() {
    if (SERVER_VIEWER) return {};
    const current = token();
    return current ? { 'Authorization': 'Bearer ' + current } : {};
  }
  function hasSession() {
    return SERVER_VIEWER || !!token();
  }
  function show(ok, text) {
    out.hidden = false;
    out.className = 'notice ' + (ok ? 'ok' : 'err');
    out.textContent = text;
  }
  function el(tag, cls, text) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined) node.textContent = text;
    return node;
  }
  function emptyCard(text) {
    const card = el('div', 'card');
    card.style.padding = '18px';
    card.style.gridColumn = '1 / -1';
    card.appendChild(el('p', 'plugin-desc', text));
    return card;
  }
  function categoryLabel(cat) {
    return MSG.cats[cat] || cat || 'Other';
  }
  function authFail(response, data) {
    if (response.status !== 401 && response.status !== 403) return false;
    panel.hidden = true;
    refreshBtn.hidden = true;
    sessionEl.textContent = '';
    if (response.status === 401) {
      localStorage.removeItem('luna_plugin_token');
      logoutBtn.hidden = true;
      loginNote.hidden = false;
      show(false, (data && data.error) || MSG.needLogin);
    } else {
      logoutBtn.hidden = false;
      loginNote.hidden = true;
      show(false, MSG.forbidden);
    }
    return true;
  }
  function renderStats(counts) {
    const items = [
      [MSG.statUsers, counts.users || 0],
      [MSG.statVerified, counts.verified_users || 0],
      [MSG.statPending, counts.pending_submissions || 0],
      [MSG.statPublished, counts.approved_plugins || 0],
    ];
    statsEl.replaceChildren();
    items.forEach(([label, value]) => {
      const card = el('div', 'stat-card');
      card.appendChild(el('strong', '', String(value)));
      card.appendChild(el('span', '', label));
      statsEl.appendChild(card);
    });
  }
  function renderSettings(settings) {
    setRegistration.checked = !!settings.registration_enabled;
    setVerify.checked = !!settings.require_email_verification;
    setDisposable.checked = !!settings.block_disposable_emails;
  }
  function renderPending(items) {
    pendingEl.replaceChildren();
    pendingCount.textContent = String(items.length);
    if (!items.length) {
      pendingEl.appendChild(emptyCard(MSG.empty));
      return;
    }
    items.forEach((item) => {
      const manifest = item.manifest || {};
      const card = el('article', 'card submission-card');
      const head = el('div', 'plugin-head');
      const info = el('div');
      info.appendChild(el('h3', '', manifest.name || manifest.id || item.plugin_id));
      info.appendChild(el('div', 'plugin-id', (manifest.id || item.plugin_id) + ' · v' + (manifest.version || item.version)));
      head.appendChild(info);
      head.appendChild(el('span', 'tag', categoryLabel(manifest.category)));
      card.appendChild(head);
      if (manifest.description) card.appendChild(el('p', 'plugin-desc', manifest.description));
      if (item.uploader_username) card.appendChild(el('div', 'muted', MSG.author + ': ' + item.uploader_username));
      if (item.created_at) card.appendChild(el('div', 'muted', MSG.submitted + ': ' + item.created_at));
      const actions = el('div', 'submission-actions');
      const approveBtn = el('button', 'btn btn-primary', MSG.approve);
      approveBtn.type = 'button';
      const rejectBtn = el('button', 'btn', MSG.reject);
      rejectBtn.type = 'button';
      const moderate = async (approve) => {
        try {
          const response = await fetch(MSG.approveUrl + item.id + '/' + (approve ? 'approve' : 'reject'), {
            method: 'POST',
            headers: Object.assign({ 'Content-Type': 'application/json' }, authHeaders()),
            body: '{}',
          });
          const result = await response.json().catch(() => ({}));
          if (response.ok) {
            show(true, approve ? MSG.approved : MSG.rejected);
            loadAll();
          } else {
            show(false, result.error || MSG.actionError);
          }
        } catch (err) {
          show(false, MSG.actionError);
        }
      };
      approveBtn.addEventListener('click', () => moderate(true));
      rejectBtn.addEventListener('click', () => moderate(false));
      actions.appendChild(approveBtn);
      actions.appendChild(rejectBtn);
      card.appendChild(actions);
      pendingEl.appendChild(card);
    });
  }
  function renderPublished(items) {
    publishedEl.replaceChildren();
    publishedCount.textContent = String(items.length);
    if (!items.length) {
      publishedEl.appendChild(emptyCard(MSG.publishedEmpty));
      return;
    }
    items.forEach((item) => {
      const card = el('article', 'card plugin-card');
      const head = el('div', 'plugin-head');
      const info = el('div');
      info.appendChild(el('h3', '', item.name || item.id));
      info.appendChild(el('div', 'plugin-id', item.id + ' · v' + item.version));
      head.appendChild(info);
      head.appendChild(el('span', 'tag', categoryLabel(item.category)));
      card.appendChild(head);
      if (item.description) card.appendChild(el('p', 'plugin-desc', item.description));
      const meta = el('div', 'plugin-meta');
      const size = (Number(item.size || 0) / 1024).toFixed(1) + ' KB';
      meta.appendChild(el('span', '', size + (item.approved_at ? ' · ' + item.approved_at : '')));
      meta.appendChild(el('span', 'spacer'));
      const link = el('a', 'btn', MSG.download);
      link.href = item.download_url;
      meta.appendChild(link);
      const delBtn = el('button', 'btn', MSG.deletePlugin);
      delBtn.type = 'button';
      delBtn.addEventListener('click', async () => {
        if (!window.confirm(MSG.confirmDelete)) return;
        try {
          const response = await fetch(
            MSG.pluginsUrl + encodeURIComponent(item.id) + '/' + encodeURIComponent(item.version) + '/remove',
            { method: 'POST', headers: Object.assign({ 'Content-Type': 'application/json' }, authHeaders()), body: '{}' }
          );
          const result = await response.json().catch(() => ({}));
          if (response.ok) {
            show(true, MSG.adminDeleted);
            loadAll();
          } else {
            show(false, result.error || MSG.actionError);
          }
        } catch (err) {
          show(false, MSG.actionError);
        }
      });
      meta.appendChild(delBtn);
      card.appendChild(meta);
      publishedEl.appendChild(card);
    });
  }
  function renderUsers(items, me) {
    usersEl.replaceChildren();
    usersCount.textContent = String(items.length);
    if (!items.length) {
      const row = el('p', 'plugin-desc', MSG.usersEmpty);
      row.style.margin = '8px 0';
      usersEl.appendChild(row);
      return;
    }
    items.forEach((user) => {
      const row = el('div', 'admin-row');
      row.appendChild(el('strong', '', user.username));
      row.appendChild(el('span', 'email', user.email));
      const badges = el('div', 'admin-badges');
      badges.appendChild(el('span', 'tag', user.role === 'admin' ? 'admin' : user.role));
      badges.appendChild(el('span', 'tag', user.verified ? MSG.verifiedBadge : MSG.unverifiedBadge));
      if (user.banned) badges.appendChild(el('span', 'tag', MSG.bannedBadge));
      row.appendChild(badges);
      let metaText = user.created_at || '';
      if (user.banned && user.ban_reason) metaText += ' · ' + user.ban_reason;
      row.appendChild(el('span', 'meta', metaText));
      if (user.role !== 'admin' && (!me || user.id !== me.id)) {
        const actionBtn = el('button', 'btn', user.banned ? MSG.unban : MSG.ban);
        actionBtn.type = 'button';
        actionBtn.style.minHeight = '28px';
        actionBtn.style.padding = '3px 9px';
        actionBtn.style.fontSize = '11px';
        actionBtn.addEventListener('click', async () => {
          let reason = '';
          if (!user.banned) {
            const prompted = window.prompt(MSG.banPrompt, '');
            if (prompted === null) return;
            reason = prompted;
          }
          try {
            const response = await fetch(
              MSG.usersUrl + user.id + '/' + (user.banned ? 'unban' : 'ban'),
              { method: 'POST', headers: Object.assign({ 'Content-Type': 'application/json' }, authHeaders()), body: JSON.stringify({ reason }) }
            );
            const result = await response.json().catch(() => ({}));
            if (response.ok) {
              show(true, user.banned ? MSG.userUnbanned : MSG.userBanned);
              loadAll();
            } else {
              show(false, result.error || MSG.actionError);
            }
          } catch (err) {
            show(false, MSG.actionError);
          }
        });
        row.appendChild(actionBtn);
      } else {
        row.appendChild(el('span', '', ''));
      }
      usersEl.appendChild(row);
    });
  }
  function renderLogs(items) {
    logsEl.replaceChildren();
    logsCount.textContent = String(items.length);
    if (!items.length) {
      const row = el('p', 'plugin-desc', MSG.logsEmpty);
      row.style.margin = '8px 0';
      logsEl.appendChild(row);
      return;
    }
    items.forEach((log) => {
      const row = el('div', 'log-row');
      row.appendChild(el('span', 'log-time', log.created_at || ''));
      row.appendChild(el('span', 'log-actor', log.actor || ''));
      row.appendChild(el('span', 'log-action', log.action || ''));
      row.appendChild(el('span', 'log-target', log.target || ''));
      row.appendChild(el('span', 'log-detail', log.detail || ''));
      logsEl.appendChild(row);
    });
  }
  async function loadAll() {
    if (!hasSession()) {
      panel.hidden = true;
      refreshBtn.hidden = true;
      logoutBtn.hidden = true;
      sessionEl.textContent = '';
      loginNote.hidden = false;
      out.hidden = true;
      return;
    }
    try {
      const headers = authHeaders();
      const [overviewRes, subsRes] = await Promise.all([
        fetch(MSG.overviewUrl, { headers }),
        fetch(MSG.listUrl, { headers }),
      ]);
      const overview = await overviewRes.json().catch(() => ({}));
      if (!overviewRes.ok) {
        if (authFail(overviewRes, overview)) return;
        show(false, overview.error || MSG.actionError);
        return;
      }
      const subs = await subsRes.json().catch(() => ({}));
      if (!subsRes.ok) {
        if (authFail(subsRes, subs)) return;
        show(false, subs.error || MSG.actionError);
        return;
      }
      out.hidden = true;
      loginNote.hidden = true;
      panel.hidden = false;
      refreshBtn.hidden = false;
      logoutBtn.hidden = false;
      if (overview.me) {
        sessionEl.textContent = MSG.sessionAs
          .replace('{username}', overview.me.username)
          .replace('{role}', overview.me.role);
      }
      renderStats(overview.counts || {});
      renderSettings(overview.settings || {});
      renderPending(subs.submissions || []);
      renderPublished(overview.approved || []);
      renderUsers(overview.users || [], overview.me);
      renderLogs(overview.logs || []);
    } catch (err) {
      show(false, MSG.actionError);
    }
  }
  refreshBtn.addEventListener('click', loadAll);
  saveSettingsBtn.addEventListener('click', async () => {
    try {
      const response = await fetch(MSG.settingsUrl, {
        method: 'POST',
        headers: Object.assign({ 'Content-Type': 'application/json' }, authHeaders()),
        body: JSON.stringify({
          registration_enabled: setRegistration.checked,
          require_email_verification: setVerify.checked,
          block_disposable_emails: setDisposable.checked,
        }),
      });
      const result = await response.json().catch(() => ({}));
      if (response.ok) {
        if (result.settings) renderSettings(result.settings);
        show(true, MSG.settingsSaved);
      } else {
        show(false, result.error || MSG.actionError);
      }
    } catch (err) {
      show(false, MSG.actionError);
    }
  });
  logoutBtn.addEventListener('click', async () => {
    try {
      await fetch(MSG.logoutUrl, { method: 'POST', headers: authHeaders() });
    } catch (err) {}
    localStorage.removeItem('luna_plugin_token');
    window.location.href = MSG.adminUrl;
  });
  loadAll();
})();
</script>"""
    cats = {
        key[len("cat_"):]: value for key, value in t.items() if key.startswith("cat_")
    }
    replacements = {
        "__SERVER_VIEWER__": "true" if viewer else "false",
        "__OVERVIEW_URL__": json.dumps(overview_url),
        "__LIST_URL__": json.dumps(list_url),
        "__APPROVE_URL__": json.dumps(approve_url),
        "__LOGOUT_URL__": json.dumps(logout_url),
        "__ADMIN_URL__": json.dumps(admin_url),
        "__SETTINGS_URL__": json.dumps(settings_url),
        "__PLUGINS_URL__": json.dumps(plugins_url),
        "__USERS_URL__": json.dumps(users_url),
        "__EMPTY__": json.dumps(t["admin_empty"]),
        "__NEED_LOGIN__": json.dumps(t["admin_need_login"]),
        "__FORBIDDEN__": json.dumps(t["admin_forbidden"]),
        "__APPROVED__": json.dumps(t["admin_approved"]),
        "__REJECTED__": json.dumps(t["admin_rejected"]),
        "__ACTION_ERROR__": json.dumps(t["admin_action_error"]),
        "__SUBMITTED__": json.dumps(t["admin_submitted"]),
        "__APPROVE__": json.dumps(t["approve"]),
        "__REJECT__": json.dumps(t["reject"]),
        "__SESSION_AS__": json.dumps(t["session_as"]),
        "__STAT_USERS__": json.dumps(t["stat_users"]),
        "__STAT_VERIFIED__": json.dumps(t["stat_verified"]),
        "__STAT_PENDING__": json.dumps(t["stat_pending"]),
        "__STAT_PUBLISHED__": json.dumps(t["stat_published"]),
        "__PUBLISHED_EMPTY__": json.dumps(t["published_empty"]),
        "__USERS_EMPTY__": json.dumps(t["users_empty"]),
        "__LOGS_EMPTY__": json.dumps(t["logs_empty"]),
        "__VERIFIED_BADGE__": json.dumps(t["verified_badge"]),
        "__UNVERIFIED_BADGE__": json.dumps(t["unverified_badge"]),
        "__BANNED_BADGE__": json.dumps(t["banned_badge"]),
        "__AUTHOR__": json.dumps(t["author"]),
        "__DOWNLOAD__": json.dumps(t["download"]),
        "__DELETE_PLUGIN__": json.dumps(t["delete_plugin"]),
        "__CONFIRM_DELETE__": json.dumps(t["confirm_delete"]),
        "__ADMIN_DELETED__": json.dumps(t["admin_deleted"]),
        "__BAN__": json.dumps(t["ban"]),
        "__UNBAN__": json.dumps(t["unban"]),
        "__BAN_PROMPT__": json.dumps(t["ban_prompt"]),
        "__USER_BANNED__": json.dumps(t["user_banned"]),
        "__USER_UNBANNED__": json.dumps(t["user_unbanned"]),
        "__SETTINGS_SAVED__": json.dumps(t["settings_saved"]),
        "__CATS__": json.dumps(cats, ensure_ascii=False),
    }
    for key, value in replacements.items():
        script = script.replace(key, value)
    body += script
    return page(
        f'{t["admin"]} — Luna Plugins',
        body,
        lang,
        config,
        active="admin",
        route="/admin",
        viewer=viewer,
    )


def profile_html(
    lang: str,
    config: SiteConfig,
    viewer: Optional[dict],
    submissions: Optional[list[dict]] = None,
) -> str:
    t = LABELS[lang]
    base = config.base_path
    if not viewer:
        body = f"""
<section class="section" style="max-width:820px;margin-bottom:0">
  <p class="eyebrow"><span class="eyebrow-dot" aria-hidden="true"></span>{html.escape(t["nav_profile"])}</p>
  <h1 class="page-title">{html.escape(t["profile_title"])}</h1>
  <p class="page-lead">{html.escape(t["profile_login_needed"])}</p>
  <div class="actions">
    <a class="btn btn-primary" href="{base}/login?lang={lang}">{_icon("lock")}{html.escape(t["nav_login"])}</a>
  </div>
</section>
"""
        return page(
            f'{t["profile_title"]} — Luna Plugins',
            body,
            lang,
            config,
            active="profile",
            route="/profile",
            viewer=None,
        )

    role_label = t["role_admin"] if viewer.get("role") == "admin" else t["role_user"]
    initial = html.escape((viewer.get("username") or "?")[:1].upper())
    username = html.escape(viewer.get("username") or "")
    email = html.escape(viewer.get("email") or "")
    created = html.escape(viewer.get("created_at") or "")
    language = html.escape(viewer.get("language") or lang)
    verified = bool(viewer.get("verified"))
    verify_badge = t["verified_badge"] if verified else t["unverified_badge"]
    target = f"{base}/admin?lang={lang}" if viewer.get("role") == "admin" else f"{base}/upload?lang={lang}"
    target_label = t["nav_admin"] if viewer.get("role") == "admin" else t["nav_upload"]
    subs = submissions or []
    cards = []
    for item in subs:
        manifest = item.get("manifest") or {}
        name = html.escape(manifest.get("name") or item.get("plugin_id") or "")
        plugin_id = html.escape(str(manifest.get("id") or item.get("plugin_id") or ""))
        version = html.escape(str(manifest.get("version") or item.get("version") or ""))
        category = html.escape(
            str(manifest.get("category") or "Other")
        )
        status = html.escape(str(item.get("status") or ""))
        created_at = html.escape(str(item.get("created_at") or ""))
        note = html.escape(str(item.get("note") or ""))
        note_html = f'<div class="muted">{note}</div>' if note else ""
        raw_plugin_id = str(manifest.get("id") or item.get("plugin_id") or "")
        update_href = f"{base}/upload?plugin={quote(raw_plugin_id)}&lang={lang}"
        update_html = ""
        if raw_plugin_id and str(item.get("status") or "") in ("approved", "rejected"):
            update_html = (
                f'<div class="submission-actions">'
                f'<a class="btn" href="{html.escape(update_href, quote=True)}">'
                f'{_icon("refresh")}{html.escape(t["update_plugin"])}</a></div>'
            )
        cards.append(
            f'<article class="card submission-card">'
            f'<div class="plugin-head"><div><h3>{name}</h3>'
            f'<div class="plugin-id">{plugin_id} · v{version}</div></div>'
            f'<span class="tag">{status}</span></div>'
            f'<div class="plugin-meta" style="margin-top:0;padding-top:8px;border-top:0">'
            f'<span>{category}</span><span class="spacer"></span><span>{created_at}</span></div>'
            f'{note_html}{update_html}</article>'
        )
    if cards:
        subs_html = f'<div class="plugin-grid">{"".join(cards)}</div>'
    else:
        subs_html = f'<div class="card" style="padding:18px"><p class="plugin-desc" style="margin:0">{html.escape(t["profile_no_submissions"])}</p></div>'
    body = f"""
<section class="section" style="max-width:960px;margin-bottom:0">
  <p class="eyebrow"><span class="eyebrow-dot" aria-hidden="true"></span>{html.escape(t["nav_profile"])}</p>
  <h1 class="page-title">{html.escape(t["profile_title"])}</h1>
  <div class="card form-card is-wide" style="max-width:960px;margin-bottom:18px">
    <div style="display:flex;align-items:center;gap:16px;flex-wrap:wrap">
      <span class="account-avatar" style="width:64px;height:64px;font-size:26px">{initial}</span>
      <div style="min-width:0">
        <h2 style="margin:0 0 2px;font-size:24px;letter-spacing:-0.02em">{username}</h2>
        <p class="plugin-desc" style="margin:0 0 6px;overflow-wrap:anywhere">{email}</p>
        <div class="admin-badges" style="justify-content:flex-start">
          <span class="tag">{html.escape(role_label)}</span>
          <span class="tag">{html.escape(verify_badge)}</span>
          <span class="tag">{language}</span>
        </div>
      </div>
    </div>
    <p class="muted" style="margin:14px 0 0">{html.escape(t["profile_member_since"])}: {created}</p>
    <div class="actions" style="margin:14px 0 0">
      <a class="btn" href="{target}">{_icon("code")}{html.escape(target_label)}</a>
    </div>
  </div>
  <section class="admin-section">
    <header class="admin-section-head">
      <h2>{html.escape(t["profile_submissions_title"])}</h2>
      <span class="tag">{len(subs)}</span>
    </header>
    {subs_html}
  </section>
</section>
"""
    return page(
        f'{t["profile_title"]} — Luna Plugins',
        body,
        lang,
        config,
        active="profile",
        route="/profile",
        viewer=viewer,
    )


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
        self.send_header(
            "Content-Security-Policy",
            "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; "
            "img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; "
            "frame-ancestors 'self'; base-uri 'self'",
        )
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
        page_routes = {
            "/",
            "/index.html",
            "/register",
            "/login",
            "/upload",
            "/admin",
            "/profile",
            "/verify",
            "/privacy",
            "/terms",
        }
        viewer = self.reg.session_user(self._token()) if path in page_routes else None
        settings = self.reg.get_settings() if path in ("/", "/index.html", "/register", "/login") else None
        if path in ("/", "/index.html"):
            self._send_html(
                landing_html(self.reg.public_catalog(), lang, self.reg.config, viewer, settings)
            )
            return
        if path == "/register":
            self._send_html(auth_html(lang, True, self.reg.config, viewer, settings))
            return
        if path == "/login":
            self._send_html(auth_html(lang, False, self.reg.config, viewer, settings))
            return
        if path in ("/privacy", "/terms"):
            self._send_html(legal_html(lang, path[1:], self.reg.config, viewer))
            return
        if path == "/upload":
            hint: Optional[tuple[str, str]] = None
            hint_id = (query.get("plugin") or [""])[0].strip()
            if hint_id and ID_RE.match(hint_id):
                hint = (hint_id, self.reg.published_version(hint_id) or "?")
            self._send_html(upload_html(lang, self.reg.config, viewer, hint))
            return
        if path == "/admin":
            self._send_html(admin_html(lang, self.reg.config, viewer))
            return
        if path == "/profile":
            subs = self.reg.user_submissions(viewer["id"]) if viewer else []
            self._send_html(profile_html(lang, self.reg.config, viewer, subs))
            return
        if path == "/verify":
            token = (query.get("token") or [""])[0]
            if not token:
                raise SiteError("Brak tokenu weryfikacyjnego.", 400)
            user = self.reg.verify_account(token)
            t = LABELS[lang]
            verify_body = f"""
<section class="section" style="max-width:820px;margin-bottom:0">
  <p class="eyebrow"><span class="eyebrow-dot" aria-hidden="true"></span>{html.escape(t["nav_account"])}</p>
  <h1 class="page-title">{html.escape(t["verify_ok_title"])}</h1>
  <p class="page-lead">{html.escape(t["verify_ok_text"].replace("{username}", user["username"]))}</p>
  <div class="actions">
    <a class="btn btn-primary" href="{base}/login?lang={lang}">{_icon("lock")}{html.escape(t["verify_login"])}</a>
  </div>
</section>
"""
            self._send_html(
                page(
                    f'{t["verify_ok_title"]} — Luna Plugins',
                    verify_body,
                    lang,
                    self.reg.config,
                    active="login",
                    route="/verify",
                    viewer=viewer,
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
        if path == "/api/v1/settings":
            self._send_json(self.reg.public_settings())
            return
        if path == "/api/me":
            self._send_json({"user": self._require_user()})
            return
        if path == "/api/admin/overview":
            user = self._require_user(admin=True)
            self._send_json(self.reg.admin_overview(user))
            return
        if path == "/api/admin/settings":
            self._require_user(admin=True)
            self._send_json({"settings": self.reg.get_settings()})
            return
        if path == "/api/admin/logs":
            self._require_user(admin=True)
            limit_raw = (query.get("limit") or ["100"])[0]
            try:
                limit = int(limit_raw)
            except ValueError:
                limit = 100
            self._send_json({"logs": self.reg.admin_logs(limit)})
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
                plugin_id = unquote(parts[0])
                version = unquote(parts[1][: -len(".tar.gz")])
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
            if len(parts) >= 3:
                plugin_id = unquote(parts[0])
                version = unquote(parts[1])
                image_path = "/".join(unquote(part) for part in parts[2:])
                found = self.reg.plugin_image(plugin_id, version, image_path)
                if found is None:
                    raise SiteError("Nie znaleziono obrazu.", 404)
                data, mime = found
                self.send_response(200)
                self.send_header("Content-Type", mime)
                self.send_header("Content-Length", str(len(data)))
                self.send_header("Cache-Control", "public, max-age=3600")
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
                accept_terms=bool(data.get("accept_terms", False)),
            )
            message = (
                "Konto utworzone i aktywne."
                if user.get("verified")
                else "Konto utworzone. Sprawdź e-mail i kliknij link weryfikacyjny."
            )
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
            cookie_path = self.reg.config.base_path or "/"
            cookie = f"luna_session=; HttpOnly; SameSite=Lax; Path={cookie_path}; Max-Age=0"
            self._send_json({"ok": True}, extra_headers={"Set-Cookie": cookie})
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
        if path == "/api/admin/settings":
            user = self._require_user(admin=True)
            data = self._json_body()
            if isinstance(data.get("settings"), dict):
                data = data["settings"]
            updated = self.reg.update_settings(user, data)
            self._send_json({"ok": True, "settings": updated})
            return
        if path.startswith("/api/admin/plugins/"):
            user = self._require_user(admin=True)
            rest = path[len("/api/admin/plugins/"):].split("/")
            if len(rest) == 3 and rest[2] in ("remove", "delete"):
                result = self.reg.delete_plugin(
                    user, unquote(rest[0]), unquote(rest[1])
                )
                self._send_json(result)
                return
        if path.startswith("/api/admin/users/"):
            user = self._require_user(admin=True)
            rest = path[len("/api/admin/users/"):].split("/")
            if len(rest) == 2 and rest[1] in ("ban", "unban"):
                try:
                    target_id = int(rest[0])
                except ValueError:
                    raise SiteError("Nieprawidłowy identyfikator użytkownika.", 400) from None
                data = self._json_body()
                result = self.reg.set_user_ban(
                    user, target_id, rest[1] == "ban", str(data.get("reason", ""))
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
