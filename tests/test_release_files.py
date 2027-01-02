"""End to end: the files a release publishes, packed and summed by scripts/ci."""
import os
import plistlib
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GH = """#!/bin/sh
case "$2" in
upload) cp "$4" "$RELEASE/" ;;
download) cp "$RELEASE/$5" "$7" ;;
view) cat "$RELEASE/body" ;;
edit) cp "$5" "$RELEASE/body" ;;
esac
"""
TARGET = 'x86_64-unknown-linux-musl'


class ReleaseFiles(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix='vega-test-release-files-', dir=ROOT))
        self.addCleanup(shutil.rmtree, self.tmp)
        built = self.tmp / 'built'
        built.mkdir()
        (built / 'vega').write_text('binary')
        self.dist = self.tmp / 'dist'
        self.run_script('pack.sh', 'v0.1.0', TARGET, str(built), str(self.dist))
        self.run_script('checksums.sh', 'v0.1.0', str(self.dist))

    def run_script(self, name, *args, env=None):
        result = subprocess.run(['bash', str(ROOT / 'scripts/ci' / name), *args], cwd=ROOT,
                                text=True, capture_output=True, timeout=60, env={**os.environ, **(env or {})})
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result.stdout

    def test_the_checksum_file_is_named_like_the_archives(self):
        self.assertEqual(sorted(p.name for p in self.dist.iterdir()),
                         ['vega-v0.1.0-sha256sums.txt', f'vega-v0.1.0-{TARGET}.tar.gz'])

    def test_the_checksum_file_checks_the_archive(self):
        result = subprocess.run(['sha256sum', '-c', 'vega-v0.1.0-sha256sums.txt'], cwd=self.dist,
                                text=True, capture_output=True, timeout=60)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(result.stdout, f'vega-v0.1.0-{TARGET}.tar.gz: OK\n')

    def test_the_downloads_for_windows_and_android_are_in_the_checksum_file(self):
        (self.dist / 'vega-v0.1.0-sha256sums.txt').unlink()
        (self.dist / 'VEGA.exe').write_text('window')
        (self.dist / 'VEGA.apk').write_text('app')
        summed = self.run_script('checksums.sh', 'v0.1.0', str(self.dist))
        self.assertEqual([line.split()[1] for line in summed.splitlines()],
                         [f'vega-v0.1.0-{TARGET}.tar.gz', 'VEGA.exe', 'VEGA.apk'])

    def test_the_archive_installs_vega_without_a_checkout(self):
        folder = self.tmp / 'unpacked'
        folder.mkdir()
        subprocess.run(['tar', '-xzf', str(self.dist / f'vega-v0.1.0-{TARGET}.tar.gz'), '-C',
                        str(folder), '--strip-components=1'], check=True, timeout=60)
        packed = {str(p.relative_to(folder)) for p in folder.rglob('*') if p.is_file() or p.is_symlink()}
        tracked = subprocess.run(['git', 'ls-files', 'workspace', 'tasks'], cwd=ROOT, text=True,
                                 capture_output=True, check=True, timeout=60).stdout.split()
        self.assertEqual(packed, {'vega', 'LICENSE', 'vega.toml', 'install.sh', 'install.ps1',
                                  'crates/vega/harness/vega.toml', 'release.sums', *tracked})
        listed = subprocess.run(['sha256sum', '--strict', '-c', 'release.sums'], cwd=folder, text=True,
                                capture_output=True, timeout=60)
        self.assertEqual(listed.returncode, 0, listed.stdout + listed.stderr)
        self.assertEqual({line.removeprefix('./').removesuffix(': OK') for line in listed.stdout.splitlines()},
                         packed - {'release.sums'})
        self.assertTrue(os.access(folder / 'install.sh', os.X_OK))

    def test_the_window_for_macos_is_an_app_in_its_archive(self):
        target = 'aarch64-apple-darwin'
        built = self.tmp / 'built'
        (built / 'vega').write_text('#!/bin/sh\necho "vega 0.1.0"\n')
        (built / 'vega').chmod(0o755)
        (built / 'vega-window').write_text('window')
        tools = self.tmp / 'tools'
        tools.mkdir()
        for name, script in (('sips', 'for last; do :; done; echo icon >"$last"'), ('codesign', ':')):
            if not shutil.which(name):
                (tools / name).write_text(f'#!/bin/sh\n{script}\n')
                (tools / name).chmod(0o755)
        on_a_mac = {'PATH': f'{os.environ["PATH"]}:{tools}'}
        self.run_script('app-for-macos.sh', 'v0.1.0', str(built / 'vega-window'), str(built), env=on_a_mac)
        with (built / 'VEGA.app/Contents/Info.plist').open('rb') as file:
            app = plistlib.load(file)
        self.assertEqual((app['CFBundleShortVersionString'], app['CFBundleExecutable']), ('0.1.0', 'vega-window'))
        dist = self.tmp / 'dist-macos'
        self.run_script('pack.sh', 'v0.1.0', target, str(built), str(dist))
        self.run_script('check-archive.sh', 'v0.1.0', target, str(dist), env=on_a_mac)
        shutil.rmtree(built / 'VEGA.app')
        self.run_script('pack.sh', 'v0.1.0', target, str(built), str(dist))
        without = subprocess.run(['bash', str(ROOT / 'scripts/ci/check-archive.sh'), 'v0.1.0', target, str(dist)],
                                 cwd=ROOT, text=True, capture_output=True, timeout=60)
        self.assertNotEqual(without.returncode, 0, 'an archive for macOS has the window')

    def test_the_files_for_macos_come_later_and_the_release_says_so_until_then(self):
        missing = (ROOT / 'scripts/ci/macos-files-missing.md').read_text()
        release, tools = self.tmp / 'release', self.tmp / 'tools'
        for folder in (release, tools):
            folder.mkdir()
        sums = 'vega-v0.1.0-sha256sums.txt'
        shutil.copy(self.dist / sums, release)
        (release / 'body').write_text(f"{missing}\n## What's Changed\n* a change\n")
        (tools / 'gh').write_text(GH)
        (tools / 'gh').chmod(0o755)
        archive = 'vega-v0.1.0-aarch64-apple-darwin.tar.gz'
        built = self.tmp / 'macos'
        built.mkdir()
        (built / archive).write_text('packed on a Mac')
        before = (release / sums).read_text()
        for _ in ('once', 'again after a failure'):
            self.run_script('add-macos-to-release.sh', 'v0.1.0', str(built),
                            env={'PATH': f'{tools}:{os.environ["PATH"]}', 'RELEASE': str(release)})
            listed = (release / sums).read_text()
            self.assertTrue(listed.startswith(before))
            self.assertEqual([line.split()[1] for line in listed.splitlines()],
                             [f'vega-v0.1.0-{TARGET}.tar.gz', archive])
            self.assertTrue((release / archive).is_file())
            self.assertEqual((release / 'body').read_text().strip(), "## What's Changed\n* a change")

    def test_the_packed_vega_must_say_the_version_of_its_archive(self):
        for says, passes in (('0.1.0', True), ('0.0.0-dev', False)):
            built = self.tmp / f'built-{says}'
            built.mkdir()
            (built / 'vega').write_text(f'#!/bin/sh\necho "vega {says}"\n')
            (built / 'vega').chmod(0o755)
            dist = self.tmp / f'dist-{says}'
            self.run_script('pack.sh', 'v0.1.0', TARGET, str(built), str(dist))
            checked = subprocess.run(['bash', str(ROOT / 'scripts/ci/check-archive.sh'), 'v0.1.0', TARGET, str(dist)],
                                     cwd=ROOT, text=True, capture_output=True, timeout=60)
            self.assertEqual(checked.returncode == 0, passes, checked.stdout + checked.stderr)
            if not passes:
                self.assertIn('the packed vega says "vega 0.0.0-dev", not "vega 0.1.0"', checked.stderr)

    def test_a_version_without_v_gives_the_same_name(self):
        (self.dist / 'vega-v0.1.0-sha256sums.txt').unlink()
        self.run_script('checksums.sh', '0.1.0', str(self.dist))
        self.assertTrue((self.dist / 'vega-v0.1.0-sha256sums.txt').exists())


if __name__ == '__main__':
    unittest.main()
