"""The prototype of VEGA's own agent, checked by its own Go tests.

They drive the first run, the plan viewer and the browser page against the
real Fleet v3 binary on a scratch store with the fake runtime.
"""
import os
import shutil
import subprocess
import unittest
from pathlib import Path

AGENT = Path(__file__).resolve().parents[1] / 'agent'


class AgentPrototype(unittest.TestCase):
    def run_go(self, *args):
        self.assertTrue(shutil.which('go'), 'the prototype in agent/ needs Go on PATH')
        self.assertTrue(os.environ.get('FLEET_BIN'), 'Set FLEET_BIN to a Fleet v3 binary; integration is required')
        result = subprocess.run(['go', *args], cwd=AGENT, text=True, capture_output=True, timeout=600)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result.stdout

    def test_the_prototype_is_formatted_and_vetted(self):
        self.assertTrue(shutil.which('gofmt'), 'the prototype in agent/ needs gofmt on PATH')
        unformatted = subprocess.run(['gofmt', '-l', '.'], cwd=AGENT, text=True, capture_output=True, timeout=120)
        self.assertEqual(unformatted.stdout.strip(), '', 'gofmt would change these files')
        self.run_go('vet', './...')

    def test_the_prototype_passes_its_own_tests(self):
        self.run_go('test', '-count=1', './...')


if __name__ == '__main__':
    unittest.main()
