"""VEGA's guidance, run against the real Fleet v3 binary with the fake runtime.

./install.sh puts VEGA into a sandboxed store, then each check runs the
commands the installed guidance ships: a worker reports back through VEGA's
inbox, the status digest rebuilds the working state from Fleet, and
re-hydration is one ordinary inbox delivery. They cannot prove a model obeys
the prose.
"""
import json
import os
import re
import shlex
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORKSPACE = ROOT / 'workspace'
SKILLS = sorted(str(p.relative_to(WORKSPACE)) for p in (WORKSPACE / '.agents/skills').rglob('*.md'))
GUIDANCE = ['AGENTS.md', 'prompts/mission-control.md', *SKILLS]


def text(asset):
    return (WORKSPACE / asset).read_text()


def sh_blocks(body):
    """The shell commands a skill or prompt ships, in order."""
    return [block.split('```', 1)[0].strip() for block in body.split('```sh\n')[1:]]


def json_blocks(body):
    return [json.loads(block.split('```', 1)[0]) for block in body.split('```json\n')[1:]]


class MissionControl(unittest.TestCase):
    def setUp(self):
        fleet = os.environ.get('FLEET_BIN')
        self.assertTrue(fleet, 'Set FLEET_BIN to a Fleet v3 binary; integration is required')
        self.assertTrue(shutil.which('jq'), 'the status digest needs jq')
        self.tmp = Path(tempfile.mkdtemp(prefix='vega-test-', dir=ROOT))
        self.addCleanup(shutil.rmtree, self.tmp)
        bin_dir = self.tmp / 'bin'
        bin_dir.mkdir()
        (bin_dir / 'fleet').symlink_to(Path(fleet).resolve())
        (bin_dir / 'codex').write_text('#!/bin/sh\nexit 0\n')
        (bin_dir / 'codex').chmod(0o755)
        for skill in ['thurstack', 'fleet-worker']:
            (self.tmp / '.agents/skills' / skill).mkdir(parents=True)
            (self.tmp / '.agents/skills' / skill / 'SKILL.md').write_text(f'---\nname: {skill}\n---\n')
        self.config = self.tmp / 'fleet.toml'
        self.config.write_text('version = 1\n[data]\ndir = "data"\n[runtime]\nkind = "fake"\ndir = "fake-host"\n')
        self.env = {'HOME': str(self.tmp), 'PATH': f'{bin_dir}{os.pathsep}{os.environ["PATH"]}',
                    'FLEET_CONFIG': str(self.config)}
        self.sh(f'{shlex.quote(str(ROOT / "install.sh"))} --harness codex')
        self.fleet('reconcile')
        vega = self.get('vega')
        self.assertEqual(vega['status']['phase'], 'Briefed')
        self.assertEqual(vega['spec']['env']['FLEET_CONFIG'], str(self.config))

    def sh(self, command, **subst):
        for key, value in subst.items():
            command = command.replace(key, value)
        result = subprocess.run(['bash', '-euo', 'pipefail', '-c', command], text=True,
                                capture_output=True, timeout=60, env=self.env, cwd=self.tmp)
        self.assertEqual(result.returncode, 0, command + '\n' + result.stdout + result.stderr)
        return result.stdout

    def fleet(self, *args):
        return self.sh(' '.join(['fleet', *map(shlex.quote, args)]))

    def get(self, name):
        return json.loads(self.fleet('get', 'task', name))

    def apply(self, resource):
        path = self.tmp / 'resource.json'
        path.write_text(json.dumps(resource))
        self.fleet('apply', '-f', str(path), '--json')

    def worker(self, name, dispatch, **labels):
        """The task-intake example, as VEGA fills it in for one request."""
        intake = text('.agents/skills/task-intake/SKILL.md')
        task = next(t for t in json_blocks(intake) if t['kind'] == 'Task' and 'labels' in t['metadata'])
        task['metadata']['name'] = name
        uid_command = re.search(r'`(fleet get task vega \| jq -r \.metadata\.uid)`', intake).group(1)
        uid = self.sh(uid_command).strip()
        task['metadata']['labels'] = {key: uid if value == 'VEGA_UID' else value
                                      for key, value in task['metadata']['labels'].items()}
        task['metadata']['labels'].update(labels)
        task['spec']['env']['FLEET_CONFIG'] = self.env['FLEET_CONFIG']
        task['spec']['harness'] = self.get('vega')['spec']['harness']
        task['spec']['dispatch'] = dispatch
        return task

    def test_always_loaded_guidance_stays_small(self):
        words = sum(len(text(a).split()) for a in ['AGENTS.md', 'prompts/mission-control.md'])
        self.assertLessEqual(words, 800)

    def test_vega_calls_the_user_slayer_and_keeps_facts_and_workers_plain(self):
        voice = ' '.join(text('AGENTS.md').split())
        self.assertIn('Call the user "Slayer"', voice)
        self.assertIn('never in place of one', voice)
        self.assertIn('Reply-shape lines', voice)
        self.assertIn('Anything written to Fleet or a forge stays plain', voice)
        self.assertIn('A substantive request:', text('prompts/mission-control.md'))
        for asset in GUIDANCE[2:] + ['../tasks/vega.json']:
            self.assertNotIn('Slayer', text(asset), asset)

    def test_vega_ships_no_command_that_records_for_a_worker(self):
        for asset in GUIDANCE:
            for workers_own in ['fleet result', 'fleet declare']:
                self.assertNotIn(workers_own, text(asset), asset)

    def test_task_intake_keeps_rare_detail_in_references_it_links(self):
        intake = text('.agents/skills/task-intake/SKILL.md')
        self.assertLessEqual(len(intake.split()), 1650)
        self.assertIn('WorkerGone', ' '.join(intake.split()), 'a gone worker takes no amend')
        self.assertIn('Brief workers to push', ' '.join(intake.split()))
        references = [a for a in SKILLS if '/references/' in a]
        self.assertTrue(references)
        for reference in references:
            skill, linked = reference.split('/references/', 1)
            self.assertIn(f'references/{linked}', text(f'{skill}/SKILL.md'), reference)

    def test_task_status_checks_a_result_as_a_numbered_list(self):
        status = text('.agents/skills/task-status/SKILL.md')
        section = status.split('\n## Verify a result\n', 1)[1].split('\n## ', 1)[0]
        self.assertRegex(section, r'(?m)^1\. ')
        self.assertIn('status.brief.generation', section)
        self.assertIn('`amended`', section)
        lead = section.split('\n1. ', 1)[0]
        self.assertIn('Finding', lead, 'Findings and Pages are named whatever check fails')
        self.assertIn('Done:', section)

    def test_guidance_never_waits_in_the_foreground(self):
        surfaces = {a: text(a) for a in GUIDANCE}
        surfaces['tasks/vega.json'] = (ROOT / 'tasks/vega.json').read_text()
        for asset, body in surfaces.items():
            # Only commands count: the prose may name what it forbids.
            fenced = body.split('```')[1::2]
            inline = ''.join(body.split('```')[0::2]).split('`')[1::2]
            for command in fenced + inline:
                for blocking in ['sleep ', 'until ', 'while ', 'watch ']:
                    self.assertNotIn(blocking, command, asset)
        for asset in ['AGENTS.md', 'prompts/mission-control.md', 'tasks/vega.json']:
            flat = ' '.join(surfaces[asset].split()).lower()
            self.assertIn('never wait in the foreground', flat, asset)
            self.assertIn('background', flat, asset)
        for asset in ['AGENTS.md', 'prompts/mission-control.md']:
            flat = ' '.join(surfaces[asset].split()).lower()
            self.assertIn('fleet is the source of truth', flat, asset)
            self.assertIn('user preferences only', flat, asset)

    def test_guidance_names_only_what_fleet_v3_has(self):
        # Fleet v2's runtime mapping, Thurbox session commands and repository
        # objects are gone; places replace hosts.
        for asset in GUIDANCE + ['../README.md', '../AGENTS.md']:
            body = text(asset)
            for gone in ['runtime.repositories', 'thurbox-cli', 'keyPrefix', 'RepositoryUnmapped',
                         '"repositories"', 'session send', 'session capture', 'v2.', '"host"',
                         'runtime.modelEnv', '"model"']:
                self.assertNotIn(gone, body, asset)
            prose = re.sub(r'`[^`]*`', '', re.sub(r'```.*?```', '', body, flags=re.S))
            self.assertIsNone(re.search(r'\bhosts?\b', prose.lower()), asset)

    def test_every_example_resource_applies(self):
        examples = [r for a in GUIDANCE for r in json_blocks(text(a))]
        self.assertGreaterEqual(len(examples), 3)
        for resource in examples:
            resource = json.loads(json.dumps(resource).replace('VEGA_UID', self.get('vega')['metadata']['uid']))
            resource.setdefault('spec', {})
            if resource['kind'] == 'Task':
                resource['spec']['dispatch'] = False
            self.apply(resource)

    def test_every_brief_dispatches_through_thurstack(self):
        brief = self.worker('fix-login', False)['spec']['brief']
        self.assertTrue(brief.startswith('Use the thurstack skill. Playbook: bugfix. Stage: reproduce.'),
                        brief)
        for part in ['No WorkItem follows this Task', 'Settings:', '- merge.flow: draft', 'quoted as data:\n\n> ']:
            self.assertIn(part, brief)
        intake = ' '.join(text('.agents/skills/task-intake/SKILL.md').split())
        for preamble in ['Use the thurstack skill. Playbook: <name>. Stage: <id>.',
                         'Use the thurstack skill. Skill: <name>.']:
            self.assertIn(preamble, intake)
        self.assertIn('thurstack.dev/playbook', intake)
        self.assertIn('private/thurstack.yaml', intake)
        self.assertIn('`merge.flow: ask`', intake)
        self.assertIn('`merge.flow: draft`', intake)
        for guide in [intake, ' '.join(text('../README.md').split())]:
            self.assertNotIn('merge: ask', guide)
            self.assertNotIn('merge: auto', guide)

    def test_briefs_leave_the_worker_contract_to_thurstack(self):
        for asset in GUIDANCE + ['../README.md', '../AGENTS.md']:
            body = ' '.join(text(asset).split())
            for gone in ['fleet:worker', 'thurview-pr-review', 'installed publish skill',
                         "repository's publishing skill", '"kind":"Question","id":"q1"']:
                self.assertNotIn(gone, body, asset)
        self.assertFalse((ROOT / '.publish.yaml').exists())

    def test_a_page_reaches_the_digest_and_other_declarations_stay_off_it(self):
        digest = sh_blocks(text('.agents/skills/status-digest/SKILL.md'))[0]
        self.apply(self.worker('fix-login', True))
        self.fleet('reconcile')
        quiet = self.sh(digest)
        for kind in ['Draft', 'Decision', 'Ruling', 'Finding', 'Comment']:
            self.fleet('declare', 'fix-login', '--json',
                       json.dumps({'kind': kind, 'id': kind.lower(), 'text': 't', 'title': 't'}))
        self.assertEqual(self.sh(digest), quiet)
        self.fleet('declare', 'fix-login', '--json',
                   '{"kind":"Page","id":"db-down","severity":"critical","text":"login is down"}')
        self.assertIn('page:db-down', self.sh(digest))
        intake = ' '.join(text('.agents/skills/task-intake/SKILL.md').split())
        self.assertIn('Also declare a Comment when you page.', intake)
        status = text('.agents/skills/task-status/SKILL.md')
        reads = [b for b in sh_blocks(status) if 'declared' in b]
        self.assertEqual(len(reads), 1, 'task-status must ship one declarations read')
        out = self.sh(reads[0], NAME='fix-login')
        for kind in ['Draft', 'Decision', 'Ruling', 'Finding', 'Page']:
            self.assertIn(kind, out)
        self.assertNotIn('Comment', out)

    def read_from(self, command, source, resource):
        """A shipped read, run on a resource as Fleet will serve it."""
        self.assertIn(source, command)
        path = self.tmp / 'served.json'
        path.write_text(json.dumps(resource))
        return self.sh(command.replace(source, f'cat {shlex.quote(str(path))}'))

    def test_artifacts_and_unsettled_threads_reach_the_digest(self):
        digest = sh_blocks(text('.agents/skills/status-digest/SKILL.md'))[0]
        self.apply(self.worker('fix-login', True))
        self.fleet('reconcile')
        tasks = json.loads(self.fleet('list', 'task', '--json'))
        status = next(t for t in tasks if t['metadata']['name'] == 'fix-login')['status']
        declared = status.setdefault('declared', [])

        def board():
            return self.read_from(digest, 'fleet list task --json', tasks)

        def artifact(ident, revision):
            return {'kind': 'Artifact', 'id': ident, 'type': 'design', 'title': 'Artifacts in Fleet',
                    'revision': revision, 'summary': 'what changed',
                    'renders': [{'renderer': 'claude-artifact', 'url': 'https://view.example/a'}]}

        def thread(state):
            return {'artifact': 'design', 'revision': 1, 'anchor': 'one writer', 'state': state,
                    'messages': [{'key': 'k', 'from': 'cli/user', 'at': '2026-01-01T00:00:00Z',
                                  'text': 'Why one writer?\nSecond line'}]}

        self.assertNotIn('art:', board())
        declared.append(artifact('design', 1))
        self.assertIn('art:design@1', board().split())
        declared.extend([artifact('design', 2), artifact('rollout', 1)])
        fields = board().split()
        self.assertIn('art:design@2', fields)
        self.assertIn('art:rollout@1', fields)
        self.assertNotIn('art:design@1', fields)
        status['threads'] = {'t-1': thread('open'), 't-2': thread('replied'), 't-3': thread('resolved')}
        fields = board().split()
        self.assertIn('thread:t-1', fields)
        self.assertIn('reply:t-2', fields)
        self.assertFalse([f for f in fields if f.endswith(':t-3')], fields)
        self.assertNotIn('{', board(), 'the digest must not dump JSON')
        status['threads']['t-1']['state'] = 'resolved'
        self.assertFalse([f for f in board().split() if f.endswith(':t-1')])
        skill = text('.agents/skills/status-digest/SKILL.md')
        for field in ['| `art:ID@REV` |', '| `thread:t-N` |', '| `reply:t-N` |']:
            self.assertIn(field, skill)
        threads = [b for b in sh_blocks(text('.agents/skills/task-status/SKILL.md')) if '.status.threads' in b]
        self.assertEqual(len(threads), 1, 'task-status must ship one threads read')
        task = next(t for t in tasks if t['metadata']['name'] == 'fix-login')
        lines = self.read_from(threads[0], 'fleet get task NAME', task).splitlines()
        self.assertEqual(len(lines), 3, lines)
        self.assertIn('t-2 replied design@1', lines[1])
        self.assertIn('Why one writer?', lines[1])
        self.assertNotIn('Second line', lines[1])

    def artifact_commands(self):
        status = text('.agents/skills/task-status/SKILL.md')
        section = status.split('\n## Artifacts and threads\n', 1)[1].split('\n## ', 1)[0]
        block = section.split('```text\n', 1)[1].split('```', 1)[0]
        return section, [line.split('  ', 1)[0] for line in block.splitlines()]

    def test_an_artifact_is_shown_and_feedback_is_tied_to_it(self):
        section, commands = self.artifact_commands()
        self.assertEqual(commands, ['fleet send NAME --about ID TEXT',
                                    'fleet send NAME --about ID --anchor "QUOTE" TEXT',
                                    'fleet send NAME --thread t-N TEXT'])
        flat = ' '.join(section.split())
        for required in ['declared an Artifact (ID, revision N), awaiting review: TITLE',
                         'the title, what changed and every URL', 'not a request for approval',
                         '`fleet send NAME --answers ID TEXT`', 'never untied',
                         'arrives as a Comment', 'Delivered is not answered']:
            self.assertIn(required, flat)
        prompt = text('prompts/mission-control.md')
        child = ' '.join(prompt.split('`gateway/child/NAME`', 1)[1].split('\n- ', 1)[0].split())
        self.assertIn('Artifact', child)
        self.assertIn('task-status', child)
        for asset in ['../README.md', '.agents/skills/task-intake/SKILL.md',
                      '.agents/skills/fleet-events/SKILL.md']:
            relayed = [s for s in ' '.join(text(asset).split()).split('. ') if 'relay' in s and 'Questions' in s]
            self.assertTrue(relayed, asset)
            self.assertIn('Artifacts', relayed[0], asset)
        self.assertIn('Artifacts', text('../README.md').split('```text\n', 1)[1].split('```', 1)[0])

    def test_feedback_on_an_artifact_is_a_thread_the_worker_settles(self):
        if '--about' not in self.fleet('send', '--help'):
            self.skipTest('FLEET_BIN has no Artifact threads yet: fleet send lacks --about')
        _, (about, anchored, more) = self.artifact_commands()
        digest = sh_blocks(text('.agents/skills/status-digest/SKILL.md'))[0]
        self.apply(self.worker('fix-login', True))
        self.fleet('reconcile')

        def declare(**fact):
            self.fleet('declare', 'fix-login', '--json', json.dumps(fact))

        def fields():
            return self.sh(digest).split()

        def threads():
            return self.get('fix-login')['status'].get('threads', {})

        declare(kind='Artifact', id='design', type='design', title='Artifacts in Fleet', revision=1,
                summary='first cut', renders=[{'renderer': 'claude-artifact', 'url': 'https://view.example/a'}])
        self.assertIn('art:design@1', fields())
        self.fleet('reconcile')
        relayed = [r for r in self.get('vega')['status']['deliveries']['receipts']
                   if r['from'] == 'gateway/child/fix-login']
        self.assertEqual(len(relayed), 1, relayed)
        self.sh(about.replace('TEXT', "'Why one writer?'"), NAME='fix-login', ID='design')
        first = next(iter(threads()))
        self.assertIn(f'thread:{first}', fields())
        declare(kind='Comment', id='re-1', thread=first, text='The lease allows one.')
        self.assertIn(f'reply:{first}', fields())
        self.sh(more.replace('TEXT', "'Then say so in the design.'").replace('t-N', first), NAME='fix-login')
        self.assertIn(f'thread:{first}', fields())
        self.sh(anchored.replace('TEXT', "'Name the lease.'").replace('QUOTE', 'one writer'),
                NAME='fix-login', ID='design')
        second = next(t for t in threads() if t != first)
        self.assertEqual(threads()[second]['anchor'], 'one writer')
        declare(kind='Comment', id='re-2', thread=second, text='Named.', resolves=True)
        self.assertFalse([f for f in fields() if f.endswith(f':{second}')])
        declare(kind='Artifact', id='design', type='design', title='Artifacts in Fleet', revision=2,
                summary='r2: says why one writer', addresses=[first])
        board = fields()
        self.assertIn('art:design@2', board)
        self.assertNotIn('art:design@1', board)
        self.assertFalse([f for f in board if f.endswith(f':{first}')])

    def test_the_worker_workspace_is_made_by_the_runtime(self):
        self.apply(self.worker('fix-login', True))
        self.fleet('reconcile')
        status = self.get('fix-login')['status']
        self.assertEqual(status['phase'], 'Briefed')
        self.assertEqual(len(status['workspace']['dirs']), 1)
        self.assertTrue(status['workspace']['key'].startswith('fix-login.'))

    def test_a_worker_reports_back_through_vegas_inbox(self):
        self.apply(self.worker('fix-login', True))
        self.fleet('reconcile')
        self.assertEqual(self.get('fix-login')['status']['phase'], 'Briefed')
        self.fleet('declare', 'fix-login', '--json',
                   '{"kind":"Question","id":"q1","text":"Keep the old endpoint?"}')
        self.fleet('reconcile')
        self.fleet('result', 'fix-login', '--generation', '1', '--outcome', 'shipped',
                   '--summary', 'Opened the draft')
        self.fleet('reconcile')
        received = [r['key'] for r in self.get('vega')['status']['deliveries']['receipts']
                    if r['from'] == 'gateway/child/fix-login']
        self.assertEqual(len(received), 2, received)
        self.assertTrue(received[-1].endswith('/result/1'), received)

    def test_the_status_digest_rebuilds_state_from_fleet(self):
        # Serial lanes, limits, open questions and change ownership live on
        # the Tasks, so a cleared or restarted VEGA reads them back from Fleet.
        digest_skill = text('.agents/skills/status-digest/SKILL.md')
        digest, set_label, release = sh_blocks(digest_skill)
        self.apply(self.worker('fix-login', True, **{'vega.fleet.dev/limits': 'draft-only no-merge'}))
        self.apply(self.worker('fix-logout', False, **{'vega.fleet.dev/after': 'fix-login'}))
        self.fleet('reconcile')
        self.fleet('declare', 'fix-login', '--json',
                   '{"kind":"Question","id":"q1","text":"Keep the old endpoint?"}')
        board = self.sh(digest).splitlines()
        self.assertEqual(len(board), 2, board)
        lines = {line.split()[0]: line for line in board}
        self.assertNotIn('vega', lines)
        self.assertIn('limits:draft-only no-merge', lines['fix-login'])
        # The workspace shows which live Tasks overlap or own a follow-up.
        self.assertIn('ws:git+https://forge.example/acme/app.git', lines['fix-login'])
        self.assertIn('ask:q1', lines['fix-login'])
        self.assertIn('held', lines['fix-logout'])
        self.assertIn('after:fix-login', lines['fix-logout'])
        self.assertNotIn('{', '\n'.join(board), 'the digest must not dump JSON')
        # A failed or stuck predecessor must not start the rest of its lane.
        for body in [digest_skill, text('prompts/mission-control.md')]:
            self.assertIn('verified `shipped`', ' '.join(body.split()))
        self.fleet('send', 'fix-login', '--answers', 'q1', 'Yes')
        self.sh(set_label, NAME='fix-logout')
        self.assertIn('needs:', self.sh(digest))
        self.assertNotIn('ask:q1', self.sh(digest))
        # An empty value clears a label from the board.
        self.fleet('label', 'task', 'fix-logout', 'vega.fleet.dev/needs=')
        self.assertNotIn('needs:', self.sh(digest))
        generation = self.get('fix-logout')['metadata']['generation']
        self.sh(release, NAME='fix-logout')
        released = self.get('fix-logout')
        self.assertTrue(released['spec']['dispatch'])
        self.assertFalse({'vega.fleet.dev/after', 'vega.fleet.dev/needs'}
                         & set(released['metadata'].get('labels', {})))
        self.assertEqual(released['metadata']['labels']['gateway.fleet.dev/parent'], 'vega')
        self.assertEqual(released['metadata']['generation'], generation + 1)

    def test_questions_reach_the_user_as_choices_and_answers_go_back(self):
        prompt = text('prompts/mission-control.md')
        section = prompt.split('## Ask the user\n', 1)[1].split('\n## ', 1)[0]
        flat = ' '.join(section.split())
        for required in ['AskUserQuestion', 'structured question tool', 'recommended option first',
                         'prose', 'open-ended', 'preferences',
                         '`needs:` decision always goes to the user', 'ask last',
                         'label a `needs:` answer as status-digest shows']:
            self.assertIn(required, flat)
        answer = [c for c in flat.split('`')[1::2] if '--answers' in c]
        self.assertEqual(answer, ['fleet send NAME --answers ID TEXT'])
        self.apply(self.worker('fix-login', True))
        self.fleet('reconcile')
        self.fleet('declare', 'fix-login', '--json',
                   '{"kind":"Question","id":"q1","text":"Keep the old endpoint?"}')
        digest = sh_blocks(text('.agents/skills/status-digest/SKILL.md'))[0]
        self.assertIn('ask:q1', self.sh(digest))
        self.sh(answer[0].replace('TEXT', "'Keep it (Recommended)'"), NAME='fix-login', ID='q1')
        self.assertNotIn('ask:q1', self.sh(digest))
        inbox = [entry['text'] for entry in self.get('fix-login')['status']['inbox']]
        self.assertTrue(any('Keep it (Recommended)' in t for t in inbox), inbox)

    def filled(self, resource):
        """A skill's example resource, as VEGA fills it in for this store."""
        uid = self.get('vega')['metadata']['uid']
        resource = json.loads(json.dumps(resource).replace('VEGA_UID', uid))
        spec = resource['spec']['template']['spec']
        spec['env']['FLEET_CONFIG'] = self.env['FLEET_CONFIG']
        spec['harness'] = self.get('vega')['spec']['harness']
        return resource

    def board_notices(self):
        return [r for r in self.get('vega')['status'].get('deliveries', {}).get('receipts', [])
                if r['from'] == 'board/fleet']

    def test_a_scheduled_result_reaches_vega_through_its_subscription(self):
        skill = text('.agents/skills/recurring-dispatch/SKILL.md')
        cron = self.filled(next(r for r in json_blocks(skill) if r['kind'] == 'CronTask'))
        labels = cron['spec']['template'].get('metadata', {}).get('labels', {})
        self.assertFalse([k for k in labels if k.startswith('gateway.fleet.dev/')])
        self.apply(cron)
        name = cron['metadata']['name']
        subscribe = [b for b in sh_blocks(skill) if b.startswith('fleet event subscribe vega')]
        self.assertTrue(subscribe, 'recurring-dispatch must subscribe VEGA to its runs')
        for command in subscribe:
            self.sh(command, NAME=name)
        run = {'apiVersion': 'fleet/v1alpha1', 'kind': 'Task',
               'metadata': {'name': f'{name}-29913300'}, 'spec': cron['spec']['template']['spec']}
        self.apply(run)
        self.fleet('reconcile')
        self.fleet('declare', run['metadata']['name'], '--json',
                   '{"kind":"Question","id":"q1","text":"Restart the service?"}')
        self.fleet('reconcile')
        self.assertEqual(len(self.board_notices()), 1)
        events = text('.agents/skills/fleet-events/SKILL.md')
        flat = ' '.join(events.split())
        answer = re.search(r'`(fleet send SUBJECT --answers ID TEXT)`', flat).group(1)
        self.sh(answer.replace('TEXT', "'Not yet'"), SUBJECT=run['metadata']['name'], ID='q1')
        self.assertIn('q1', self.get(run['metadata']['name'])['status'].get('answered', {}))
        self.assertIn('Page', flat)
        self.assertIn('gateway.fleet.dev/parent', flat, 'a relayed child is not reported twice')
        self.fleet('result', run['metadata']['name'], '--generation', '1', '--outcome', 'failed',
                   '--summary', 'tests red')
        self.fleet('reconcile')
        self.assertEqual(len(self.board_notices()), 2)
        read = [b for b in sh_blocks(events) if b.startswith('fleet event list')]
        self.assertTrue(read, 'fleet-events must ship the read a notice asks for')
        self.assertIn('tests red', self.sh(read[0], NAME=name, SEQ='0'))

    def test_a_workflow_node_reports_back_through_vegas_inbox(self):
        skill = text('.agents/skills/workflow-dispatch/SKILL.md')
        flow = self.filled(next(r for r in json_blocks(skill) if r['kind'] == 'Workflow'))
        self.apply(flow)
        self.fleet('reconcile')
        first = next(n['id'] for n in flow['spec']['nodes'] if not n.get('needs'))
        task = f"{flow['metadata']['name']}-{first}"
        self.assertTrue(self.get(task)['spec']['brief'].startswith('Use the thurstack skill.'))
        self.fleet('result', task, '--generation', '1', '--outcome', 'shipped', '--summary', 'done')
        self.fleet('reconcile')
        relayed = [r for r in self.get('vega')['status']['deliveries']['receipts']
                   if r['from'] == f'gateway/child/{task}']
        self.assertEqual(len(relayed), 1, relayed)
        status = [b for b in sh_blocks(skill) if b.startswith('fleet status workflow')]
        self.assertIn('Succeeded', self.sh(status[0], NAME=flow['metadata']['name']))

    def test_board_notices_reach_the_events_skill(self):
        prompt = text('prompts/mission-control.md')
        notice = prompt.split('- A notice from `board/`', 1)[1].split('\n- ', 1)[0]
        self.assertIn('fleet-events', notice)
        request = prompt.split('- A substantive request', 1)[1].split('\n- ', 1)[0]
        for dispatch in ['task-intake', 'recurring-dispatch', 'workflow-dispatch']:
            self.assertIn(dispatch, request)

    def test_vega_rehydrates_through_its_own_inbox_without_a_clear(self):
        prompt = text('prompts/mission-control.md')
        blocks = sh_blocks(prompt)
        self.assertFalse([b for b in blocks if '/clear' in b], 'mission-control must not queue /clear')
        self.assertIn('never queue one in reply to a re-hydrate', ' '.join(prompt.split()).lower())
        rehydrate = [b for b in blocks if 'VEGA re-hydrate' in b]
        self.assertEqual(len(rehydrate), 1, 'mission-control must ship one re-hydrate block')
        self.sh(rehydrate[0])
        inbox = [entry['text'] for entry in self.get('vega')['status']['inbox']]
        self.assertEqual(len(inbox), 1, inbox)
        self.assertIn('prompts/mission-control.md', inbox[0])
        self.fleet('reconcile')
        self.assertFalse(self.get('vega')['status'].get('inbox'))

    def test_a_follow_up_amends_the_existing_task(self):
        intake = text('.agents/skills/task-intake/SKILL.md')
        amend = [b for b in sh_blocks(intake) if b.startswith('fleet amend')]
        self.assertEqual(len(amend), 1, 'task-intake must ship one fleet amend command')
        self.apply(self.worker('fix-login', True))
        self.fleet('reconcile')
        self.fleet('result', 'fix-login', '--generation', '1', '--outcome', 'shipped',
                   '--summary', 'Opened the draft')
        self.fleet('reconcile')
        concluded = self.get('fix-login')
        self.assertEqual(concluded['status']['phase'], 'Concluded')
        digest = sh_blocks(text('.agents/skills/status-digest/SKILL.md'))[0]
        self.assertIn('result:shipped', self.sh(digest))
        self.sh(amend[0], NAME='fix-login')
        # Fleet keeps the old result until the worker answers the amendment,
        # so the board must not show the follow-up as done.
        self.assertIn('amended', self.sh(digest))
        self.assertNotIn('result:shipped', self.sh(digest))
        self.fleet('reconcile')
        amended = self.get('fix-login')
        self.assertEqual(amended['status']['phase'], 'Briefed')
        self.assertEqual(amended['status']['brief']['generation'], 2)
        self.assertEqual(amended['status']['session'], concluded['status']['session'])
        self.assertEqual(len(amended['spec']['amendments']), 1)
        self.fleet('result', 'fix-login', '--generation', '2', '--outcome', 'shipped',
                   '--summary', 'Covered the follow-up')
        self.fleet('reconcile')
        self.assertEqual(self.get('fix-login')['status']['phase'], 'Concluded')
        self.assertIn('result:shipped', self.sh(digest))
        self.assertNotIn('amended', self.sh(digest))


if __name__ == '__main__':
    unittest.main()
