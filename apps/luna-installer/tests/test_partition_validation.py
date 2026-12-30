"""Testy walidacji partycji w luna-install-backend (bez operacji na dyskach)."""

import os
import subprocess
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BACKEND = os.path.join(ROOT, "data", "luna-install-backend")


class PartitionValidationTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.sysfs = os.path.join(self.temp.name, "sys")
        self._make_disk("lunasda", ["lunasda1", "lunasda2"])
        self._make_disk("lunasdb", ["lunasdb1"])

    def _make_disk(self, disk, partitions):
        device_dir = os.path.join(self.sysfs, "devices", "virtual", "block", disk)
        os.makedirs(device_dir)
        class_dir = os.path.join(self.sysfs, "class", "block")
        os.makedirs(class_dir, exist_ok=True)
        os.symlink(os.path.join("..", "..", "devices", "virtual", "block", disk),
                   os.path.join(class_dir, disk))
        for partition in partitions:
            part_dir = os.path.join(device_dir, partition)
            os.makedirs(part_dir)
            with open(os.path.join(part_dir, "partition"), "w", encoding="utf-8") as handle:
                handle.write("1\n")
            os.symlink(os.path.join("..", "..", "devices", "virtual", "block", disk, partition),
                       os.path.join(class_dir, partition))

    def _run(self, **overrides):
        args = {
            "--validate-plan": None,
            "--mode": "manual",
            "--disk": "/dev/lunasda",
            "--root-partition": "/dev/lunasda1",
            "--hostname": "luna-pc",
            "--username": "luna",
            "--full-name": "Luna Tester",
            "--locale": "pl_PL.UTF-8",
            "--timezone": "Europe/Warsaw",
        }
        args.update(overrides)
        command = ["/bin/sh", BACKEND]
        for key, value in args.items():
            command.append(key)
            if value is not None:
                command.append(value)
        environment = os.environ.copy()
        environment["LUNA_SYSFS_ROOT"] = self.sysfs
        return subprocess.run(command, capture_output=True, text=True, env=environment,
                              timeout=30)

    def test_matching_partition_passes(self):
        result = self._run()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("PLAN-OK", result.stdout)

    def test_rejects_partition_from_another_disk(self):
        result = self._run(**{"--root-partition": "/dev/lunasdb1"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("does not belong", result.stderr)

    def test_rejects_whole_disk_as_partition(self):
        result = self._run(**{"--root-partition": "/dev/lunasda"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not a partition", result.stderr)

    def test_rejects_duplicate_partition_roles(self):
        result = self._run(**{"--swap-partition": "/dev/lunasda1"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("distinct devices", result.stderr)

    def test_rejects_newline_in_full_name(self):
        result = self._run(**{"--full-name": "Luna\nroot"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("invalid full name", result.stderr)

    def test_rejects_colon_in_full_name(self):
        result = self._run(**{"--full-name": "Luna:root"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("invalid full name", result.stderr)

    def test_rejects_too_long_full_name(self):
        result = self._run(**{"--full-name": "L" * 65})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("too long", result.stderr)

    def test_accepts_automatic_swap_size(self):
        result = self._run(**{"--swap": "auto"})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("PLAN-OK", result.stdout)

    def test_rejects_unknown_swap_size(self):
        result = self._run(**{"--swap": "3"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("unsupported swap size", result.stderr)

    def test_accepts_desktop_and_packages(self):
        result = self._run(**{
            "--desktop": "xfce",
            "--packages": "xfce4,lightdm,libreoffice",
        })
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("PLAN-OK", result.stdout)

    def test_rejects_unknown_desktop(self):
        for desktop in ["kde", "pagande"]:
            result = self._run(**{"--desktop": desktop})
            self.assertNotEqual(result.returncode, 0, desktop)
            self.assertIn("unsupported desktop environment", result.stderr)

    def test_rejects_invalid_package_list(self):
        for value in ["libreoffice;rm", "office,,git", "-evil", "a..b"]:
            result = self._run(**{"--packages": value})
            self.assertNotEqual(result.returncode, 0, value)
            self.assertIn("invalid package", result.stderr)


if __name__ == "__main__":
    unittest.main()
