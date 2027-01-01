"""End to end: the files a release publishes, packed and summed by scripts/ci."""
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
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

    def run_script(self, name, *args):
        result = subprocess.run(['bash', str(ROOT / 'scripts/ci' / name), *args], cwd=ROOT,
                                text=True, capture_output=True, timeout=60)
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
