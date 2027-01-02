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
FEED = '<feed>{}</feed>'
ENTRY = '<entry><link href="https://github.com/Thurbeen/vega/releases/tag/{}"/></entry>'
OPEN = """#!/bin/sh
[ ! -f "$HOME/no-screen" ] || exit 1
echo "$*" >>"$HOME/opened"
"""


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
        self.released = []
        self.release('v0.2.0')
        server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), partial(Quiet, directory=self.site))
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.url = f'http://127.0.0.1:{server.server_port}'

    def release(self, version, targets=('x86_64-unknown-linux-musl', 'aarch64-unknown-linux-musl',
                                        'aarch64-apple-darwin')):
        files = self.site / 'releases/download' / version
        files.mkdir(parents=True)
        self.released.insert(0, version)
        (self.site.joinpath('releases.atom')).write_text(FEED.format(''.join(map(ENTRY.format, self.released))))
        sums = ''
        for target in targets:
            name = f'vega-{version}-{target}'
            app = (('VEGA.app/Contents/MacOS/vega-window', f'window of {version}'),) if 'apple' in target else ()
            with tarfile.open(files / f'{name}.tar.gz', 'w:gz') as archive:
                for path, text in (('vega', PROGRAM.format(version[1:])), ('vega.toml', 'program = "vega"'),
                                   ('workspace/AGENTS.md', f'rules of {version}'), *app):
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
                                       '.local/share/vega/vega.toml',
                                       '.local/share/vega/workspace/AGENTS.md', 'vega-ran'])

    def test_the_window_on_windows_installs_with_the_same_script(self):
        script = (ROOT / 'get.sh').read_text()
        opened = subprocess.run(['sh', '-c', script, 'sh', '--task', 'vega'], text=True, capture_output=True,
                                timeout=60, cwd=self.home, stdin=subprocess.DEVNULL,
                                env={'HOME': str(self.home), 'PATH': os.environ['PATH'],
                                     'VEGA_FOR_WINDOW': '1', 'VEGA_RELEASES': f'{self.url}/releases'})
        self.assertEqual(opened.returncode, 0, opened.stderr)
        self.assertEqual(self.ran(), ['start --for-window --task vega'])

    def test_a_window_closed_during_the_download_leaves_nothing_half_done(self):
        ear, mouth = os.pipe()
        os.close(ear)
        with os.fdopen(mouth, 'wb') as nobody_listens:
            subprocess.run(['sh', '-c', (ROOT / 'get.sh').read_text(), 'sh'], stdout=nobody_listens,
                           stderr=nobody_listens, stdin=subprocess.DEVNULL, timeout=60, cwd=self.home,
                           env={'HOME': str(self.home), 'PATH': os.environ['PATH'],
                                'VEGA_RELEASES': f'{self.url}/releases'})
        self.assertEqual(self.ran(), [])
        self.assertEqual(list((self.home / '.local/share').iterdir()), [])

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

    def git(self, folder, *args):
        return subprocess.run(['git', '-C', folder, '-c', 'user.name=a', '-c', 'user.email=a@example.test', *args],
                              check=True, text=True, capture_output=True,
                              env={'HOME': str(self.home), 'PATH': os.environ['PATH']}).stdout

    def release_unpacked_over_a_clone(self):
        folder, _ = self.two_vegas_and_another()
        rules = folder / 'workspace/AGENTS.md'
        self.git(folder, 'init', '-q')
        released = rules.read_text()
        rules.write_text('rules when it was cloned')
        self.git(folder, 'add', 'workspace/AGENTS.md')
        self.git(folder, 'commit', '-qm', 'cloned')
        rules.write_text(released)
        self.release('v0.3.0')
        return folder, rules

    def test_a_release_unpacked_over_a_clone_is_updated(self):
        folder, rules = self.release_unpacked_over_a_clone()
        commit = self.git(folder, 'rev-parse', 'HEAD')
        pasted = self.paste('--task', 'vega-next')
        self.assertEqual(pasted.returncode, 0, pasted.stderr)
        self.assertEqual(rules.read_text(), 'rules of v0.3.0')
        self.assertEqual((folder / 'workspace/CUSTOM.md').read_text(), 'mine')
        self.assertEqual(self.git(folder, 'rev-parse', 'HEAD'), commit)
        self.assertEqual(self.restarts(), ['vega-next'])
        self.assertEqual(self.ran()[-1], 'start --task vega-next')

    def kept(self, folder):
        return {str(path.relative_to(place)): path for place in folder.parent.glob('vega-next.kept.*')
                for path in place.rglob('*') if not path.is_dir()}

    def test_what_you_changed_is_kept_beside_the_folder_and_named(self):
        folder, rules = self.release_unpacked_over_a_clone()
        rules.write_text('my own rules')
        self.git(folder, 'update-index', '--assume-unchanged', 'workspace/AGENTS.md')
        (folder / 'vega.toml').write_text('my own profile')
        rules.chmod(0o444)
        pasted = self.paste()
        self.assertEqual(pasted.returncode, 0, pasted.stderr)
        self.assertEqual(rules.read_text(), 'rules of v0.3.0')
        kept = self.kept(folder)
        self.assertEqual({name: path.read_text() for name, path in kept.items()},
                         {'workspace/AGENTS.md': 'my own rules', 'vega.toml': 'my own profile'})
        for path in kept.values():
            self.assertIn(str(path), pasted.stderr)
        self.release('v0.4.0')
        self.assertEqual(self.paste().returncode, 0)
        self.assertEqual(self.kept(folder), kept)

    def test_a_link_of_yours_is_kept_and_what_it_points_at_stays(self):
        folder, rules = self.release_unpacked_over_a_clone()
        own = self.home / 'own-rules.md'
        own.write_text('my own rules')
        rules.unlink()
        rules.symlink_to(own)
        pasted = self.paste()
        self.assertEqual(pasted.returncode, 0, pasted.stderr)
        self.assertEqual(own.read_text(), 'my own rules')
        self.assertFalse(rules.is_symlink())
        self.assertEqual(rules.read_text(), 'rules of v0.3.0')
        self.assertEqual(self.kept(folder)['workspace/AGENTS.md'].readlink(), own)

    def test_an_update_needs_no_tool_that_a_small_system_lacks(self):
        folder, _ = self.release_unpacked_over_a_clone()
        without = self.home / '.local/bin/cmp'
        without.write_text('#!/bin/sh\nexit 127\n')
        without.chmod(0o755)
        self.assertEqual(self.paste().returncode, 0)
        self.assertEqual(self.kept(folder), {})

    def test_a_folder_that_is_a_link_stops_the_line_before_it_changes_anything(self):
        folder, rules = self.release_unpacked_over_a_clone()
        own = self.home / 'own-workspace'
        (folder / 'workspace').rename(own)
        (folder / 'workspace').symlink_to(own)
        before = self.left()
        pasted = self.paste()
        self.assertNotEqual(pasted.returncode, 0)
        self.assertIn(f'{folder}/workspace is a link', pasted.stderr)
        self.assertEqual(self.left(), before)
        self.assertEqual(rules.read_text(), 'rules of v0.2.0')

    def test_a_program_from_a_checkout_is_left_alone(self):
        folder, rules = self.release_unpacked_over_a_clone()
        (folder / 'vega.toml').unlink()
        before = self.left()
        pasted = self.paste()
        self.assertNotEqual(pasted.returncode, 0)
        self.assertIn(f'{folder} is a git checkout', pasted.stderr)
        self.assertEqual(self.left(), before)
        self.assertEqual(rules.read_text(), 'rules of v0.2.0')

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

    def machine(self, system, processor, **more):
        tools = self.tmp / f'{system}-{processor}'
        tools.mkdir(exist_ok=True)
        uname = f'#!/bin/sh\n[ "$1" = -s ] && echo {system} || echo {processor}\n'
        for name, script in {'uname': uname, 'open': OPEN, 'sysctl': '#!/bin/sh\nexit 1\n',
                             'sw_vers': '#!/bin/sh\necho 26.0.1\n', **more}.items():
            (tools / name).write_text(script)
            (tools / name).chmod(0o755)
        return f'{tools}:{os.environ["PATH"]}'

    def opened(self):
        log = self.home / 'opened'
        return log.read_text().splitlines() if log.exists() else []

    def test_a_system_or_a_processor_without_a_release_is_told_so(self):
        for system, processor, word in (('FreeBSD', 'amd64', 'macOS'), ('Darwin', 'x86_64', 'Intel'),
                                        ('Linux', 'riscv64', 'riscv64')):
            pasted = self.paste(path=self.machine(system, processor))
            self.assertNotEqual(pasted.returncode, 0)
            self.assertIn(word, pasted.stderr)
            self.assertEqual(self.left(), [])

    def test_a_mac_before_macos_26_is_told_so(self):
        pasted = self.paste(path=self.machine('Darwin', 'arm64', sw_vers='#!/bin/sh\necho 15.7.3\n'))
        self.assertNotEqual(pasted.returncode, 0)
        self.assertIn('needs macOS 26 or newer, and this Mac has macOS 15.7.3', pasted.stderr)
        self.assertEqual(self.left(), [])

    def test_on_a_mac_the_window_opens(self):
        mac = self.machine('Darwin', 'arm64')
        pasted = self.paste(path=mac)
        self.assertEqual(pasted.returncode, 0, pasted.stderr)
        app = self.home / '.local/share/vega/VEGA.app'
        self.assertEqual(self.opened(), [str(app)])
        self.assertEqual(self.ran(), [], 'the window starts VEGA')
        self.paste('--task', 'vega-next', path=mac)
        self.assertEqual(self.opened()[-1], f'-n {app} --args --task vega-next')

    def test_a_terminal_that_is_translated_for_intel_still_gets_the_release(self):
        mac = self.machine('Darwin', 'x86_64', sysctl='#!/bin/sh\necho 1\n')
        self.assertEqual(self.paste(path=mac).returncode, 0)
        self.assertEqual(len(self.opened()), 1)

    def test_on_a_mac_without_a_screen_vega_says_its_address(self):
        (self.home / 'no-screen').write_text('')
        pasted = self.paste(path=self.machine('Darwin', 'arm64'))
        self.assertEqual(pasted.returncode, 0, pasted.stderr)
        self.assertEqual(self.ran(), ['start'])

    def test_an_update_on_a_mac_puts_a_new_window_in_the_place_of_the_old_one(self):
        mac = self.machine('Darwin', 'arm64')
        self.paste(path=mac)
        window = self.home / '.local/share/vega/VEGA.app/Contents/MacOS/vega-window'
        before = window.stat().st_ino
        with window.open() as running:
            self.release('v0.3.0')
            pasted = self.paste(path=mac)
            self.assertEqual(pasted.returncode, 0, pasted.stderr)
            self.assertEqual(running.read(), 'window of v0.2.0', 'a window that is open keeps its file')
        self.assertEqual(window.read_text(), 'window of v0.3.0')
        self.assertNotEqual(window.stat().st_ino, before)

    def test_a_release_whose_files_for_this_system_are_still_missing_is_passed_over(self):
        self.paste()
        self.release('v0.3.0', targets=())
        pasted = self.paste()
        self.assertEqual(pasted.returncode, 0, pasted.stderr)
        self.assertNotIn('Downloading', pasted.stderr)
        shutil.rmtree(self.home / '.local')
        self.assertEqual(self.paste().returncode, 0)
        self.assertEqual((self.home / '.local/share/vega/workspace/AGENTS.md').read_text(), 'rules of v0.2.0')


if __name__ == '__main__':
    unittest.main()
