"""End to end: ./install.sh puts VEGA into a sandboxed Fleet v3 and takes it out.

Every run gets its own HOME and a PATH that holds only the tools the installer
may use, so the real ~/.config/fleet is never read and the harness check sees
only the stub agents a test puts there. The Fleet store runs the fake runtime:
no agent starts.
"""
import json
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TOOLS = ['sh', 'bash', 'env', 'cat', 'grep', 'sed', 'mkdir', 'mv', 'cp', 'rm', 'dirname',
         'basename', 'tr', 'head', 'tail', 'mktemp', 'printf', 'chmod', 'cmp', 'ls']
PS_FLAGS = {'--config': '-Config', '--harness': '-Harness', '--uninstall': '-Uninstall',
            '--name': '-Name', '--workers': '-Workers', '--plans': '-Plans'}
THURSTACK = ('thurstack', 'fleet-worker')



class Sandbox:
    """A HOME, a PATH and a fake-runtime Fleet config, all under one temp dir."""

    def __init__(self, case, fleet=None, jq=True, agents=('codex',), skills='.agents/skills'):
        self.case = case
        self.dir = Path(tempfile.mkdtemp(prefix='vega-test-', dir=ROOT))
        case.addCleanup(shutil.rmtree, self.dir)
        self.home = self.dir / 'home'
        self.home.mkdir()
        self.bin = self.dir / 'bin'
        self.bin.mkdir()
        for tool in TOOLS:
            found = shutil.which(tool)
            if found:
                (self.bin / tool).symlink_to(found)
        self.script('uname', 'echo Linux')
        if case.installer == 'install.ps1':
            (self.bin / 'pwsh').symlink_to(shutil.which('pwsh'))
        if jq:
            (self.bin / 'jq').symlink_to(shutil.which('jq'))
        if fleet is None:
            (self.bin / 'fleet').symlink_to(case.fleet)
        else:
            self.script('fleet', fleet)
        for agent in agents:
            self.script(agent, 'exit 0')
        if skills:
            self.add_thurstack(skills)
        self.config = self.dir / 'conf' / 'fleet.toml'
        self.config.parent.mkdir()
        self.config.write_text('version = 1\n\n[data]\ndir = "data"\n\n'
                               '[runtime]\nkind = "fake"\ndir = "fake-host"\n')

    def add_thurstack(self, skills):
        for skill in THURSTACK:
            folder = self.home / skills / skill
            folder.mkdir(parents=True)
            (folder / 'SKILL.md').write_text(f'---\nname: {skill}\n---\n')

    def profile(self, name, launch):
        folder = self.config.parent / 'harnesses'
        folder.mkdir(exist_ok=True)
        (folder / f'{name}.toml').write_text(
            f'name = "{name}"\nprogram = "claude"\nauthority = "full"\n\n[launch]\n{launch}\n')

    def script(self, name, body):
        path = self.bin / name
        path.write_text('#!/bin/sh\n' + body + '\n')
        path.chmod(0o755)

    def env(self, **extra):
        env = {'HOME': str(self.home), 'PATH': str(self.bin), 'LANG': 'C.UTF-8'}
        env.update(extra)
        return env

    def run(self, *args, env=None, check=True):
        if self.case.installer == 'install.ps1':
            command = ['pwsh', '-NoProfile', '-NonInteractive', '-File', str(ROOT / 'install.ps1'),
                       *[PS_FLAGS.get(a, a) for a in args]]
        else:
            command = [str(ROOT / 'install.sh'), *args]
        result = subprocess.run(command, text=True, capture_output=True, timeout=120,
                                env=env or self.env(), cwd=self.dir)
        if check:
            self.case.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result

    def fleet(self, *args, config=None, check=True):
        result = subprocess.run([str(self.case.fleet), '--config', str(config or self.config), *args],
                                text=True, capture_output=True, timeout=60, env=self.env(),
                                cwd=self.dir)
        if check:
            self.case.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result.stdout

    def task(self, config=None, name='vega'):
        result = subprocess.run([str(self.case.fleet), '--config', str(config or self.config),
                                 'get', 'task', name], text=True, capture_output=True,
                                timeout=60, env=self.env(), cwd=self.dir)
        return json.loads(result.stdout) if result.returncode == 0 else None


class Install(unittest.TestCase):
    installer = 'install.sh'

    def setUp(self):
        fleet = os.environ.get('FLEET_BIN')
        self.assertTrue(fleet, 'Set FLEET_BIN to a Fleet v3 binary; integration is required')
        self.fleet = Path(fleet).resolve()
        version = json.loads(subprocess.run([str(self.fleet), 'version', '--json'], text=True,
                                            capture_output=True, check=True).stdout)
        self.assertGreaterEqual(version.get('runtimeProtocol') or 0, 2, 'FLEET_BIN is not Fleet v3')
        self.assertTrue(shutil.which('jq'), 'the installer needs jq')

    def test_install_applies_a_valid_vega_task_and_it_starts(self):
        box = Sandbox(self)
        out = box.run('--config', str(box.config), '--harness', 'codex').stdout
        vega = box.task()
        self.assertIsNotNone(vega, out)
        spec = vega['spec']
        self.assertEqual(spec['harness'], 'codex')
        self.assertEqual(spec['workspace'], [(ROOT / 'workspace').as_uri()])
        self.assertEqual(spec['env'], {'FLEET_CONFIG': str(box.config)})
        self.assertTrue(spec['dispatch'])
        self.assertIn('Mission Control', spec['brief'])
        # The fake runtime takes it to Briefed in VEGA's own workspace.
        box.fleet('reconcile')
        status = box.task()['status']
        self.assertEqual(status['phase'], 'Briefed', status)
        self.assertEqual(status['workspace']['dirs'], [str(ROOT / 'workspace')])
        # The installer says how to reach VEGA.
        self.assertIn('fleet send vega', out)
        self.assertIn('thurbox', out)

    def test_vegas_own_program_is_installed_with_its_harness_profile(self):
        box = Sandbox(self, agents=('codex', 'vega'))
        profile = box.config.parent / 'harnesses' / 'vega.toml'
        ours = (ROOT / 'crates' / 'vega' / 'harness' / 'vega.toml').read_text()
        out = box.run('--config', str(box.config), '--harness', 'vega').stdout
        spec = box.task()['spec']
        self.assertEqual(spec['harness'], 'vega', out)
        self.assertEqual(spec['env']['VEGA_WORKER_HARNESS'], 'codex', 'a worker cannot run vega')
        self.assertIn('Its workers run codex.', out)
        intake = (ROOT / 'workspace/.agents/skills/task-intake/SKILL.md').read_text()
        self.assertIn('your Task\'s `metadata.labels["vega.fleet.dev/workers-with"]`, else its\n'
                      '  `spec.env.VEGA_WORKER_HARNESS`, else its `spec.harness`', intake)
        self.assertEqual(profile.read_text(), ours)
        self.assertIn(f'Added the harness profile {profile}.', out)
        self.assertIs(spec.get('keepAlive'), True, 'an idle VEGA would be paused')
        self.assertIn('window-url', out)
        box.fleet('keep-alive', '--off', 'vega')
        again = box.run('--config', str(box.config), '--harness', 'vega').stdout
        self.assertIn('already installed', again)
        self.assertNotIn('Added the harness profile', again)
        self.assertIs(box.task()['spec'].get('keepAlive'), True)

        refused = box.run('--config', str(box.config), '--harness', 'codex', check=False)
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('another setup', refused.stderr)
        box.run('--config', str(box.config), '--uninstall')
        box.fleet('reconcile', '--max-passes', '8')
        back = box.run('--config', str(box.config), '--harness', 'codex').stdout
        self.assertEqual(box.task()['spec']['harness'], 'codex', back)
        self.assertNotIn('window-url', back)
        self.assertNotIn('keepAlive', box.task()['spec'])
        self.assertNotIn('VEGA_WORKER_HARNESS', box.task()['spec']['env'])

    def account_profiles(self, box):
        folder = box.config.parent / 'harnesses'
        folder.mkdir()
        ours = (ROOT / 'crates' / 'vega' / 'harness' / 'vega.toml').read_text()
        account = '[launch]\nenv = { CLAUDE_CONFIG_DIR = "/accounts/second" }\n'
        for name, program in (('vega-second', 'vega'), ('coder-second', 'codex')):
            text = ours.replace('name = "vega"', f'name = "{name}"')
            text = text.replace('program = "vega"', f'program = "{program}"')
            (folder / f'{name}.toml').write_text(text.replace('[launch]\n', account))

    def test_vega_and_its_workers_can_each_run_a_profile_of_another_account(self):
        box = Sandbox(self, agents=('codex', 'vega'))
        self.account_profiles(box)
        args = ('--config', str(box.config), '--harness', 'vega-second', '--workers', 'coder-second',
                '--name', 'vega-next')
        out = box.run(*args).stdout
        spec = box.task(name='vega-next')['spec']
        self.assertEqual(spec['harness'], 'vega-second')
        self.assertIs(spec.get('keepAlive'), True, 'this profile runs vega too')
        self.assertEqual(spec['env']['VEGA_WORKER_HARNESS'], 'coder-second')
        self.assertIn('Its workers run coder-second.', out)
        self.assertIn('already installed', box.run(*args).stdout)

    def test_vegas_own_program_takes_the_worker_harness_it_is_told(self):
        box = Sandbox(self, agents=('codex', 'opencode', 'vega'))
        box.run('--config', str(box.config), '--harness', 'vega', '--workers', 'opencode')
        self.assertEqual(box.task()['spec']['env']['VEGA_WORKER_HARNESS'], 'opencode')

    def test_a_worker_harness_that_cannot_work_is_refused(self):
        for workers, said in (('nope', "Fleet has no harness 'nope'"), ('opencode', 'opencode'),
                              ('vega', 'workers never run vega')):
            box = Sandbox(self, agents=('codex', 'vega'))
            result = box.run('--config', str(box.config), '--harness', 'vega', '--workers', workers,
                             check=False)
            self.assertNotEqual(result.returncode, 0, workers)
            self.assertIn(said, result.stderr)
            self.assertIsNone(box.task())

    def test_a_refused_switch_to_vegas_own_program_writes_no_profile(self):
        box = Sandbox(self, agents=('codex', 'vega'))
        box.run('--config', str(box.config), '--harness', 'codex')
        refused = box.run('--config', str(box.config), '--harness', 'vega', check=False)
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('another setup', refused.stderr)
        self.assertFalse((box.config.parent / 'harnesses').exists())
        self.assertEqual(box.task()['spec']['harness'], 'codex')

    def test_vegas_own_program_needs_a_coding_agent_for_its_workers(self):
        box = Sandbox(self, agents=('vega',))
        refused = box.run('--config', str(box.config), '--harness', 'vega', check=False)
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn("no coding agent found on PATH for VEGA's workers", refused.stderr)
        self.assertFalse((box.config.parent / 'harnesses').exists())
        self.assertIsNone(box.task())

    def test_vegas_own_program_missing_from_path_is_refused_before_anything_is_written(self):
        box = Sandbox(self)
        result = box.run('--config', str(box.config), '--harness', 'vega', check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('vega is not on PATH', result.stderr)
        self.assertIn('https://github.com/Thurbeen/vega/releases', result.stderr)
        self.assertFalse((box.config.parent / 'harnesses').exists())
        self.assertIsNone(box.task())

    def test_vegas_own_program_is_refused_on_macos_before_anything_is_written(self):
        if self.installer != 'install.sh':
            self.skipTest('PowerShell reads the system from $IsMacOS')
        box = Sandbox(self, agents=('codex', 'vega'))
        box.script('uname', 'echo Darwin')
        result = box.run('--config', str(box.config), '--harness', 'vega', check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('does not support macOS yet', result.stderr)
        self.assertFalse((box.config.parent / 'harnesses').exists())
        self.assertIsNone(box.task())
        box.run('--config', str(box.config))
        self.assertEqual(box.task()['spec']['harness'], 'codex')

    def test_a_harness_profile_that_is_not_ours_is_left_alone(self):
        box = Sandbox(self, agents=('codex', 'vega'))
        profile = box.config.parent / 'harnesses' / 'vega.toml'
        profile.parent.mkdir()
        theirs = 'name = "vega"\nprogram = "vega"\nauthority = "full"\n\n[launch]\nargs = ["run"]\n'
        profile.write_text(theirs)
        result = box.run('--config', str(box.config), '--harness', 'vega', check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("is not this checkout's crates/vega/harness/vega.toml", result.stderr)
        self.assertEqual(profile.read_text(), theirs)
        self.assertIsNone(box.task())

    def test_a_second_run_changes_nothing(self):
        box = Sandbox(self)
        box.run('--config', str(box.config), '--harness', 'codex')
        first = box.task()
        config = box.config.read_bytes()
        out = box.run('--config', str(box.config), '--harness', 'codex').stdout
        again = box.task()
        self.assertEqual(again['metadata']['uid'], first['metadata']['uid'])
        self.assertEqual(again['metadata']['generation'], first['metadata']['generation'])
        self.assertEqual(box.config.read_bytes(), config)
        self.assertIn('already installed', out)

    def test_fleet_config_selects_the_store(self):
        box = Sandbox(self)
        box.run('--harness', 'codex', env=box.env(FLEET_CONFIG=str(box.config)))
        self.assertEqual(box.task()['spec']['env'], {'FLEET_CONFIG': str(box.config)})

    def test_without_a_config_fleet_init_writes_the_native_one(self):
        box = Sandbox(self)
        box.run('--harness', 'codex')
        native = box.home / '.config' / 'fleet' / 'config.toml'
        self.assertTrue(native.is_file())
        vega = box.task(config=native)
        self.assertIsNotNone(vega)
        self.assertEqual(vega['spec']['env'], {'FLEET_CONFIG': str(native)})

    def test_the_harness_defaults_to_one_on_path(self):
        box = Sandbox(self, agents=('opencode',))
        box.run('--config', str(box.config))
        self.assertEqual(box.task()['spec']['harness'], 'opencode')

    def test_a_harness_fleet_does_not_know_is_refused(self):
        box = Sandbox(self)
        result = box.run('--config', str(box.config), '--harness', 'nope', check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('nope', result.stderr)
        self.assertIsNone(box.task())

    def test_a_harness_missing_from_path_is_refused(self):
        box = Sandbox(self, agents=())
        result = box.run('--config', str(box.config), '--harness', 'codex', check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('codex', result.stderr)
        self.assertIsNone(box.task())

    def test_fleet_v2_is_refused(self):
        v2 = json.dumps({'version': '2.23.1', 'apiVersions': ['fleet/v1alpha1'], 'configVersion': 1})
        box = Sandbox(self, fleet=f"[ \"$1\" = version ] && echo '{v2}' && exit 0\nexit 1")
        result = box.run('--config', str(box.config), '--harness', 'codex', check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('Fleet v3', result.stderr)

    def test_missing_jq_is_reported(self):
        box = Sandbox(self, jq=False)
        result = box.run('--config', str(box.config), '--harness', 'codex', check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('jq', result.stderr)

    def test_forge_hosts_are_added_for_the_forge_clis_on_path(self):
        box = Sandbox(self, agents=('codex', 'gh'))
        out = box.run('--config', str(box.config), '--harness', 'codex').stdout
        self.assertIn('"github.com" = { kind = "github", cli = "gh" }', box.config.read_text())
        self.assertIn('github.com', out)
        # A worker can now declare the change it opens.
        box.fleet('reconcile')
        box.fleet('declare', 'vega', '--change-request', 'https://github.com/o/r/pull/1')

    def test_configured_forge_hosts_are_left_alone(self):
        box = Sandbox(self, agents=('codex', 'gh'))
        with box.config.open('a') as f:
            f.write('\n[forge.hosts]\n"gitlab.com" = { kind = "gitlab", cli = "glab" }\n')
        before = box.config.read_bytes()
        box.run('--config', str(box.config), '--harness', 'codex')
        self.assertEqual(box.config.read_bytes(), before)

    def test_another_harness_on_an_installed_vega_is_refused(self):
        box = Sandbox(self, agents=('codex', 'opencode'))
        box.run('--config', str(box.config), '--harness', 'codex')
        result = box.run('--config', str(box.config), '--harness', 'opencode', check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('uninstall', result.stderr.lower())
        self.assertIn('harness: codex, this run wants opencode', result.stderr)
        self.assertEqual(box.task()['spec']['harness'], 'codex')

    def test_a_setup_field_missing_from_the_installed_vega_reads_none(self):
        box = Sandbox(self)
        vega = json.loads((ROOT / 'tasks' / 'vega.json').read_text())
        vega['spec'].update(harness='codex', workspace=[(ROOT / 'workspace').as_uri()])
        vega['spec'].pop('env', None)
        subprocess.run([str(self.fleet), '--config', str(box.config), 'apply', '-f', '-',
                        '--create-only'], input=json.dumps(vega), text=True, check=True,
                       capture_output=True, env=box.env(), cwd=box.dir)
        result = box.run('--config', str(box.config), '--harness', 'codex', check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(f'env: none, this run wants FLEET_CONFIG={box.config}', result.stderr)

    def test_a_pending_removal_says_what_fleet_waits_for(self):
        box = Sandbox(self)
        box.run('--config', str(box.config), '--harness', 'codex')
        box.fleet('reconcile')
        box.run('--uninstall', '--config', str(box.config))
        box.fleet('reconcile')
        result = box.run('--config', str(box.config), '--harness', 'codex', check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('waiting for the session to be at rest', result.stderr)
        self.assertIn('exit its agent', result.stderr)
        self.assertIn('fleet up is not running', result.stderr)

    def test_uninstall_deletes_the_task_and_is_idempotent(self):
        box = Sandbox(self)
        box.run('--config', str(box.config), '--harness', 'codex')
        box.fleet('reconcile')
        box.run('--uninstall', '--config', str(box.config))
        # The finalizer holds the record until fleet up releases the session,
        # which a fake session never lets go of.
        self.assertIsNotNone(box.task()['metadata'].get('deletionTimestamp'))
        self.assertTrue((ROOT / 'workspace' / 'AGENTS.md').is_file(), 'uninstall keeps the files')
        box.run('--uninstall', '--config', str(box.config))
        result = box.run('--config', str(box.config), '--harness', 'codex', check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('still being removed', result.stderr)

    def plans_with(self, box, name='vega'):
        return box.task(name=name)['metadata']['labels'].get('vega.fleet.dev/plans-with')

    def test_thurstack_makes_the_plans_where_it_is_installed(self):
        box = Sandbox(self)
        out = box.run('--config', str(box.config), '--harness', 'codex').stdout
        self.assertEqual(self.plans_with(box), 'thurstack')
        self.assertIn('Plans: thurstack', out)

    def test_without_thurstack_vega_installs_and_the_agent_plans(self):
        box = Sandbox(self, skills=None)
        out = box.run('--config', str(box.config), '--harness', 'codex').stdout
        self.assertEqual(self.plans_with(box), 'none')
        self.assertIn('Plans: none', out)

    def test_a_skill_that_plans_is_proposed_and_not_picked(self):
        box = Sandbox(self, agents=('claude',), skills=None)
        for folder in ['.claude/skills/write-spec', '.claude/skills/tidy',
                       '.claude/skills/special-offers', ".claude/skills/plan-$(id)'x"]:
            (box.home / folder).mkdir(parents=True)
            (box.home / folder / 'SKILL.md').write_text('---\nname: x\n---\n')
        out = box.run('--config', str(box.config), '--harness', 'claude').stdout
        self.assertEqual(self.plans_with(box), 'none')
        self.assertIn('plans-with=skill:write-spec', out)
        for other in ['tidy', 'special-offers', 'plan-$(id)']:
            self.assertNotIn(other, out)

    def test_claude_code_looks_for_thurstack_in_its_own_skills_folder(self):
        box = Sandbox(self, agents=('claude',))
        box.run('--config', str(box.config), '--harness', 'claude')
        self.assertEqual(self.plans_with(box), 'none')

    def test_the_person_names_what_makes_plans(self):
        box = Sandbox(self)
        box.run('--config', str(box.config), '--harness', 'codex', '--plans', 'files:specs/*.md')
        self.assertEqual(self.plans_with(box), 'files:specs/*.md')
        again = box.run('--config', str(box.config), '--harness', 'codex').stdout
        self.assertEqual(self.plans_with(box), 'files:specs/*.md')
        self.assertIn('Plans: files:specs/*.md', again)

    def test_an_unknown_way_to_make_plans_is_refused_before_anything_is_written(self):
        box = Sandbox(self)
        before = box.config.read_text()
        for bad in ['lavish', 'skill:', 'files:/etc/x', 'files:../x', 'skill:two words',
                    'skill:plan$(id)', "skill:it's", 'files:C:/x', 'files:..\\x', 'files:specs\\nx', 'none\nx', 'skill:a/../b']:
            result = box.run('--config', str(box.config), '--harness', 'codex', '--plans', bad, check=False)
            self.assertNotEqual(result.returncode, 0, bad)
            self.assertIn('--plans' if self.installer == 'install.sh' else '-Plans', result.stderr)
            self.assertIsNone(box.task())
        self.assertEqual(box.config.read_text(), before)

    def test_a_profile_that_names_claude_by_its_path_is_claude(self):
        box = Sandbox(self, agents=('claude',), skills='.claude/skills')
        box.profile('claude-second', '')
        file = box.config.parent / 'harnesses' / 'claude-second.toml'
        file.write_text(file.read_text().replace('program = "claude"', f'program = "{box.bin}/claude"'))
        self.assertIn('/claude"', file.read_text())
        box.run('--config', str(box.config), '--harness', 'claude', '--workers', 'claude-second')
        self.assertEqual(self.plans_with(box), 'thurstack')

    def test_a_profile_with_a_claude_folder_of_its_own_is_looked_at_there(self):
        for launch, skills, plans in [
            ('env = {{ CLAUDE_CONFIG_DIR = "{home}/second" }}', 'second/skills', 'thurstack'),
            ("env = {{ CLAUDE_CONFIG_DIR = '{home}/second' }}", 'second/skills', 'thurstack'),
            ('env = {{ "CLAUDE_CONFIG_DIR" = "{home}/second" }}', 'second/skills', 'thurstack'),
            ('env = {{ CLAUDE_CONFIG_DIR = "{home}/third" }}', '.agents/skills', 'none'),
            ('# env = {{ CLAUDE_CONFIG_DIR = "{home}/third" }}', '.claude/skills', 'thurstack'),
            ('args = []', '.claude/skills', 'thurstack'),
            ('env = {{ MY_CLAUDE_CONFIG_DIR = "{home}/third" }}', '.claude/skills', 'thurstack'),
        ]:
            with self.subTest(launch=launch):
                box = Sandbox(self, agents=('claude',), skills=skills)
                box.profile('claude-second', launch.format(home=box.home))
                box.run('--config', str(box.config), '--harness', 'claude', '--workers', 'claude-second')
                self.assertEqual(self.plans_with(box), plans)

    def test_a_thurstack_installed_later_is_proposed(self):
        box = Sandbox(self, skills=None)
        box.run('--config', str(box.config), '--harness', 'codex')
        box.add_thurstack('.agents/skills')
        again = box.run('--config', str(box.config), '--harness', 'codex').stdout
        self.assertEqual(self.plans_with(box), 'none')
        self.assertIn('plans-with=thurstack', again)

    def test_running_again_names_what_makes_plans_on_an_older_vega(self):
        box = Sandbox(self)
        box.run('--config', str(box.config), '--harness', 'codex')
        box.fleet('label', 'task', 'vega', 'vega.fleet.dev/plans-with=')
        box.run('--config', str(box.config), '--harness', 'codex')
        self.assertEqual(self.plans_with(box), 'thurstack')

    def test_a_second_vega_installs_beside_the_first_under_its_own_name(self):
        box = Sandbox(self)
        box.run('--config', str(box.config), '--harness', 'codex')
        out = box.run('--config', str(box.config), '--harness', 'codex', '--name', 'vega-next').stdout
        self.assertIn('the Task vega-next runs codex', out)
        self.assertIn('fleet send vega-next', out)
        self.assertIn('the session vega-next', out)
        self.assertEqual(box.task(name='vega-next')['spec'], box.task()['spec'])
        self.assertEqual(box.task(name='vega-next')['metadata']['labels']['vega.fleet.dev/by'],
                         'vega-next')
        again = box.run('--config', str(box.config), '--harness', 'codex', '--name', 'vega-next')
        self.assertIn('already installed', again.stdout)

        box.run('--uninstall', '--config', str(box.config), '--name', 'vega-next')
        self.assertIsNotNone(box.task(name='vega-next')['metadata'].get('deletionTimestamp'))
        self.assertIsNone(box.task()['metadata'].get('deletionTimestamp'))

    def test_running_again_labels_a_vega_installed_before_the_label(self):
        box = Sandbox(self)
        box.run('--config', str(box.config), '--harness', 'codex')
        box.fleet('label', 'task', 'vega', 'vega.fleet.dev/by=')
        self.assertFalse((box.task()['metadata'].get('labels') or {}).get('vega.fleet.dev/by'))
        spec = box.task()['spec']
        out = box.run('--config', str(box.config), '--harness', 'codex').stdout
        self.assertIn('already installed', out)
        self.assertEqual(box.task()['metadata']['labels']['vega.fleet.dev/by'], 'vega')
        self.assertEqual(box.task()['spec'], spec)

    def test_a_name_fleet_would_refuse_is_refused_before_anything_is_written(self):
        box = Sandbox(self)
        before = box.config.read_text()
        for bad in ['Vega_2', 'vega\nnext', 'vega-', 'v' * 254]:
            result = box.run('--config', str(box.config), '--harness', 'codex', '--name', bad,
                             check=False)
            self.assertNotEqual(result.returncode, 0, bad)
            self.assertIn(f"'{bad}' is not a Fleet Task name", result.stderr)
            self.assertEqual(box.config.read_text(), before)

    def test_uninstall_without_vega_does_nothing(self):
        box = Sandbox(self)
        out = box.run('--uninstall', '--config', str(box.config)).stdout
        self.assertIn('not installed', out)
        self.assertFalse((box.home / '.config').exists())

class InstallPowerShell(Install):
    """The same contract for install.ps1, where PowerShell 7 is on PATH."""

    installer = 'install.ps1'

    def setUp(self):
        if not shutil.which('pwsh'):
            self.skipTest('pwsh is not on PATH')
        super().setUp()


if __name__ == '__main__':
    unittest.main()
