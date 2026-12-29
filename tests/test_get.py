"""End to end: the one pasted line, against a release page served here."""
import http.server
import json
import os
import shutil
import subprocess
import tarfile
import tempfile
import threading
import unittest
from functools import partial
from hashlib import sha256
from io import BytesIO
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PROGRAM = """#!/bin/sh
[ "$1" = version ] && echo "vega {}" && exit
echo "$*" >>"$HOME/vega-ran"
cat "$HOME/.config/vega/tasks/vega-next/window-url" 2>/dev/null
echo "it opens"
"""
FLEET = """#!/bin/sh
echo "$*" >>"$HOME/fleet-ran"
case $1 in
list) [ ! -f "$HOME/no-list" ] && cat "$HOME/tasks.json" ;;
restart)
	[ ! -f "$HOME/no-restart" ] || exit 1
	(sleep 1; echo "new $2 $$" >"$HOME/.config/vega/tasks/$2/window-url") >/dev/null 2>&1 &
	;;
esac
"""
FEED = '<feed><entry><link href="https://github.com/Thurbeen/vega/releases/tag/{}"/></entry>' \
       '<entry><link href="https://github.com/Thurbeen/vega/releases/tag/v0.0.1"/></entry></feed>'


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


class OneLine(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix='vega-test-get-')
        self.addCleanup(folder.cleanup)
        self.tmp = Path(folder.name)
        self.home = self.tmp / 'home'
        self.home.mkdir()
        self.site = self.tmp / 'site'
        self.release('v0.2.0')
        server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), partial(Quiet, directory=self.site))
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.url = f'http://127.0.0.1:{server.server_port}'

    def release(self, version):
        files = self.site / 'releases/download' / version
        files.mkdir(parents=True)
        (self.site.joinpath('releases.atom')).write_text(FEED.format(version))
        sums = ''
        for arch in ('x86_64', 'aarch64'):
            name = f'vega-{version}-{arch}-unknown-linux-musl'
            with tarfile.open(files / f'{name}.tar.gz', 'w:gz') as archive:
                for path, text in (('vega', PROGRAM.format(version[1:])),
                                   ('workspace/AGENTS.md', f'rules of {version}')):
                    entry = tarfile.TarInfo(f'{name}/{path}')
                    entry.size, entry.mode = len(text), 0o755
                    archive.addfile(entry, BytesIO(text.encode()))
            packed = (files / f'{name}.tar.gz').read_bytes()
            sums += f'{sha256(packed).hexdigest()}  {name}.tar.gz\n'
        (files / f'vega-{version}-sha256sums.txt').write_text(sums)

    def paste(self, *args, script=None, path=None):
        script = (ROOT / 'get.sh').read_text() if script is None else script
        return subprocess.run(['sh', '-s', '--', *args], input=script, text=True, capture_output=True,
                              timeout=60, cwd=self.home,
                              env={'HOME': str(self.home), 'PATH': path or os.environ['PATH'],
                                   'VEGA_RELEASES': f'{self.url}/releases'})

    def ran(self):
        log = self.home / 'vega-ran'
        return log.read_text().splitlines() if log.exists() else []

    def left(self):
        return sorted(str(p.relative_to(self.home)) for p in self.home.rglob('*') if not p.is_dir())

    def test_a_bare_home_gets_the_newest_release_and_it_opens(self):
        pasted = self.paste()
        self.assertEqual(pasted.returncode, 0, pasted.stderr)
        self.assertIn('it opens', pasted.stdout)
        self.assertEqual(self.ran(), ['start'])
        link = self.home / '.local/bin/vega'
        self.assertEqual(link.resolve(), (self.home / '.local/share/vega/vega').resolve())
        self.assertEqual(self.left(), ['.local/bin/vega', '.local/share/vega/vega',
                                       '.local/share/vega/workspace/AGENTS.md', 'vega-ran'])

    def test_pasted_again_it_only_opens(self):
        self.paste()
        pasted = self.paste()
        self.assertEqual(pasted.returncode, 0, pasted.stderr)
        self.assertNotIn('Downloading', pasted.stderr)
        self.assertEqual(self.ran(), ['start', 'start'])

    def two_vegas_and_another(self):
        self.paste('--task', 'vega-next')
        folder = self.home / '.local/share/vega-next'
        (folder / 'workspace/CUSTOM.md').write_text('mine')
        (self.home / '.local/bin/fleet').write_text(FLEET)
        (self.home / '.local/bin/fleet').chmod(0o755)
        address = self.home / '.config/vega/tasks/vega-next/window-url'
        address.parent.mkdir(parents=True)
        address.write_text('old\n')
        harnesses = self.home / '.config/fleet/harnesses'
        harnesses.mkdir(parents=True)
        (harnesses.parent / 'config.toml').write_text('')
        (harnesses / 'second.toml').write_text('name = "second"\nprogram = "vega"\n')
        here = f'file://{folder}/workspace'
        self.tasks([('vega-next', 'vega', here), ('other', 'vega', 'file:///other'), ('vega', 'claude', here)])
        return folder, here

    def tasks(self, tasks):
        (self.home / 'tasks.json').write_text(json.dumps([
            {'metadata': {'name': name}, 'spec': {'harness': harness, 'workspace': [place]},
             'status': {'session': {'key': name}}}
            for name, harness, place in tasks]))

    def restarts(self):
        log = self.home / 'fleet-ran'
        ran = log.read_text().splitlines() if log.exists() else []
        return [line.split()[1] for line in ran if line.startswith('restart')]

    def test_pasted_after_a_release_it_updates_keeps_yours_and_restarts_only_its_own(self):
        folder, _ = self.two_vegas_and_another()
        self.release('v0.10.0')
        pasted = self.paste()
        self.assertEqual(pasted.returncode, 0, pasted.stderr)
        self.assertIn('now 0.10.0', pasted.stderr)
        self.assertEqual((folder / 'workspace/CUSTOM.md').read_text(), 'mine')
        self.assertEqual((folder / 'workspace/AGENTS.md').read_text(), 'rules of v0.10.0')
        self.assertEqual(self.restarts(), ['vega-next'])
        self.assertEqual(self.ran()[-1], 'start --task vega-next')
        self.assertIn('new vega-next', pasted.stdout, 'it waits for the new VEGA')
        self.assertEqual([p.name for p in folder.parent.iterdir()], ['vega-next'])
        self.assertFalse((folder / '.restart-due').exists())

    def test_a_vega_on_a_profile_of_yours_is_restarted_too(self):
        _, here = self.two_vegas_and_another()
        self.tasks([('vega-next', 'second', here)])
        self.release('v0.3.0')
        self.paste()
        self.assertEqual(self.restarts(), ['vega-next'])
        self.assertEqual(self.ran()[-1], 'start --task vega-next')

    def test_a_restart_that_did_not_happen_is_said_and_made_up_for(self):
        for number, trouble in enumerate(('no-restart', 'no-list')):
            with self.subTest(trouble):
                if number == 0:
                    self.two_vegas_and_another()
                before = len(self.restarts())
                (self.home / trouble).write_text('')
                self.release(f'v0.{3 + number}.0')
                pasted = self.paste()
                self.assertEqual(pasted.returncode, 0, pasted.stderr)
                self.assertIn('Paste the line again later', pasted.stderr)
                self.assertTrue(self.ran()[-1].startswith('start'), 'VEGA opens all the same')
                (self.home / trouble).unlink()
                self.paste()
                made_up_for = self.restarts()[before:]
                self.assertEqual(made_up_for[-1:], ['vega-next'])
                self.assertNotIn('later', self.paste().stderr)
                self.assertEqual(self.restarts()[before:], made_up_for)

    def test_a_vega_without_a_session_has_nothing_to_restart(self):
        _, here = self.two_vegas_and_another()
        task = {'spec': {'harness': 'vega', 'workspace': [here]}, 'status': {}}
        going = {'metadata': {'name': 'going', 'deletionTimestamp': 1}, 'status': {'session': {}}}
        (self.home / 'tasks.json').write_text(json.dumps([
            task | {'metadata': {'name': 'vega-next'}}, task | going]))
        self.release('v0.3.0')
        pasted = self.paste()
        self.assertNotIn('later', pasted.stderr)
        self.assertEqual(self.restarts(), [])
        self.assertEqual(self.ran()[-1], 'start --task vega-next')

    def test_a_program_that_runs_or_is_broken_is_replaced(self):
        self.paste()
        program = self.home / '.local/share/vega/vega'
        program.unlink()
        shutil.copy(shutil.which('sleep'), program)
        with subprocess.Popen([program, '60']) as running:
            pasted = self.paste()
            running.kill()
        self.assertEqual(pasted.returncode, 0, pasted.stderr)
        self.assertIn('vega-ran', program.read_text())

    def test_a_link_to_nothing_is_no_obstacle(self):
        (self.home / '.local/bin').mkdir(parents=True)
        link = self.home / '.local/bin/vega'
        link.symlink_to(self.home / 'gone/vega')
        self.assertEqual(self.paste().returncode, 0)
        shutil.rmtree(link.parent)
        self.assertEqual(self.paste().returncode, 0)
        self.assertEqual(link.resolve(), (self.home / '.local/share/vega/vega').resolve())

    def test_a_name_that_is_none_installs_nothing(self):
        for args in (['--task', '../mine'], ['--task='], ['--other']):
            self.assertNotEqual(self.paste(*args).returncode, 0)
        self.assertEqual(self.left(), [])

    def test_an_older_release_never_replaces_a_newer_one(self):
        self.paste()
        self.release('v0.1.9')
        self.assertNotIn('Downloading', self.paste().stderr)

    def test_a_program_from_a_checkout_is_left_alone(self):
        self.paste()
        (self.home / '.local/share/vega/.git').mkdir()
        self.release('v0.3.0')
        pasted = self.paste()
        self.assertNotEqual(pasted.returncode, 0)
        self.assertIn('was not installed by this line', pasted.stderr)

    def test_a_first_vega_under_another_name_gets_a_folder_of_that_name(self):
        pasted = self.paste('--task', 'vega-next')
        self.assertEqual(pasted.returncode, 0, pasted.stderr)
        self.assertEqual(self.ran(), ['start --task vega-next'])
        self.assertTrue((self.home / '.local/share/vega-next/vega').is_file())

    def test_a_download_that_is_not_the_released_one_never_runs(self):
        for archive in self.site.rglob('*.tar.gz'):
            archive.write_bytes(archive.read_bytes() + b'x')
        pasted = self.paste()
        self.assertNotEqual(pasted.returncode, 0)
        self.assertIn('is not the file that was released', pasted.stderr)
        self.assertEqual(self.left(), [])

    def test_a_script_cut_off_on_its_way_does_nothing(self):
        script = (ROOT / 'get.sh').read_text()
        for end in (len(script) // 3, len(script) * 2 // 3, script.index(' "$@"\n}'), len(script) - 2):
            self.paste(script=script[:end])
        self.assertEqual(self.left(), [])

    def test_a_folder_that_is_there_without_a_vega_is_left_alone(self):
        theirs = self.home / '.local/share/vega/notes'
        theirs.parent.mkdir(parents=True)
        theirs.write_text('theirs')
        pasted = self.paste()
        self.assertNotEqual(pasted.returncode, 0)
        self.assertIn('.local/share/vega', pasted.stderr)
        self.assertEqual(self.left(), ['.local/share/vega/notes'])

    def test_no_connection_is_said_in_plain_words(self):
        self.site.joinpath('releases.atom').unlink()
        pasted = self.paste()
        self.assertNotEqual(pasted.returncode, 0)
        self.assertIn('could not be downloaded', pasted.stderr)
        self.assertEqual(self.left(), [])

    def test_another_system_is_told_so(self):
        tools = self.tmp / 'tools'
        tools.mkdir()
        (tools / 'uname').write_text('#!/bin/sh\necho Darwin\n')
        (tools / 'uname').chmod(0o755)
        pasted = self.paste(path=f'{tools}:{os.environ["PATH"]}')
        self.assertNotEqual(pasted.returncode, 0)
        self.assertIn('Linux', pasted.stderr)
        self.assertEqual(self.left(), [])


if __name__ == '__main__':
    unittest.main()
