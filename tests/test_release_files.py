"""End to end: the files a release publishes, packed and summed by scripts/ci."""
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

    def test_a_version_without_v_gives_the_same_name(self):
        (self.dist / 'vega-v0.1.0-sha256sums.txt').unlink()
        self.run_script('checksums.sh', '0.1.0', str(self.dist))
        self.assertTrue((self.dist / 'vega-v0.1.0-sha256sums.txt').exists())


if __name__ == '__main__':
    unittest.main()
