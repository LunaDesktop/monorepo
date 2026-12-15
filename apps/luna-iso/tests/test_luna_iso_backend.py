"""Testy walidacji planu i bezpiecznego rozpakowywania w luna-iso-backend."""

import importlib.machinery
import importlib.util
import io
import json
import os
import sqlite3
import tarfile
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BACKEND = os.path.join(ROOT, "data", "luna-iso-backend")

_loader = importlib.machinery.SourceFileLoader("luna_iso_backend", BACKEND)
_spec = importlib.util.spec_from_loader(_loader.name, _loader)
backend = importlib.util.module_from_spec(_spec)
_loader.exec_module(backend)


def base_plan(output):
    return {
        "identity": {
            "name": "PaganOS Luna",
            "id": "luna",
            "version": "1.0",
            "version_id": "1.0",
            "pretty_name": "PaganOS Luna 1.0",
            "homepage": "https://paganlinux.eu",
            "logo": "paganlinux",
            "hostname": "luna-live",
            "locale": "pl_PL.UTF-8",
            "timezone": "Europe/Warsaw",
            "keyboard_layout": "pl",
            "keyboard_variant": "",
            "keyboard_model": "pc105",
            "live_user": "luna",
            "live_full_name": "Luna Live",
            "live_sudo": True,
        },
        "base_source": "/",
        "repositories": [
            {
                "id": "pagan",
                "name": "PaganOS",
                "url": "https://repo.paganlinux.eu/stable",
                "fingerprint": "A" * 40,
                "builtin": True,
                "include_in_system": True,
            }
        ],
        "packages": ["bash"],
        "style": {
            "clone_current": True,
            "theme_id": "",
            "wallpaper": "",
            "logo_path": "",
            "accent": "purple",
        },
        "build": {
            "output": output,
            "volume_label": "LUNA_LIVE",
            "work_dir": "/var/tmp/luna-iso",
            "compression": "zstd",
            "run_hooks": False,
            "keep_workdir": False,
            "allow_unsigned_repos": False,
            "keep_existing_users": False,
            "installer_bin": "",
            "installer_backend": "",
        },
    }


class PlanValidationTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.plan = base_plan(os.path.join(self.temp.name, "out.iso"))

    def assertFailure(self, needle=None):
        with self.assertRaises(backend.Failure) as context:
            backend.validate_plan(self.plan)
        if needle:
            self.assertIn(needle, str(context.exception))

    def test_valid_plan(self):
        self.assertEqual(backend.validate_plan(self.plan), "/var/tmp/luna-iso")

    def test_rejects_shell_metacharacters_in_live_user(self):
        self.plan["identity"]["live_user"] = "x; id"
        self.assertFailure("live_user")

    def test_rejects_control_characters_in_full_name(self):
        self.plan["identity"]["live_full_name"] = "Luna\nroot"
        self.assertFailure("live_full_name")

    def test_rejects_newline_in_hostname(self):
        self.plan["identity"]["hostname"] = "luna\nevil"
        self.assertFailure("hostname")

    def test_rejects_timezone_traversal(self):
        self.plan["identity"]["timezone"] = "../../etc/shadow"
        self.assertFailure("timezone")

    def test_rejects_work_dir_outside_tmp(self):
        self.plan["build"]["work_dir"] = "/etc"
        self.assertFailure("work_dir")

    def test_rejects_output_without_iso_suffix(self):
        self.plan["build"]["output"] = "/tmp/out.img"
        self.assertFailure("output")

    def test_rejects_unsigned_repo_without_pin(self):
        self.plan["repositories"][0]["url"] = "https://repo.example.org/stable"
        self.plan["repositories"][0]["fingerprint"] = ""
        self.assertFailure("fingerprint")

    def test_pag_trusted_fingerprint_reads_url_map(self):
        original = backend.read_json
        backend.read_json = lambda path: (
            {"https://repo.example.org/stable/": "B" * 40}
            if path.endswith("trusted.json")
            else original(path)
        )
        try:
            self.assertEqual(
                backend.pag_trusted_fingerprint("https://repo.example.org/stable"),
                "B" * 40,
            )
        finally:
            backend.read_json = original

    def test_allows_unsigned_repo_only_when_explicit(self):
        self.plan["repositories"][0]["fingerprint"] = ""
        self.plan["build"]["allow_unsigned_repos"] = True
        self.assertEqual(backend.validate_plan(self.plan), "/var/tmp/luna-iso")

    def test_rejects_http_repo(self):
        self.plan["repositories"][0]["url"] = "http://repo.example.org/stable"
        self.assertFailure("repository.url")

    def test_rejects_package_type_error(self):
        self.plan["packages"] = [123]
        self.assertFailure("packages")

    def test_rejects_critical_package_exclusion(self):
        self.plan["exclude_packages"] = ["kernel"]
        self.assertFailure("critical")

    def test_accepts_non_critical_exclusion(self):
        self.plan["exclude_packages"] = ["bash"]
        self.plan["desktop_environment"] = "xfce"
        self.assertEqual(backend.validate_plan(self.plan), "/var/tmp/luna-iso")

    def test_rejects_unknown_desktop(self):
        self.plan["desktop_environment"] = "sway"
        self.assertFailure("desktop")

    def test_reads_plan_from_stdin(self):
        payload = json.dumps(self.plan).encode("utf-8")
        original = backend.sys.stdin
        backend.sys.stdin = io.TextIOWrapper(io.BytesIO(payload))
        try:
            plan = backend.load_plan("-")
        finally:
            backend.sys.stdin = original
        self.assertEqual(plan["identity"]["id"], "luna")


class SafePathTests(unittest.TestCase):
    def test_verify_repo_index_requires_pin(self):
        with self.assertRaises(backend.Failure):
            backend.verify_repo_index(
                {"fingerprint": ""}, "https://repo.example.org/stable",
                "sig", "index", False,
            )
    def test_safe_join_rejects_traversal(self):
        with self.assertRaises(backend.Failure):
            backend.safe_join("/tmp/repo", "../../etc/x")

    def test_safe_join_accepts_nested_relative_path(self):
        self.assertEqual(backend.safe_join("/tmp/repo", "sub/pkg.pag"),
                         "/tmp/repo/sub/pkg.pag")

    def test_safe_source_path_rejects_relative(self):
        with self.assertRaises(backend.Failure):
            backend.safe_source_path("relative/file", "style.wallpaper")


class ArchiveExtractionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)

    def _tar_with(self, members):
        path = os.path.join(self.temp.name, "archive.tar")
        with tarfile.open(path, "w") as archive:
            for name, payload in members:
                info = tarfile.TarInfo(name)
                if payload is None:
                    info.type = tarfile.DIRTYPE
                    info.mode = 0o755
                    archive.addfile(info)
                else:
                    data = payload.encode() if isinstance(payload, str) else payload
                    info.size = len(data)
                    info.mode = 0o644
                    archive.addfile(info, io.BytesIO(data))
        return path

    def test_rejects_parent_traversal(self):
        archive = self._tar_with([("../evil", "x")])
        with self.assertRaises(backend.Failure):
            backend.safe_extract_tar(archive, os.path.join(self.temp.name, "dest"))

    def test_rejects_absolute_member(self):
        archive = self._tar_with([("/etc/evil", "x")])
        with self.assertRaises(backend.Failure):
            backend.safe_extract_tar(archive, os.path.join(self.temp.name, "dest"))

    def test_rejects_write_through_symlink(self):
        path = os.path.join(self.temp.name, "archive.tar")
        with tarfile.open(path, "w") as tar:
            link = tarfile.TarInfo("link")
            link.type = tarfile.SYMTYPE
            link.linkname = "/tmp"
            tar.addfile(link)
            data = tarfile.TarInfo("link/evil")
            payload = b"x"
            data.size = len(payload)
            tar.addfile(data, io.BytesIO(payload))
        with self.assertRaises(backend.Failure):
            backend.safe_extract_tar(path, os.path.join(self.temp.name, "dest"))

    def test_accepts_regular_files(self):
        archive = self._tar_with([("usr/bin/tool", "payload")])
        dest = os.path.join(self.temp.name, "dest")
        backend.safe_extract_tar(archive, dest)
        with open(os.path.join(dest, "usr/bin/tool"), "rb") as handle:
            self.assertEqual(handle.read(), b"payload")


class HookTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.work = os.path.join(self.temp.name, "work")
        self.rootfs = os.path.join(self.temp.name, "rootfs")
        os.makedirs(self.work)
        os.makedirs(self.rootfs)
        self.data_archive = os.path.join(self.temp.name, "data.tar.xz")
        with tarfile.open(self.data_archive, "w:xz"):
            pass
        self.package = os.path.join(self.temp.name, "pkg.pag")
        self.plan = {"_work": self.work, "build": {"run_hooks": True}}

    def _package_with_hook(self, hook_name):
        with tarfile.open(self.package, "w:xz") as archive:
            archive.add(self.data_archive, arcname="data.tar.xz")
            payload = b"#!/bin/sh\nexit 0\n"
            info = tarfile.TarInfo("hooks/" + hook_name)
            info.size = len(payload)
            info.mode = 0o755
            archive.addfile(info, io.BytesIO(payload))

    def test_refuses_hooks_from_unverified_repository(self):
        self._package_with_hook("post-install")
        package = {"name": "evil", "version": "1", "_verified": False}
        with self.assertRaises(backend.Failure) as context:
            backend.extract_package(self.package, self.rootfs, package, self.plan)
        self.assertIn("unverified", str(context.exception))

    def test_refuses_invalid_hook_name(self):
        self._package_with_hook("post install")
        package = {"name": "evil", "version": "1", "_verified": True}
        with self.assertRaises(backend.Failure) as context:
            backend.extract_package(self.package, self.rootfs, package, self.plan)
        self.assertIn("hook", str(context.exception))


class ExclusionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.rootfs = os.path.join(self.temp.name, "rootfs")
        os.makedirs(os.path.join(self.rootfs, "var/lib/pag"))
        os.makedirs(os.path.join(self.rootfs, "usr/bin"))
        for name in ("drop", "shared", "keep"):
            with open(os.path.join(self.rootfs, "usr/bin", name), "w") as handle:
                handle.write(name)
        db = os.path.join(self.rootfs, "var/lib/pag/files.db")
        conn = sqlite3.connect(db)
        conn.execute(
            "CREATE TABLE files (id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL, "
            "package TEXT NOT NULL, sha256 TEXT, size INTEGER, is_symlink INTEGER DEFAULT 0, "
            "symlink_target TEXT, UNIQUE(path, package))"
        )
        conn.execute(
            "CREATE TABLE file_checksums (path TEXT PRIMARY KEY, sha256 TEXT NOT NULL, "
            "installed_at TEXT)"
        )
        for package, path in [
            ("drop", "/usr/bin/drop"),
            ("drop", "/usr/bin/shared"),
            ("keep", "/usr/bin/shared"),
            ("keep", "/usr/bin/keep"),
        ]:
            conn.execute("INSERT INTO files(path, package) VALUES (?, ?)", (path, package))
        conn.commit()
        conn.close()
        with open(os.path.join(self.rootfs, "var/lib/pag/installed.json"), "w") as handle:
            json.dump({"drop": {"version": "1"}, "keep": {"version": "1"}}, handle)
        with open(os.path.join(self.rootfs, "var/lib/pag/world"), "w") as handle:
            handle.write("drop\nkeep\n")

    def test_removes_only_files_not_shared_with_kept_packages(self):
        backend.remove_packages(self.rootfs, {"exclude_packages": ["drop"]})
        self.assertFalse(os.path.exists(os.path.join(self.rootfs, "usr/bin/drop")))
        self.assertTrue(os.path.exists(os.path.join(self.rootfs, "usr/bin/shared")))
        self.assertTrue(os.path.exists(os.path.join(self.rootfs, "usr/bin/keep")))
        with open(os.path.join(self.rootfs, "var/lib/pag/installed.json")) as handle:
            installed = json.load(handle)
        self.assertNotIn("drop", installed)
        self.assertIn("keep", installed)
        with open(os.path.join(self.rootfs, "var/lib/pag/world")) as handle:
            self.assertNotIn("drop", handle.read().splitlines())
        conn = sqlite3.connect(os.path.join(self.rootfs, "var/lib/pag/files.db"))
        self.assertEqual(
            conn.execute("SELECT count(*) FROM files WHERE package = 'drop'").fetchone()[0], 0
        )
        self.assertEqual(
            conn.execute(
                "SELECT count(*) FROM files WHERE path = '/usr/bin/shared'"
            ).fetchone()[0],
            1,
        )
        conn.close()


if __name__ == "__main__":
    unittest.main()
