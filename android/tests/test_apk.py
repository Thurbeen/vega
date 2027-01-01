import os
import subprocess
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APK = Path(os.environ.get("VEGA_APK", ROOT / "build/outputs/apk/release/vega-release-unsigned.apk"))
TOOLS = Path(os.environ["ANDROID_HOME"], "build-tools", "37.0.0")
OURS = "Lio/github/thurbeen/vega/"
SMALL = 200_000
VERSION = os.environ.get("VEGA_RELEASE_VERSION", "0.0.0")


def tool(name, *args):
    return subprocess.run([TOOLS / name, *args], check=True, capture_output=True, text=True).stdout


class ReleasedApk(unittest.TestCase):
    def test_it_asks_for_the_network_and_what_a_notice_needs_and_nothing_else(self):
        asked = [line for line in tool("aapt2", "dump", "permissions", APK).splitlines() if "permission" in line]
        names = [
            "INTERNET", "POST_NOTIFICATIONS", "FOREGROUND_SERVICE", "FOREGROUND_SERVICE_SPECIAL_USE", "RECEIVE_BOOT_COMPLETED",
        ]
        self.assertEqual(sorted(asked), sorted(f"uses-permission: name='android.permission.{name}'" for name in names))

    def test_it_holds_no_code_but_vegas_own(self):
        with zipfile.ZipFile(APK) as apk:
            names = apk.namelist()
        self.assertFalse([name for name in names if name.endswith(".so")])
        classes = [
            line.split("'")[1]
            for line in tool("dexdump", APK).splitlines()
            if line.strip().startswith("Class descriptor")
        ]
        self.assertTrue(classes)
        self.assertEqual([name for name in classes if not name.startswith(OURS)], [])

    def test_it_is_small_and_cannot_be_debugged(self):
        self.assertLess(APK.stat().st_size, SMALL)
        self.assertNotIn("application-debuggable", tool("aapt2", "dump", "badging", APK))

    def test_it_carries_the_version_of_the_release(self):
        major, minor, patch = map(int, VERSION.split("."))
        code = major * 1_000_000 + minor * 1_000 + patch + 1
        self.assertIn(f"versionCode='{code}' versionName='{VERSION}'", tool("aapt2", "dump", "badging", APK))


if __name__ == "__main__":
    unittest.main()
