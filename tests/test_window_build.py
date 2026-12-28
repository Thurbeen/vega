"""End to end: building the window names what is missing before it builds anything."""
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


@unittest.skipUnless(shutil.which('dirname') and shutil.which('sh'), 'needs a POSIX shell')
class WindowBuild(unittest.TestCase):
    def build(self, **programs):
        path = Path(tempfile.mkdtemp(prefix='vega-test-window-build-', dir=ROOT))
        self.addCleanup(shutil.rmtree, path)
        (path / 'dirname').symlink_to(shutil.which('dirname'))
        for name, body in programs.items():
            program = path / name.replace('_', '-')
            program.write_text(f'#!{shutil.which("sh")}\n{body}\n')
            program.chmod(0o755)
        return subprocess.run([shutil.which('sh'), str(ROOT / 'window/build.sh')], env={'PATH': str(path)},
                              text=True, capture_output=True, timeout=60)

    def test_a_bare_debian_or_ubuntu_is_told_every_package_in_one_line(self):
        result = self.build(apt_get='', cargo='echo built')
        self.assertEqual((result.returncode, result.stdout), (1, ''))
        packages = 'build-essential pkg-config libwebkit2gtk-4.1-dev'
        self.assertEqual(result.stderr, 'Nothing was built. Missing: build-essential, pkg-config, libwebkit2gtk-4.1-dev. '
                                        f'Run: sudo apt-get install {packages}\n')

    def test_only_what_is_missing_is_named(self):
        result = self.build(pacman='', cc='', pkg_config='exit 1', cargo='echo built')
        self.assertEqual((result.returncode, result.stdout), (1, ''))
        self.assertEqual(result.stderr, 'Nothing was built. Missing: webkit2gtk-4.1. '
                                        'Run: sudo pacman -S webkit2gtk-4.1\n')

    def test_packages_and_rust_are_named_together(self):
        result = self.build(cc='')
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stderr, 'Nothing was built. Missing: Rust, from https://rustup.rs. '
                                        'Missing: pkg-config, webkit2gtk-4.1 with its development files. '
                                        'Install them with your package manager.\n')

    def test_rust_is_named_when_it_is_missing(self):
        result = self.build(apt_get='', cc='', pkg_config='')
        self.assertEqual(result.returncode, 1)
        self.assertIn('Nothing was built. Missing: Rust, from https://rustup.rs', result.stderr)

    def test_it_builds_when_nothing_is_missing(self):
        result = self.build(apt_get='', cc='', pkg_config='', cargo='echo "$@"')
        self.assertEqual((result.returncode, result.stdout), (0, 'build --release --locked\n'))


if __name__ == '__main__':
    unittest.main()
