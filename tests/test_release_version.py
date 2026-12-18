"""End to end: the version cd.yml releases, decided by scripts/ci/release-version.sh.

Each case runs the script in a scratch git repository with the given tags and a
stub cog that proposes a fixed version, then reads what it wrote for GitHub.
"""
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / 'scripts/ci/release-version.sh'


class ReleaseVersion(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix='vega-test-release-', dir=ROOT))
        self.addCleanup(shutil.rmtree, self.tmp)
        self.repo = self.tmp / 'repo'
        self.bin = self.tmp / 'bin'
        self.bin.mkdir()
        self.env = {k: v for k, v in os.environ.items() if not k.startswith('GIT_')}
        self.env.update({'HOME': str(self.tmp), 'GIT_CONFIG_NOSYSTEM': '1',
                         'GIT_AUTHOR_NAME': 't', 'GIT_AUTHOR_EMAIL': 't@example.invalid',
                         'GIT_COMMITTER_NAME': 't', 'GIT_COMMITTER_EMAIL': 't@example.invalid',
                         'PATH': f'{self.bin}{os.pathsep}{os.environ["PATH"]}'})
        self.git('init', '-q', str(self.repo))
        self.git('-C', str(self.repo), 'commit', '-q', '--allow-empty', '-m', 'feat: start')

    def git(self, *args):
        subprocess.run(['git', *args], check=True, env=self.env, capture_output=True)

    def tag(self, *names):
        for name in names:
            self.git('-C', str(self.repo), 'tag', name)

    def cog_proposes(self, version):
        cog = self.bin / 'cog'
        cog.write_text(f'#!/bin/sh\necho "{version}"\n')
        cog.chmod(0o755)

    def run_script(self, forced, event):
        out = self.tmp / 'github-output'
        out.write_text('')
        env = dict(self.env, FORCED_VERSION=forced, EVENT=event, GITHUB_OUTPUT=str(out))
        result = subprocess.run([str(SCRIPT)], cwd=self.repo, env=env, text=True,
                                capture_output=True, timeout=60)
        return result, dict(line.split('=', 1) for line in out.read_text().splitlines())

    def decide(self, forced='', event='push'):
        result, decided = self.run_script(forced, event)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return decided

    def test_a_breaking_proposal_while_0x_gives_the_next_minor(self):
        self.tag('v0.1.0')
        self.cog_proposes('1.0.0')
        self.assertEqual(self.decide(), {'should_release': 'true', 'version': 'v0.2.0'})

    def test_the_highest_0x_tag_is_the_last_version(self):
        self.tag('v0.9.0', 'v0.10.2')
        self.cog_proposes('v1.0.0')
        self.assertEqual(self.decide()['version'], 'v0.11.0')

    def test_a_0x_proposal_is_kept(self):
        self.tag('v0.1.0')
        self.cog_proposes('0.1.1')
        self.assertEqual(self.decide()['version'], 'v0.1.1')

    def test_after_1_0_0_a_breaking_proposal_is_kept(self):
        self.tag('v1.2.0')
        self.cog_proposes('2.0.0')
        self.assertEqual(self.decide()['version'], 'v2.0.0')

    def test_a_version_given_by_hand_is_unchanged(self):
        self.tag('v0.1.0')
        self.cog_proposes('1.0.0')
        self.assertEqual(self.decide(forced='1.0.0', event='workflow_dispatch'),
                         {'should_release': 'true', 'version': 'v1.0.0'})

    def test_prerelease_and_malformed_tags_are_not_the_last_version(self):
        self.tag('v0.1.0', 'v0.2.0-rc.1', 'v0.abc')
        self.cog_proposes('1.0.0')
        self.assertEqual(self.decide()['version'], 'v0.2.0')

    def test_the_first_release_is_not_cut_by_a_push(self):
        self.cog_proposes('0.1.0')
        self.assertEqual(self.decide(), {'should_release': 'false', 'version': ''})

    def test_a_version_given_by_hand_that_exists_is_refused(self):
        self.tag('v0.1.0')
        result, decided = self.run_script('0.1.0', 'workflow_dispatch')
        self.assertEqual(result.returncode, 1)
        self.assertIn('v0.1.0 is already released.', result.stderr)
        self.assertEqual(decided, {})

    def test_no_proposal_releases_nothing(self):
        self.tag('v0.1.0')
        self.cog_proposes('nothing to bump')
        self.assertEqual(self.decide(), {'should_release': 'false', 'version': ''})


if __name__ == '__main__':
    unittest.main()
