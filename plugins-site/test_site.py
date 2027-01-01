"""End-to-end tests for the Luna plugin registry server (stdlib only).

Run: cd plugins-site && python3 -m unittest test_site -v
"""

from __future__ import annotations

import io
import json
import tarfile
import tempfile
import threading
import unittest
import zipfile
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

import luna_plugins_site as site


def plugin_archive(manifest: dict, files: dict[str, bytes] | None = None) -> bytes:
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w:gz") as tar:
        data = json.dumps(manifest).encode("utf-8")
        info = tarfile.TarInfo("plugin.json")
        info.size = len(data)
        tar.addfile(info, io.BytesIO(data))
        for name, content in (files or {"main.lua": b"return {}\n"}).items():
            info = tarfile.TarInfo(name)
            info.size = len(content)
            tar.addfile(info, io.BytesIO(content))
    return buffer.getvalue()


def plugin_zip(manifest: dict, files: dict[str, bytes] | None = None) -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("plugin.json", json.dumps(manifest).encode("utf-8"))
        for name, content in (files or {"main.lua": b"return {}\n"}).items():
            zf.writestr(name, content)
    return buffer.getvalue()


def base_manifest(**overrides) -> dict:
    manifest = {
        "id": "sample",
        "name": "Sample",
        "version": "1.0.0",
        "entry": "main.lua",
        "description": {"en": "Sample widget"},
        "placements": ["desktop"],
        "category": "Widgets",
        "refresh_secs": 60,
        "api": 1,
    }
    manifest.update(overrides)
    return manifest


class SiteTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.tmp = tempfile.TemporaryDirectory()
        root = Path(cls.tmp.name)
        config = site.SiteConfig(
            data_dir=root,
            db_path=root / "registry.sqlite3",
            storage_dir=root / "storage",
            public_url="http://127.0.0.1",
            dev=True,
        )
        cls.registry = site.Registry(config)
        cls.registry.create_admin("admin", "admin@paganlinux.eu", "admin-password-123")
        cls.server = site.LunaServer(("127.0.0.1", 0), cls.registry)
        cls.base = f"http://127.0.0.1:{cls.server.server_address[1]}"
        cls.thread = threading.Thread(target=cls.server.serve_forever, daemon=True)
        cls.thread.start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.shutdown()
        cls.server.server_close()
        cls.tmp.cleanup()

    def request(
        self,
        method: str,
        path: str,
        body: object = None,
        headers: dict[str, str] | None = None,
        raw_body: bytes | None = None,
    ) -> tuple[int, bytes, dict[str, str]]:
        req_headers = dict(headers or {})
        data = raw_body
        if body is not None:
            data = json.dumps(body).encode("utf-8")
            req_headers.setdefault("Content-Type", "application/json")
        request = urllib.request.Request(
            self.base + path, data=data, method=method, headers=req_headers
        )
        try:
            with urllib.request.urlopen(request, timeout=10) as response:
                return response.status, response.read(), dict(response.headers)
        except urllib.error.HTTPError as exc:
            return exc.code, exc.read(), dict(exc.headers)

    def json_request(self, method: str, path: str, body: object = None, **kwargs):
        status, data, _ = self.request(method, path, body=body, **kwargs)
        return status, json.loads(data.decode("utf-8"))

    def register_and_login(self, username: str, email: str) -> str:
        status, payload = self.json_request(
            "POST",
            "/api/register",
            {
                "username": username,
                "email": email,
                "password": "secret-password-1",
                "language": "en",
                "accept_terms": True,
            },
        )
        self.assertEqual(status, 201, payload)
        verify_url = payload["verify_url"]
        token = urllib.parse.parse_qs(urllib.parse.urlparse(verify_url).query)["token"][0]
        status, _, _ = self.request("GET", f"/verify?token={urllib.parse.quote(token)}")
        self.assertEqual(status, 200)
        status, payload = self.json_request(
            "POST", "/api/login", {"username": username, "password": "secret-password-1"}
        )
        self.assertEqual(status, 200, payload)
        return payload["token"]

    def test_ban_and_unban_user(self) -> None:
        token = self.register_and_login("banme", "banme@example.org")
        _, admin_payload = self.json_request(
            "POST",
            "/api/login",
            {"username": "admin", "password": "admin-password-123"},
        )
        admin_token = admin_payload["token"]
        status, overview = self.json_request(
            "GET", "/api/admin/overview", headers={"Authorization": f"Bearer {admin_token}"}
        )
        target = next(u for u in overview["users"] if u["username"] == "banme")

        status, banned = self.json_request(
            "POST",
            f"/api/admin/users/{target['id']}/ban",
            {"reason": "test ban"},
            headers={"Authorization": f"Bearer {admin_token}"},
        )
        self.assertEqual(status, 200, banned)
        self.assertTrue(banned["banned"])

        status, payload = self.json_request(
            "POST", "/api/login", {"username": "banme", "password": "secret-password-1"}
        )
        self.assertEqual(status, 403, payload)
        status, _, _ = self.request("GET", "/api/me", headers={"Authorization": f"Bearer {token}"})
        self.assertEqual(status, 401)

        status, unbanned = self.json_request(
            "POST",
            f"/api/admin/users/{target['id']}/unban",
            {},
            headers={"Authorization": f"Bearer {admin_token}"},
        )
        self.assertEqual(status, 200, unbanned)
        self.assertFalse(unbanned["banned"])
        status, payload = self.json_request(
            "POST", "/api/login", {"username": "banme", "password": "secret-password-1"}
        )
        self.assertEqual(status, 200, payload)

    def test_delete_plugin_and_logs(self) -> None:
        token = self.register_and_login("deleter", "deleter@example.org")
        archive = plugin_archive(base_manifest(id="todelete", version="1.0.0"))
        status, raw, _ = self.request(
            "POST",
            "/api/plugins",
            raw_body=archive,
            headers={"Authorization": f"Bearer {token}", "Content-Type": "application/gzip"},
        )
        self.assertEqual(status, 201, raw)
        submission = json.loads(raw.decode("utf-8"))
        _, admin_payload = self.json_request(
            "POST",
            "/api/login",
            {"username": "admin", "password": "admin-password-123"},
        )
        admin_token = admin_payload["token"]
        status, _ = self.json_request(
            "POST",
            f"/api/admin/submissions/{submission['id']}/approve",
            {},
            headers={"Authorization": f"Bearer {admin_token}"},
        )
        self.assertEqual(status, 200)

        status, deleted = self.json_request(
            "POST",
            "/api/admin/plugins/todelete/1.0.0/remove",
            {},
            headers={"Authorization": f"Bearer {admin_token}"},
        )
        self.assertEqual(status, 200, deleted)
        _, raw, _ = self.request("GET", "/api/v1/plugins.json")
        catalog = json.loads(raw.decode("utf-8"))
        self.assertFalse(any(p["id"] == "todelete" for p in catalog["plugins"]))

        status, overview = self.json_request(
            "GET", "/api/admin/overview", headers={"Authorization": f"Bearer {admin_token}"}
        )
        self.assertEqual(status, 200)
        actions = {entry["action"] for entry in overview["logs"]}
        self.assertIn("plugin.approve", actions)
        self.assertIn("plugin.delete", actions)

    def test_registration_settings_toggle(self) -> None:
        _, admin_payload = self.json_request(
            "POST",
            "/api/login",
            {"username": "admin", "password": "admin-password-123"},
        )
        admin_token = admin_payload["token"]
        try:
            status, payload = self.json_request(
                "POST",
                "/api/admin/settings",
                {"registration_enabled": False},
                headers={"Authorization": f"Bearer {admin_token}"},
            )
            self.assertEqual(status, 200, payload)
            status, payload = self.json_request(
                "POST",
                "/api/register",
                {
                    "username": "closed",
                    "email": "closed@example.org",
                    "password": "secret-password-1",
                    "language": "en",
                    "accept_terms": True,
                },
            )
            self.assertEqual(status, 403, payload)

            status, payload = self.json_request(
                "POST",
                "/api/admin/settings",
                {"registration_enabled": True, "require_email_verification": False},
                headers={"Authorization": f"Bearer {admin_token}"},
            )
            self.assertEqual(status, 200, payload)
            status, payload = self.json_request(
                "POST",
                "/api/register",
                {
                    "username": "instant",
                    "email": "instant@example.org",
                    "password": "secret-password-1",
                    "language": "en",
                    "accept_terms": True,
                },
            )
            self.assertEqual(status, 201, payload)
            self.assertTrue(payload["verified"])
            status, payload = self.json_request(
                "POST", "/api/login", {"username": "instant", "password": "secret-password-1"}
            )
            self.assertEqual(status, 200, payload)
        finally:
            self.json_request(
                "POST",
                "/api/admin/settings",
                {
                    "registration_enabled": True,
                    "require_email_verification": True,
                    "block_disposable_emails": True,
                },
                headers={"Authorization": f"Bearer {admin_token}"},
            )

    def test_logged_in_navigation_shows_profile(self) -> None:
        token = self.register_and_login("navuser", "navuser@example.org")
        status, raw, headers = self.request("GET", "/", headers={"Authorization": f"Bearer {token}"})
        self.assertEqual(status, 200)
        html = raw.decode("utf-8")
        self.assertIn("nav-logout", html)
        self.assertIn("navuser", html)
        self.assertNotIn('href="/login', html)
        self.assertNotIn('href="/register', html)
        status, raw, _ = self.request(
            "GET", "/profile", headers={"Authorization": f"Bearer {token}"}
        )
        self.assertEqual(status, 200)
        self.assertIn("navuser@example.org", raw.decode("utf-8"))

    def test_disposable_email_is_rejected(self) -> None:
        status, payload = self.json_request(
            "POST",
            "/api/register",
            {
                "username": "tempuser",
                "email": "temp@mailinator.com",
                "password": "secret-password-1",
                "language": "en",
                "accept_terms": True,
            },
        )
        self.assertEqual(status, 400)
        self.assertIn("error", payload)

    def test_verification_required_before_upload(self) -> None:
        status, payload = self.json_request(
            "POST",
            "/api/register",
            {
                "username": "unverified",
                "email": "unverified@example.org",
                "password": "secret-password-1",
                "language": "en",
                "accept_terms": True,
            },
        )
        self.assertEqual(status, 201, payload)
        status, payload = self.json_request(
            "POST", "/api/login", {"username": "unverified", "password": "secret-password-1"}
        )
        # unverified accounts cannot log in at all
        self.assertIn(status, (401, 403), payload)

    def test_upload_approval_catalog_and_download(self) -> None:
        token = self.register_and_login("dev1", "dev1@example.org")
        archive = plugin_archive(base_manifest(id="sample", version="1.0.0"))
        status, raw, _ = self.request(
            "POST",
            "/api/plugins",
            raw_body=archive,
            headers={
                "Authorization": f"Bearer {token}",
                "Content-Type": "application/gzip",
                "X-Plugin-Filename": "sample-1.0.0.tar.gz",
            },
        )
        self.assertEqual(status, 201, raw)
        submission = json.loads(raw.decode("utf-8"))

        _, admin_payload = self.json_request(
            "POST",
            "/api/login",
            {"username": "admin", "password": "admin-password-123"},
        )
        admin_token = admin_payload["token"]
        status, pending = self.json_request(
            "GET",
            "/api/admin/submissions?status=pending",
            headers={"Authorization": f"Bearer {admin_token}"},
        )
        self.assertEqual(status, 200, pending)
        self.assertTrue(any(s["id"] == submission["id"] for s in pending["submissions"]))

        status, approved = self.json_request(
            "POST",
            f"/api/admin/submissions/{submission['id']}/approve",
            {},
            headers={"Authorization": f"Bearer {admin_token}"},
        )
        self.assertEqual(status, 200, approved)

        status, raw, _ = self.request("GET", "/api/v1/plugins.json")
        self.assertEqual(status, 200)
        catalog = json.loads(raw.decode("utf-8"))
        entry = next(p for p in catalog["plugins"] if p["id"] == "sample")
        self.assertEqual(entry["version"], "1.0.0")
        self.assertEqual(entry["category"], "Widgets")
        self.assertEqual(entry["sha256"], site.sha256_hex(archive))
        self.assertTrue(entry["download_url"].endswith("/api/v1/plugins/sample/1.0.0.tar.gz"))

        status, downloaded, _ = self.request("GET", "/api/v1/plugins/sample/1.0.0.tar.gz")
        self.assertEqual(status, 200)
        self.assertEqual(downloaded, archive)

    def test_plugin_images_settings_and_metadata(self) -> None:
        token = self.register_and_login("imgdev", "imgdev@example.org")
        image_bytes = b"\x89PNG\r\n\x1a\nfake-preview"
        manifest = base_manifest(
            id="imgplug",
            version="1.2.3",
            author="Alice",
            license="GPL-3.0-or-later",
            images=["screenshots/preview.png"],
            style={"accent": "#4aa3ff", "compact": True, "show_items": False},
            settings=[
                {
                    "key": "city",
                    "type": "text",
                    "label": "City",
                    "label_key": "settings.city",
                    "default": "Warszawa",
                },
                {
                    "key": "lat",
                    "type": "number",
                    "label": "Latitude",
                    "min": -90,
                    "max": 90,
                    "default": 52.2297,
                },
                {
                    "key": "units",
                    "type": "select",
                    "label": "Units",
                    "default": "metric",
                    "options": [
                        {"value": "metric", "label": "Metric"},
                        {"value": "imperial", "label": "Imperial"},
                    ],
                },
            ],
        )
        archive = plugin_archive(
            manifest,
            {"main.lua": b"return {}\n", "screenshots/preview.png": image_bytes},
        )
        status, raw, _ = self.request(
            "POST",
            "/api/plugins",
            raw_body=archive,
            headers={"Authorization": f"Bearer {token}", "Content-Type": "application/gzip"},
        )
        self.assertEqual(status, 201, raw)
        submission = json.loads(raw.decode("utf-8"))

        _, admin_payload = self.json_request(
            "POST",
            "/api/login",
            {"username": "admin", "password": "admin-password-123"},
        )
        admin_token = admin_payload["token"]
        status, payload = self.json_request(
            "POST",
            f"/api/admin/submissions/{submission['id']}/approve",
            {},
            headers={"Authorization": f"Bearer {admin_token}"},
        )
        self.assertEqual(status, 200, payload)

        status, raw, _ = self.request("GET", "/api/v1/plugins.json")
        self.assertEqual(status, 200)
        catalog = json.loads(raw.decode("utf-8"))
        entry = next(p for p in catalog["plugins"] if p["id"] == "imgplug")
        self.assertEqual(entry["author"], "Alice")
        self.assertEqual(entry["license"], "GPL-3.0-or-later")
        self.assertEqual(entry["images"], ["screenshots/preview.png"])
        self.assertEqual(entry["settings"][0]["label_key"], "settings.city")
        self.assertEqual(entry["settings"][2]["options"][1]["value"], "imperial")
        self.assertEqual(
            entry["style"],
            {"accent": "#4aa3ff", "compact": True, "show_items": False},
        )
        self.assertEqual(len(entry["image_urls"]), 1)
        image_url = entry["image_urls"][0]
        self.assertTrue(
            image_url.endswith("/api/v1/plugins/imgplug/1.2.3/screenshots/preview.png")
        )

        status, data, _ = self.request("GET", "/api/v1/plugins/imgplug/1.2.3/screenshots/preview.png")
        self.assertEqual(status, 200)
        self.assertEqual(data, image_bytes)

        status, _, _ = self.request("GET", "/api/v1/plugins/imgplug/1.2.3/other.png")
        self.assertEqual(status, 404)

        status, raw, _ = self.request("GET", "/?lang=en")
        html = raw.decode("utf-8")
        self.assertIn("imgplug", html)
        self.assertIn("Alice", html)
        self.assertIn("GPL-3.0-or-later", html)

        # The author can start a plugin update from their profile.
        status, raw, _ = self.request(
            "GET", "/profile?lang=en", headers={"Authorization": f"Bearer {token}"}
        )
        self.assertEqual(status, 200)
        profile = raw.decode("utf-8")
        self.assertIn("/upload?plugin=imgplug", profile)
        self.assertIn("Update plugin", profile)
        status, raw, _ = self.request("GET", "/upload?plugin=imgplug&lang=en")
        self.assertEqual(status, 200)
        upload = raw.decode("utf-8")
        self.assertIn("You are updating plugin imgplug", upload)
        self.assertIn("1.2.3", upload)

        bad = plugin_archive(base_manifest(id="badimage", images=["../evil.png"]))
        status, raw, _ = self.request(
            "POST",
            "/api/plugins",
            raw_body=bad,
            headers={"Authorization": f"Bearer {token}", "Content-Type": "application/gzip"},
        )
        self.assertEqual(status, 400, raw)

        bad_settings = plugin_archive(
            base_manifest(
                id="badsettings",
                settings=[{"key": "mode", "type": "select", "options": []}],
            )
        )
        status, raw, _ = self.request(
            "POST",
            "/api/plugins",
            raw_body=bad_settings,
            headers={"Authorization": f"Bearer {token}", "Content-Type": "application/gzip"},
        )
        self.assertEqual(status, 400, raw)

        bad_style = plugin_archive(
            base_manifest(id="badstyle", style={"accent": "blue"})
        )
        status, raw, _ = self.request(
            "POST",
            "/api/plugins",
            raw_body=bad_style,
            headers={"Authorization": f"Bearer {token}", "Content-Type": "application/gzip"},
        )
        self.assertEqual(status, 400, raw)

    def test_pseudo_app_fields_are_kept_in_manifest(self) -> None:
        normalized = self.registry.validate_manifest(
            base_manifest(pseudo_app=True, app_icon="weather")
        )
        self.assertTrue(normalized["pseudo_app"])
        self.assertEqual(normalized["app_icon"], "weather")
        self.assertFalse(self.registry.validate_manifest(base_manifest())["pseudo_app"])
        with self.assertRaises(site.SiteError):
            self.registry.validate_manifest(base_manifest(pseudo_app="yes"))

    def test_network_hosts_validation(self) -> None:
        normalized = self.registry.validate_manifest(
            base_manifest(
                permissions=["network"],
                network_hosts=["api.open-meteo.com", "*.open-meteo.com"],
            )
        )
        self.assertEqual(
            normalized["network_hosts"], ["api.open-meteo.com", "*.open-meteo.com"]
        )
        self.assertEqual(self.registry.validate_manifest(base_manifest())["network_hosts"], [])
        with self.assertRaises(site.SiteError):
            self.registry.validate_manifest(
                base_manifest(permissions=["network"], network_hosts=["https://api.open-meteo.com"])
            )
        with self.assertRaises(site.SiteError):
            self.registry.validate_manifest(
                base_manifest(network_hosts=["api.open-meteo.com"])
            )
        with self.assertRaises(site.SiteError):
            self.registry.validate_manifest(
                base_manifest(
                    permissions=["network"],
                    network_hosts=[f"h{i}.example" for i in range(17)],
                )
            )

    def test_lua_scan_rejects_blocked_apis_but_ignores_comments_and_strings(self) -> None:
        for index, script in enumerate(
            [
                "function render(ctx) os.execute('id') end",
                "local f = load('return 1')",
                "local t = require('socket')",
                "debug.getinfo(1)",
            ]
        ):
            with self.assertRaises(site.SiteError, msg=script):
                self.registry.inspect_archive(
                    plugin_archive(
                        base_manifest(id=f"evil{index}"),
                        files={"main.lua": script.encode("utf-8")},
                    )
                )
        safe = plugin_archive(
            base_manifest(id="safescan"),
            files={
                "main.lua": (
                    "-- os.execute is not used here\n"
                    'function render(ctx) return { title = "os.execute(1) io.open" } end\n'
                ).encode("utf-8")
            },
        )
        manifest, plugin_id = self.registry.inspect_archive(safe)
        self.assertEqual(plugin_id, "safescan")

    def test_zip_upload_is_accepted_and_normalized_to_targz(self) -> None:
        token = self.register_and_login("zipdev", "zipdev@example.org")
        archive = plugin_zip(base_manifest(id="zipwidget", version="1.0.0"))
        status, raw, _ = self.request(
            "POST",
            "/api/plugins",
            raw_body=archive,
            headers={
                "Authorization": f"Bearer {token}",
                "Content-Type": "application/zip",
                "X-Plugin-Filename": "zipwidget.zip",
            },
        )
        self.assertEqual(status, 201, raw)
        submission = json.loads(raw.decode("utf-8"))
        self.assertEqual(submission["source_format"], "zip")

        _, admin_payload = self.json_request(
            "POST",
            "/api/login",
            {"username": "admin", "password": "admin-password-123"},
        )
        admin_token = admin_payload["token"]
        status, _ = self.json_request(
            "POST",
            f"/api/admin/submissions/{submission['id']}/approve",
            {},
            headers={"Authorization": f"Bearer {admin_token}"},
        )
        self.assertEqual(status, 200)

        status, raw, _ = self.request("GET", "/api/v1/plugins/zipwidget/1.0.0.tar.gz")
        self.assertEqual(status, 200)
        with tarfile.open(fileobj=io.BytesIO(raw), mode="r:gz") as tf:
            names = tf.getnames()
        self.assertIn("plugin.json", names)
        self.assertIn("main.lua", names)

    def test_zip_traversal_is_rejected(self) -> None:
        token = self.register_and_login("zipbad", "zipbad@example.org")
        archive = plugin_zip(
            base_manifest(id="zipsafe"),
            {"main.lua": b"return {}\n", "../evil.lua": b"nope"},
        )
        status, raw, _ = self.request(
            "POST",
            "/api/plugins",
            raw_body=archive,
            headers={
                "Authorization": f"Bearer {token}",
                "Content-Type": "application/zip",
            },
        )
        self.assertEqual(status, 400, raw)

    def test_admin_overview_and_role_checks(self) -> None:
        token = self.register_and_login("overviewdev", "overview@example.org")
        status, payload = self.json_request(
            "GET", "/api/admin/overview", headers={"Authorization": f"Bearer {token}"}
        )
        self.assertEqual(status, 403, payload)

        _, admin_payload = self.json_request(
            "POST",
            "/api/login",
            {"username": "admin", "password": "admin-password-123"},
        )
        admin_token = admin_payload["token"]
        status, overview = self.json_request(
            "GET", "/api/admin/overview", headers={"Authorization": f"Bearer {admin_token}"}
        )
        self.assertEqual(status, 200, overview)
        self.assertEqual(overview["me"]["role"], "admin")
        self.assertGreaterEqual(overview["counts"]["users"], 2)
        self.assertIn("pending_submissions", overview["counts"])
        self.assertIn("approved", overview)
        self.assertIn("users", overview)

    def test_invalid_category_and_path_traversal_are_rejected(self) -> None:
        token = self.register_and_login("dev2", "dev2@example.org")
        bad_category = plugin_archive(base_manifest(id="badcat", category="Bogus"))
        status, raw, _ = self.request(
            "POST",
            "/api/plugins",
            raw_body=bad_category,
            headers={"Authorization": f"Bearer {token}", "Content-Type": "application/gzip"},
        )
        self.assertEqual(status, 400, raw)

        traversal = plugin_archive(
            base_manifest(id="traversal"),
            {"main.lua": b"return {}\n", "../evil.lua": b"nope"},
        )
        status, raw, _ = self.request(
            "POST",
            "/api/plugins",
            raw_body=traversal,
            headers={"Authorization": f"Bearer {token}", "Content-Type": "application/gzip"},
        )
        self.assertEqual(status, 400, raw)

    def test_html_pages_render_in_all_languages(self) -> None:
        for path in ("/", "/register", "/login", "/upload", "/admin", "/privacy", "/terms"):
            for lang in ("pl", "en", "de"):
                status, raw, _ = self.request("GET", f"{path}?lang={lang}")
                self.assertEqual(status, 200, path)
                self.assertIn(b"<html", raw.lower())

    def test_registration_requires_terms_acceptance(self) -> None:
        for value in (None, False):
            payload = {
                "username": "noterms",
                "email": "noterms@example.org",
                "password": "secret-password-1",
                "language": "en",
            }
            if value is not None:
                payload["accept_terms"] = value
            status, body = self.json_request("POST", "/api/register", payload)
            self.assertEqual(status, 400, body)
            self.assertIn("error", body)
        status, raw, _ = self.request("GET", "/register?lang=en")
        self.assertEqual(status, 200)
        self.assertIn(b'id="accept_terms"', raw)

    def test_emails_are_encrypted_at_rest(self) -> None:
        self.register_and_login("cryptouser", "cryptouser@example.org")
        with self.registry.connect() as conn:
            row = conn.execute(
                "SELECT email, email_hash, terms_accepted_at FROM users WHERE username = ?",
                ("cryptouser",),
            ).fetchone()
            logs = conn.execute(
                "SELECT actor, target, detail FROM logs"
            ).fetchall()
        self.assertIsNotNone(row)
        self.assertTrue(row["email"].startswith(site.FieldCipher.PREFIX))
        self.assertNotIn("cryptouser@example.org", row["email"])
        self.assertEqual(row["email_hash"], self.registry.cipher.lookup("cryptouser@example.org"))
        self.assertTrue(row["terms_accepted_at"])
        for entry in logs:
            for field in (entry["actor"], entry["target"], entry["detail"]):
                self.assertNotIn("cryptouser@example.org", field or "")

        status, payload = self.json_request(
            "POST",
            "/api/login",
            {"username": "cryptouser@example.org", "password": "secret-password-1"},
        )
        self.assertEqual(status, 200, payload)
        self.assertEqual(payload["user"]["email"], "cryptouser@example.org")

        status, payload = self.json_request(
            "POST",
            "/api/register",
            {
                "username": "cryptouser2",
                "email": "cryptouser@example.org",
                "password": "secret-password-1",
                "language": "en",
                "accept_terms": True,
            },
        )
        self.assertEqual(status, 409, payload)

        _, admin_payload = self.json_request(
            "POST",
            "/api/login",
            {"username": "admin", "password": "admin-password-123"},
        )
        status, overview = self.json_request(
            "GET",
            "/api/admin/overview",
            headers={"Authorization": f"Bearer {admin_payload['token']}"},
        )
        self.assertEqual(status, 200, overview)
        target = next(u for u in overview["users"] if u["username"] == "cryptouser")
        self.assertEqual(target["email"], "cryptouser@example.org")

    def test_legacy_plaintext_email_is_migrated_and_decrypted(self) -> None:
        # Simulate a row written before encryption was introduced.
        self.register_and_login("legacyuser", "legacy@example.org")
        with self.registry.connect() as conn:
            conn.execute(
                "UPDATE users SET email = ?, email_hash = NULL WHERE username = ?",
                ("legacy@example.org", "legacyuser"),
            )
        migrated = site.Registry(self.registry.config)
        with migrated.connect() as conn:
            row = conn.execute(
                "SELECT email, email_hash FROM users WHERE username = ?", ("legacyuser",)
            ).fetchone()
        self.assertTrue(row["email"].startswith(site.FieldCipher.PREFIX))
        self.assertEqual(migrated.cipher.decrypt(row["email"]), "legacy@example.org")
        self.assertEqual(row["email_hash"], migrated.cipher.lookup("legacy@example.org"))
        status, payload = self.json_request(
            "POST",
            "/api/login",
            {"username": "legacy@example.org", "password": "secret-password-1"},
        )
        self.assertEqual(status, 200, payload)


class BasePathTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.tmp = tempfile.TemporaryDirectory()
        root = Path(cls.tmp.name)
        config = site.SiteConfig(
            data_dir=root,
            db_path=root / "registry.sqlite3",
            storage_dir=root / "storage",
            public_url="https://luna.paganlinux.eu",
            dev=True,
            base_path="/plugins",
        )
        cls.registry = site.Registry(config)
        cls.server = site.LunaServer(("127.0.0.1", 0), cls.registry)
        cls.base = f"http://127.0.0.1:{cls.server.server_address[1]}"
        threading.Thread(target=cls.server.serve_forever, daemon=True).start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.shutdown()
        cls.server.server_close()
        cls.tmp.cleanup()

    def test_routes_and_links_use_base_path(self) -> None:
        req = urllib.request.Request(self.base + "/plugins/")
        with urllib.request.urlopen(req, timeout=10) as response:
            html = response.read().decode("utf-8")
        self.assertIn('href="/plugins/register', html)
        self.assertIn('href="/plugins/login', html)

        req = urllib.request.Request(self.base + "/plugins/api/v1/plugins.json")
        with urllib.request.urlopen(req, timeout=10) as response:
            payload = json.loads(response.read().decode("utf-8"))
        self.assertEqual(payload["plugins"], [])

        with self.assertRaises(urllib.error.HTTPError) as ctx:
            urllib.request.urlopen(urllib.request.Request(self.base + "/api/v1/plugins.json"), timeout=10)
        self.assertEqual(ctx.exception.code, 404)

    def test_verification_and_download_urls_include_base_path(self) -> None:
        user = self.registry.register("baseuser", "base@example.org", "secret-password-1", "pl")
        self.assertTrue(user["verify_url"].startswith("https://luna.paganlinux.eu/plugins/verify?token="))


if __name__ == "__main__":
    unittest.main()
