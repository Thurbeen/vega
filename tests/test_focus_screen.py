"""End to end: the focus screen mod in a real Claude Code, under tmux.

Each run has its own HOME, Claude Code config, tmux socket and Fleet store, and
a local stand-in for the model, so it needs no login, spends nothing and never
reads the user's settings.
"""
import json
import os
import re
import shlex
import shutil
import subprocess
import tempfile
import threading
import time
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
DIGEST = ROOT / 'workspace/.agents/skills/status-digest/SKILL.md'
MOD = ROOT / 'mods/vega-focus'
SHIPPED = ['mods', 'workspace', 'tasks', 'install.sh', 'install.ps1', '.claude-plugin']
PS_FLAGS = {'--harness': '-Harness', '--focus-screen': '-FocusScreen', '--uninstall': '-Uninstall'}
THEME_TOKENS = {'text': 'text', 'inactive': 'muted', 'claude': 'accent', 'suggestion': 'accent', 'warning': 'needs',
                'permission': 'needs', 'error': 'error', 'success': 'done', 'promptBorder': 'border', 'subtle': 'border'}
QUESTION = {'questions': [{'question': 'Which base branch?', 'header': 'Base', 'multiSelect': False,
                           'options': [{'label': 'main', 'description': 'The default'},
                                       {'label': 'release', 'description': 'The next release'}]}]}


def said(message):
    content = message['content']
    if isinstance(content, str):
        return content
    return ' '.join(b.get('text', '') for b in content if b.get('type') == 'text')


def has_result(message):
    return isinstance(message['content'], list) and any(
        b.get('type') == 'tool_result' for b in message['content'])


class Model(ThreadingHTTPServer):
    """Answers the Messages API from a script: a word in the prompt picks the reply."""

    def __init__(self):
        self.prompts = []
        super().__init__(('127.0.0.1', 0), ModelHandler)
        threading.Thread(target=self.serve_forever, daemon=True).start()

    def answer(self, body):
        messages = body['messages']
        asked = next((i for i in range(len(messages) - 1, -1, -1)
                      if messages[i]['role'] == 'user' and 'SAY' in said(messages[i])), None)
        self.prompts.append(json.dumps(messages))
        if asked is None:
            return [{'type': 'text', 'text': 'Nothing running.'}]
        words = said(messages[asked])
        order = words[words.rindex('SAY'):].split()[0]
        if order.startswith('SAYslow'):
            time.sleep(20 if order == 'SAYslower' else 6)
        if order in ['SAYerror', 'SAYslowerror']:
            return None
        if any(has_result(m) for m in messages[asked + 1:]):
            return [{'type': 'text', 'text': 'Done: fix-login, shipped'}]
        if order == 'SAYask':
            return [self.tool('AskUserQuestion', QUESTION)]
        if order == 'SAYpermission':
            return [self.tool('Bash', {'command': 'touch guarded.txt', 'description': 'Make a file'})]
        if order == 'SAYnoise':
            return [{'type': 'text', 'text': 'Reading the board.'},
                    self.tool('Bash', {'command': 'echo noisy-output', 'description': 'Look'})]
        if order == 'SAYagent':
            return [self.tool('Agent', {'description': 'count the files', 'prompt': 'SAYslower please',
                                        'subagent_type': 'general-purpose', 'run_in_background': True})]
        if order == 'SAYcolour':
            return [{'type': 'text', 'text': 'A \x1b[31mred\x1b[0m\x07 answer'}]
        if order == 'SAYlong':
            return [{'type': 'text', 'text': '\n\n'.join(f'Row {i}.' for i in range(1, 41))}]
        return [{'type': 'text', 'text': 'Dispatched: fix-login, repair it (starting)'}]

    def tool(self, name, given):
        return {'type': 'tool_use', 'id': f'toolu_{len(self.prompts)}', 'name': name, 'input': given}


class ModelHandler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, status, kind, body):
        self.send_response(status)
        self.send_header('content-type', kind)
        self.end_headers()
        self.wfile.write(body.encode())

    def do_HEAD(self):
        self.reply(200, 'text/plain', '')

    def do_GET(self):
        self.reply(404, 'text/plain', '')

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get('content-length', 0))) or '{}')
        if 'count_tokens' in self.path or 'messages' not in body:
            return self.reply(200, 'application/json', '{"input_tokens": 1}')
        blocks = self.server.answer(body)
        if blocks is None:
            return self.reply(400, 'application/json', json.dumps(
                {'type': 'error', 'error': {'type': 'invalid_request_error', 'message': 'broken on purpose'}}))
        events = [{'type': 'message_start', 'message': {
            'id': f'msg_{time.monotonic_ns()}', 'type': 'message', 'role': 'assistant', 'model': body.get('model'), 'content': [],
            'stop_reason': None, 'stop_sequence': None, 'usage': {'input_tokens': 1, 'output_tokens': 1}}}]
        for i, block in enumerate(blocks):
            text = block['type'] == 'text'
            empty = {**block, 'text': ''} if text else {**block, 'input': {}}
            delta = ({'type': 'text_delta', 'text': block['text']} if text else
                     {'type': 'input_json_delta', 'partial_json': json.dumps(block['input'])})
            events += [{'type': 'content_block_start', 'index': i, 'content_block': empty},
                       {'type': 'content_block_delta', 'index': i, 'delta': delta},
                       {'type': 'content_block_stop', 'index': i}]
        stop = 'end_turn' if blocks[-1]['type'] == 'text' else 'tool_use'
        events += [{'type': 'message_delta', 'delta': {'stop_reason': stop, 'stop_sequence': None},
                    'usage': {'output_tokens': 1}}, {'type': 'message_stop'}]
        self.reply(200, 'text/event-stream',
                   ''.join(f'event: {e["type"]}\ndata: {json.dumps(e)}\n\n' for e in events))


class Machine:
    """A HOME with Claude Code set up, a copy of this repository and a tmux server."""

    def __init__(self, case):
        self.case = case
        self.dir = Path(tempfile.mkdtemp(prefix='vt-')).resolve()
        case.addCleanup(shutil.rmtree, self.dir, True)
        self.model = Model()
        case.addCleanup(self.model.server_close)
        case.addCleanup(self.model.shutdown)
        self.home, self.bin, self.repo = self.dir / 'home', self.dir / 'bin', self.dir / 'vega'
        for folder in [self.home, self.bin, self.repo]:
            folder.mkdir()
        for name in SHIPPED:
            source = ROOT / name
            if source.is_dir():
                shutil.copytree(source, self.repo / name,
                                ignore=shutil.ignore_patterns('.claude', 'private'))
            elif source.exists():
                shutil.copy2(source, self.repo / name)
        self.workspace = self.repo / 'workspace'
        for program in filter(shutil.which, ['claude', 'pwsh']):
            (self.bin / program).symlink_to(shutil.which(program))
        for skill in ['thurstack', 'fleet-worker']:
            for agent in ['.agents', '.claude']:
                folder = self.home / agent / 'skills' / skill
                folder.mkdir(parents=True)
                (folder / 'SKILL.md').write_text(f'---\nname: {skill}\ndescription: stub\n---\n')
        self.sockets = []
        self.trust(self.workspace)

    def trust(self, *folders):
        key = 'test-key-not-a-secret'
        (self.home / '.claude.json').write_text(json.dumps({
            'hasCompletedOnboarding': True, 'theme': 'dark',
            'customApiKeyResponses': {'approved': [key[-20:]], 'rejected': []},
            'projects': {str(f): {'hasTrustDialogAccepted': True} for f in folders}}))

    def env(self, **extra):
        return {'HOME': str(self.home), 'PATH': f'{self.bin}{os.pathsep}/usr/local/bin{os.pathsep}/usr/bin{os.pathsep}/bin',
                'TERM': 'tmux-256color', 'LANG': 'C.UTF-8', 'TMUX_TMPDIR': str(self.dir),
                'ANTHROPIC_BASE_URL': f'http://127.0.0.1:{self.model.server_address[1]}',
                'ANTHROPIC_API_KEY': 'test-key-not-a-secret', 'CLAUDE_CODE_NO_FLICKER': '1',
                'CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC': '1', 'DISABLE_AUTOUPDATER': '1', **extra}

    def sh(self, command, cwd=None, check=True, **extra):
        result = subprocess.run(['bash', '-euo', 'pipefail', '-c', command], text=True, capture_output=True,
                                timeout=120, env=self.env(**extra), cwd=cwd or self.workspace)
        if check:
            self.case.assertEqual(result.returncode, 0, command + '\n' + result.stdout + result.stderr)
        return result.stdout

    def add_mod(self):
        self.sh(f'claude plugin marketplace add {shlex.quote(str(self.repo))}')
        self.sh('claude plugin install vega-focus@vega --scope local')

    def terminal(self, socket, target):
        if socket not in self.sockets:
            self.sockets.append(socket)
            self.case.addCleanup(subprocess.run, ['tmux', '-L', socket, 'kill-server'],
                                 env=self.env(), capture_output=True)
        return Terminal(self, socket, target)

    def open(self, name='screen', folder=None, args='--permission-mode default', **extra):
        terminal = self.terminal('focus', name)
        terminal.tmux('-f', '/dev/null', 'new-session', '-d', '-s', name, '-x', '90', '-y', '30',
                      '-c', str(folder or self.workspace), f'exec claude {args}', env=extra)
        terminal.see('mode on')
        return terminal


class Terminal:
    def __init__(self, machine, socket, target):
        self.machine, self.socket, self.target = machine, socket, target

    def tmux(self, *args, env=None):
        result = subprocess.run(['tmux', '-L', self.socket, *args], text=True, capture_output=True,
                                timeout=30, env=self.machine.env(**(env or {})))
        self.machine.case.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout

    def screen(self):
        return self.tmux('capture-pane', '-p', '-t', self.target)

    def paints(self, colour):
        red, green, blue = channels(colour)
        return f'48;2;{red};{green};{blue}m' in self.tmux('capture-pane', '-p', '-e', '-t', self.target)

    def see(self, pattern, timeout=40, absent=()):
        end = time.monotonic() + timeout
        while True:
            screen = self.screen()
            if re.search(pattern, screen) and not any(re.search(a, screen) for a in absent):
                return screen
            if time.monotonic() > end:
                self.machine.case.fail(f'no {pattern!r} (without {absent}) in:\n{screen}')
            time.sleep(.2)

    def key(self, *keys):
        for key in keys:
            self.tmux('send-keys', '-t', self.target, key)

    def resize(self, rows, columns=90):
        self.tmux('resize-window', '-t', self.target, '-x', str(columns), '-y', str(rows))
        self.settle()

    def settle(self):
        """Claude Code drops a key chord that arrives while it lays the window out."""
        time.sleep(1.5)

    def say(self, text):
        self.tmux('send-keys', '-t', self.target, '-l', text)
        self.see(re.escape(text))
        self.key('Enter')


def content(screen):
    """What is on screen beside the input box and the permission mode."""
    lines = [line.replace('[-]', '').strip(' \xa0│') for line in screen.split('\n')]
    return [line for line in lines if line and line != '❯' and not set(line) <= set('─╭╮╰╯ ')
            and not re.fullmatch(r'\S+ manual mode on( · +\d+ needs? you)?( · ctrl\+x n)?|.*· /effort', line)]


def channels(colour):
    return [int(colour[i:i + 2], 16) for i in (1, 3, 5)]


def contrast(one, other):
    def light(colour):
        parts = [c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4 for c in (v / 255 for v in channels(colour))]
        return sum(weight * part for weight, part in zip((.2126, .7152, .0722), parts))
    low, high = sorted([light(one), light(other)])
    return (high + .05) / (low + .05)


def palettes():
    lines = re.findall(r'^  \{ (name: .*) \},$', (MOD / 'hooks/palettes.ts').read_text(), re.M)
    return [dict(re.findall(r"(\w+): '([^']+)'", line)) for line in lines]


def rows(screen):
    return [re.split(r'\s{2,}', line) for line in content(screen)]


def task(name, labels=None, declared=(), answered=None, conditions=(), dispatch=True, phase='Briefed', agent='idle', outcome=None):
    return {'metadata': {'name': name, 'labels': {f'vega.fleet.dev/{k}': v for k, v in (labels or {}).items()}},
            'spec': {'dispatch': dispatch, 'workspace': []},
            'status': {'phase': phase, 'agentState': agent, **({'result': {'outcome': outcome}} if outcome else {}), 'declared': list(declared), 'answered': answered or {},
                       'conditions': list(conditions)}}


NOTHING = 'VEGA  0 running · 0 waiting · 0 finished · nothing needs you'


class NeedsClaude(unittest.TestCase):
    def setUp(self):
        for program in ['claude', 'tmux', 'jq']:
            self.assertTrue(shutil.which(program), f'Put {program} on PATH; the focus screen tests need it')


class Screen(NeedsClaude):
    """The mod on a board the test writes, through a `fleet` that prints it."""

    def setUp(self):
        super().setUp()
        self.machine = Machine(self)
        (self.machine.bin / 'fleet').write_text(
            '#!/bin/sh\ncat "$BOARD/$1.json"\n')
        (self.machine.bin / 'fleet').chmod(0o755)
        self.board()
        self.machine.add_mod()

    def board(self, *tasks, attention=()):
        for name, value in [('list', tasks), ('attention', attention)]:
            path = self.machine.dir / f'{name}.json'
            path.with_suffix('.new').write_text(json.dumps(list(value)))
            path.with_suffix('.new').replace(path)

    def open(self, **kwargs):
        return self.machine.open(BOARD=str(self.machine.dir), **kwargs)

    def test_only_the_input_and_the_last_reply_show(self):
        terminal = self.open()
        self.assertEqual(content(terminal.see('nothing needs you', absent=['Claude Code v', 'shortcuts'])), [NOTHING])
        terminal.say('SAYnoise please')
        screen = terminal.see('Done: fix-login, shipped', absent=['working'])
        self.assertEqual(content(screen), [NOTHING, 'Done: fix-login, shipped'])
        terminal.say('SAYlong please')
        self.assertIn('❯', terminal.see(r'Row 1\.', absent=['Done:']))
        terminal.say('/rename my-board')
        terminal.see('Session renamed to: my-board')
        terminal.say('/model no-such-model')
        terminal.see('(?i)(unable|invalid|not found|not exist).*')

    def test_a_resumed_session_shows_its_last_reply(self):
        terminal = self.open()
        terminal.say('SAYreply please')
        terminal.see('Dispatched: fix-login', absent=['working'])
        terminal.key('C-d', 'C-d')
        again = self.open(name='again', args='--permission-mode default --continue')
        self.assertIn('Dispatched: fix-login, repair it (starting)',
                      content(again.see('Dispatched', absent=['SAYreply'])))

    def test_the_reply_and_the_error_belong_to_the_conversation(self):
        terminal = self.open()
        terminal.say('SAYreply please')
        terminal.see('Dispatched: fix-login', absent=['working'])
        terminal.say('/rename my-board')
        terminal.see('Session renamed', absent=['working'])
        self.assertIn('Dispatched: fix-login', terminal.screen(), 'a local command keeps the reply')
        terminal.say('SAYerror please')
        terminal.see('API Error: 400')
        for _ in range(2):
            terminal.say('/vega-focus')
            time.sleep(1)
        terminal.see('API Error: 400', absent=['SAYerror'])
        terminal.say('/clear')
        terminal.see('manual mode on', absent=['API Error', 'a turn failed', 'Dispatched'])
        first = next(f for f in (self.machine.home / '.claude/projects').glob('*/*.jsonl') if 'SAYreply' in f.read_text())
        terminal.say('SAYlong please')
        terminal.see(r'Row 40\.|more', absent=['working'])
        terminal.say(f'/resume {first.stem}')
        terminal.see('API Error: 400', absent=[r'Row \d+\.', 'a turn failed'])

    def test_a_message_typed_over_a_failing_turn_clears_its_error(self):
        terminal = self.open()
        terminal.say('SAYslowerror please')
        terminal.see('working')
        terminal.say('SAYreply please')
        terminal.see('Dispatched: fix-login', absent=['working', 'API Error', 'a turn failed'])

    def test_a_malformed_fact_does_not_stop_the_board(self):
        self.board(task('pager', declared=[{'kind': 'Page', 'severity': 'high'}, {'kind': 'Question', 'id': 'q7', 'text': 5}]),
                   task('plain', {'needs': 'pick one'}))
        screen = self.open().see('pick one')
        self.assertRegex(screen, r'PAGE +pager +Page')
        self.assertRegex(screen, r'needs you +pager +q7')
        self.assertNotIn('Fleet cannot be read', screen)

    def test_control_characters_hide_nothing(self):
        self.board(task('plain', {'needs': 'pick one'}),
                   task('coloured', declared=[{'kind': 'Question', 'id': 'q', 'text': 'is \x1b[31mred\x1b[0m\x07\x00 \x9bfine?'}]))
        terminal = self.open()
        terminal.say('SAYcolour please')
        screen = terminal.see('A red answer')
        self.assertIn('pick one', screen)
        self.assertRegex(screen, r'coloured +is red')
        (self.machine.bin / 'fleet').write_text('#!/bin/sh\nprintf "\\033[31mno store\\033[0m" >&2; exit 1\n')
        terminal.see('Fleet cannot be read: no store')

    def test_a_long_question_is_shown_to_its_end(self):
        options = ' '.join(f'option-{i}' for i in range(20))
        self.board(task('asker', declared=[{'kind': 'Question', 'id': 'q', 'text': f'{options} or the last one?'}]))
        self.open().see(r'the\s+last\s+one\?')

    def test_what_needs_the_user_is_never_hidden(self):
        terminal = self.open()
        terminal.say('SAYpermission please')
        screen = terminal.see('Do you want to proceed')
        self.assertIn('touch guarded.txt', screen)
        terminal.key('Escape')
        terminal.see('manual mode on')
        terminal.say('SAYask please')
        self.assertIn('2. release', terminal.see(r'Which base branch\?'))
        time.sleep(1)
        terminal.key('Enter')
        terminal.see('Done: fix-login')
        terminal.say('SAYerror please')
        terminal.see('API Error: 400 broken on purpose', absent=['Done:'])
        (self.machine.dir / 'list.json').write_text('not json')
        terminal.see('Fleet cannot be read')
        terminal.key('C-x', 'C-a')
        terminal.see('plugin panel hidden', timeout=3)
        terminal.see('Fleet cannot be read · a turn failed', timeout=3)

    def test_the_board_matches_the_status_digest_without_a_model_request(self):
        terminal = self.open()
        terminal.say('hello')
        terminal.see('Nothing running', absent=['working'])
        before = len(self.machine.model.prompts)
        stalled = {'type': 'NeedsAttention', 'status': 'True', 'reason': 'Stalled'}
        self.board(
            task('vega', {'needs': 'never shown'}),
            task('quiet', {'needs': '', 'limits': 'no merge'}),
            task('chooser', {'needs': 'pick a region'}, dispatch=False),
            task('asker', declared=[{'kind': 'Question', 'id': 'q1', 'text': 'Which branch?'},
                                    {'kind': 'Question', 'id': 'q0', 'text': 'Answered one'}], answered={'q0': {}}),
            task('stuck', conditions=[stalled]),
            task('fine', conditions=[{**stalled, 'status': 'False'}]),
            task('pager', declared=[{'kind': 'Page', 'id': 'p1', 'text': 'Checkout is down', 'severity': 'high'}]),
            attention=[{'id': 'task/waiter/Blocked', 'kind': 'Blocked', 'task': 'waiter', 'summary': 'Waits on a permission'},
                       {'id': 'task/vega/Blocked', 'kind': 'Blocked', 'task': 'vega', 'summary': 'never shown'},
                       {'id': 'task/quiet/Review/1', 'kind': 'Review', 'task': 'quiet', 'summary': 'Waits for a review'}])
        terminal.resize(44)
        terminal.see('attention')
        overview, *shown = rows(terminal.see('waiter'))[:-1]
        self.assertEqual(overview, ['VEGA', '0 running · 6 waiting · 0 finished'])
        self.assertEqual(shown, [
            ['PAGE', 'pager', 'Checkout is down'],
            ['needs you', 'chooser', 'pick a region'],
            ['needs you', 'asker', 'Which branch?'],
            ['blocked', 'waiter', 'Waits on a permission'],
            ['attention', 'stuck', 'Stalled'],
            ['review', 'quiet', 'Waits for a review']])
        command = DIGEST.read_text().split('```sh\n')[1].split('```')[0]
        digest = self.machine.sh(command, BOARD=str(self.machine.dir)).splitlines()
        kinds = {'page': 'PAGE', 'needs': 'needs you', 'ask': 'needs you', 'attention': 'attention'}
        told = {(kinds[field.split(':')[0]], line.split('  ')[0]) for line in digest
                for field in line.split('  ')[1:] if field.split(':')[0] in kinds}
        self.assertEqual({tuple(row[:2]) for row in shown if row[0] not in ['blocked', 'review']}, told)
        self.assertEqual(len(self.machine.model.prompts), before, 'the board is read without a model request')
        terminal.key('C-x', 'C-a')
        terminal.see('plugin panel hidden', timeout=3)
        terminal.see('6 need you', timeout=3)
        self.board(*[task(f'asker-{i}', {'needs': 'choose'}) for i in range(9)])
        terminal.key('C-x', 'C-a')
        screen = terminal.see('more: ')
        self.assertIn('Nothing running', screen)
        for i in range(9):
            self.assertIn(f'asker-{i}', screen)
        terminal.see('9 need you')

    def test_the_overview_counts_workers_and_names_only_those_that_need_you(self):
        options = ' '.join(f'option-{i}' for i in range(20))
        self.board(task('vega', agent='working'), task('busy-one', agent='working'), task('busy-two', agent='working'),
                   task('resting'), task('shipped-one', phase='Concluded', agent='working'), task('old-one', phase='Concluded'),
                   task('asker', {'needs': 'pick one'}, declared=[{'kind': 'Question', 'id': 'q', 'text': f'{options} or the last one?'}]),
                   task('long-asker', declared=[{'kind': 'Question', 'id': 'q', 'text': f'{options} or the very end?'}]),
                   attention=[{'kind': 'Outcome', 'task': 'old-one', 'summary': 'no access to the host'},
                              {'kind': 'Checks', 'task': 'resting', 'summary': 'lint failed'}])
        terminal = self.open()
        screen = terminal.see('2 running')
        self.assertIn('2 running · 3 waiting · 2 finished', screen)
        self.assertEqual([row[:3] for row in rows(screen)[1:3]], [['needs you', 'asker', 'pick one'], ['needs you', 'long-asker', mock.ANY]])
        self.assertRegex(screen, r'asker +pick one +\+1')
        self.assertRegex(screen, r'stuck +old-one +no access to the host')
        self.assertRegex(screen, r'checks +resting +lint failed')
        for unneeded in ['busy-one', 'busy-two', 'shipped-one', 'very end']:
            self.assertNotIn(unneeded, screen)
        terminal.resize(60)
        terminal.key('C-x', 'n')
        full = terminal.see('ctrl\\+x n: short')
        self.assertRegex(re.sub(r'[│\s]+', ' ', full), r'option-19 or the last one\?.*option-19 or the very end\?')
        terminal.key('C-x', 'n')
        terminal.see(r'\+1', absent=['very end'])

    def test_the_chosen_palette_shows_at_once_and_stays_after_a_restart(self):
        slate, doom, *_, frost, terminal_colours = palettes()
        self.assertEqual([p['name'] for p in palettes()], ['Slate', 'Doom', 'Phosphor', 'Paper', 'Frost', 'Terminal'])
        full_colour = {'COLORTERM': 'truecolor', 'CLAUDE_CODE_TMUX_TRUECOLOR': '1'}
        terminal = self.open(**full_colour)
        terminal.see('nothing needs you')
        terminal.settle()
        self.assertTrue(terminal.paints(slate['background']), 'Slate is the default')
        terminal.key('C-x', 'c')
        terminal.see('Doom · ctrl\\+x c: next')
        self.assertTrue(terminal.paints(doom['background']))
        terminal.see('nothing needs you', absent=['ctrl\\+x c'])
        terminal.say('/vega-palette nonesuch')
        terminal.see('Palettes: Slate, Doom, Phosphor, Paper, Frost, Terminal')
        self.assertTrue(terminal.paints(doom['background']), 'an unknown name changes nothing')
        terminal.say('/clear')
        terminal.see('nothing needs you', absent=['nonesuch'])
        terminal.settle()
        self.assertTrue(terminal.paints(doom['background']), 'the choice outlives a clear')
        terminal.key('C-x', 'v')
        terminal.see('Claude Code v')
        terminal.say('/vega-palette phosphor')
        terminal.see('The focus screen now uses Phosphor')
        terminal.key('C-x', 'v')
        terminal.see('nothing needs you')
        terminal.say('/vega-palette frost')
        terminal.see('Frost · ctrl')
        self.assertFalse((self.machine.home / '.claude/settings.json').exists()
                         and 'theme' in (self.machine.home / '.claude/settings.json').read_text())
        terminal.key('C-d', 'C-d')
        again = self.open(name='again', **full_colour)
        again.see('nothing needs you')
        time.sleep(1)
        self.assertTrue(again.paints(frost['background']), 'the choice is kept')
        for name in ['Terminal', 'Slate']:
            again.key('C-x', 'c')
            again.see(f'{name} · ctrl')
            self.assertEqual(again.paints(slate['background']), name == 'Slate')

    def test_every_palette_is_readable_and_has_a_matching_theme(self):
        for palette in palettes()[:-1]:
            name, ground = palette['name'], palette['background']
            for role in ['text', 'muted', 'accent', 'needs', 'error', 'done']:
                self.assertGreaterEqual(contrast(palette[role], ground), 4.5, f'{name} {role}')
            theme = json.loads((MOD / f'themes/{name.lower()}.json').read_text())
            self.assertEqual(theme['name'], f'VEGA {name}')
            self.assertEqual(theme['base'], 'dark' if contrast(ground, '#ffffff') > 4.5 else 'light')
            for token, role in THEME_TOKENS.items():
                self.assertEqual(theme['overrides'][token], palette[role], f'{name} {token}')

    def test_a_palettes_theme_can_colour_vegas_folder_alone(self):
        local = self.machine.workspace / '.claude/settings.local.json'
        local.write_text(json.dumps({**json.loads(local.read_text()), 'theme': 'custom:vega-focus:doom'}))
        terminal = self.open(COLORTERM='truecolor', CLAUDE_CODE_TMUX_TRUECOLOR='1')
        terminal.see('nothing needs you', absent=['Claude Code v'])
        red, green, blue = channels(palettes()[1]['border'])
        self.assertRegex(terminal.tmux('capture-pane', '-p', '-e', '-t', terminal.target),
                         rf'38;2;{red};{green};{blue}m(\x1b\[49m)?─{{60}}')

    def test_claude_codes_own_agent_list_shows_only_outside_the_focus_screen(self):
        terminal = self.open()
        terminal.see('nothing needs you', absent=['Claude Code v'])
        terminal.settle()
        terminal.key('C-x', 'v')
        terminal.see('Claude Code v')
        terminal.say('SAYagent please')
        terminal.see('count the files.*')
        terminal.see('(?m)^ *\\S* *general-purpose +count the files', timeout=5)
        terminal.settle()
        terminal.key('C-x', 'v')
        terminal.see('VEGA', absent=['count the files'], timeout=4)
        terminal.key('C-x', 'v')
        terminal.see('(?m)^ *\\S* *general-purpose +count the files', timeout=4)

    def test_nothing_needs_you_is_said_only_when_it_is_true(self):
        self.board(task('child', phase='Concluded', outcome='stuck'), task('fine', phase='Concluded', outcome='shipped'))
        terminal = self.open()
        terminal.see('2 finished · 1 stuck or failed')
        stalled = {'type': 'NeedsAttention', 'status': 'True', 'reason': 'Stalled'}
        repairs = [{'id': 'task/opener/Repair/Forge/MarkReadyFailed', 'kind': 'Repair', 'task': 'opener',
                    'summary': 'MarkReadyFailed: the forge refused'},
                   {'id': 'task/sleeper/Repair/Task/Stalled', 'kind': 'Repair', 'task': 'sleeper', 'summary': 'Stalled: twice'}]
        (self.machine.dir / 'list.json').write_text('not json')
        terminal.see('Fleet cannot be read', absent=['nothing needs you'])
        self.board()
        terminal.see('nothing needs you', absent=['Fleet cannot be read'])
        (self.machine.dir / 'list.json').write_text('not json')
        terminal.see('as last read', absent=['nothing needs you'])
        self.board(task('vega', conditions=[{**stalled, 'reason': 'DeliveryFailed'}]),
                   attention=[{'id': 'task/vega/Repair/Task/DeliveryFailed', 'kind': 'Repair', 'task': 'vega', 'summary': 'x'}])
        terminal.see(r'attention +vega +DeliveryFailed', absent=['nothing needs you'])
        self.board(task('opener'), task('sleeper', conditions=[stalled]),
                   attention=repairs)
        screen = terminal.see(r'attention +opener +MarkReadyFailed: the forge refused', absent=['nothing needs you'])
        self.assertIn('2 need you', screen)
        self.assertRegex(screen, r'attention +sleeper +Stalled *│')

    def test_a_long_worker_name_leaves_room_for_what_it_says(self):
        name = 'a-worker-whose-name-goes-on-for-much-longer-than-anyone-would-like'
        self.board(task(name, declared=[{'kind': 'Page', 'id': 'p', 'text': 'Checkout is down for every order'}]),
                   task('asker', {'needs': 'pick one'}))
        terminal = self.open()
        terminal.see(r'PAGE +a-worker-whose\S*… +Checkout is down for every order')
        terminal.see(r'needs you +asker +pick one')

    def test_a_short_window_shows_what_is_urgent_before_its_own_frame(self):
        self.board(task('pager', declared=[{'kind': 'Page', 'id': 'p', 'text': 'Checkout is down'}]),
                   task('first-asker', {'needs': 'pick one'}), task('second-asker', {'needs': 'pick two'}))
        terminal = self.open()
        terminal.see('Checkout is down')
        for height in [22, 20, 18, 17, 16]:
            terminal.resize(height)
            screen = terminal.see('Checkout is down', timeout=5)
            for asker in ['first-asker', 'second-asker']:
                self.assertIn(asker, screen, height)
        terminal.resize(14)
        terminal.see('Checkout is down', timeout=5)
        terminal.resize(22)
        terminal.say('SAYerror please')
        terminal.see('API Error')
        for height, also in [(22, ['first-asker', 'second-asker']), (18, ['first-asker']), (16, [])]:
            terminal.resize(height)
            screen = terminal.see('Checkout is down', timeout=5)
            for text in [*also, 'a turn failed', '3 need you']:
                self.assertIn(text, screen, height)

    def test_a_long_page_fills_the_rows_there_are_and_says_there_is_more(self):
        text = ' '.join(f'part-{i}' for i in range(100))
        self.board(task('pager', declared=[{'kind': 'Page', 'id': 'p', 'text': text}]),
                   task('asker', {'needs': 'pick one'}, declared=[{'kind': 'Question', 'id': 'q', 'text': 'and two'}]),
                   task('child', phase='Concluded', outcome='stuck'))
        terminal = self.open()
        terminal.see('part-0')
        for height, width, lines in [(30, 80, 6), (40, 90, 11), (30, 40, 6)]:
            terminal.resize(height, width)
            screen = terminal.see('pick one', timeout=5)
            self.assertGreaterEqual(len(re.findall(r'(?m)^.*part-', screen)), lines, screen)
            self.assertTrue('…' in screen or 'part-99' in screen, screen)
            self.assertRegex(screen, r'need you · ctrl')
        self.board(task('pager', declared=[{'kind': 'Page', 'id': 'p', 'text': text}]))
        terminal.resize(30)
        terminal.say('SAYerror please')
        terminal.see('API Error: 400')
        terminal.resize(18)
        screen = terminal.see('API Error: 400', timeout=5)
        self.assertIn('part-0', screen)
        terminal.key('C-x', 'n')
        terminal.see('API Error: 400', timeout=5)

    def test_long_errors_and_wide_letters_leave_the_needs_in_sight(self):
        self.board(task('pager', declared=[{'kind': 'Page', 'id': 'p', 'text': '注文がすべて失敗しています。' * 14}]),
                   *[task(f'asker-{i}', {'needs': 'pick one'}) for i in range(3)])
        terminal = self.open()
        screen = terminal.see('注文')
        for i in range(3):
            self.assertIn(f'asker-{i}', screen)
        self.board(task('pager', declared=[{'kind': 'Page', 'id': 'p', 'text': 'Checkout is down'}]),
                   *[task(f'asker-{i}', {'needs': 'pick one'}) for i in range(2)])
        terminal.see('Checkout is down')
        (self.machine.bin / 'fleet').write_text('#!/bin/sh\nprintf "bad config\\nline 2\\nline 3\\nline 4\\nline 5\\nline 6\\n" >&2; exit 1\n')
        screen = terminal.see(r'bad config line 2 line 3 line 4 line 5 line 6')
        for needed in ['Checkout is down', 'asker-0', 'asker-1']:
            self.assertIn(needed, screen)

    def test_the_line_under_the_input_keeps_the_error_before_the_key(self):
        self.board(task('asker', {'needs': 'pick one'}), task('other', {'needs': 'pick two'}))
        terminal = self.open()
        terminal.see('pick two')
        terminal.say('SAYerror please')
        terminal.see('API Error: 400')
        terminal.resize(30, 44)
        terminal.key('C-x', 'C-a')
        terminal.see('plugin panel hidden', timeout=5)
        terminal.see('2 need you · a turn', timeout=5)

    def test_a_cut_error_says_how_to_read_the_rest(self):
        words = ' '.join(f'word-{i}' for i in range(120))
        (self.machine.bin / 'fleet').write_text(f'#!/bin/sh\necho "{words}" >&2; exit 1\n')
        terminal = self.open()
        terminal.see('word-0')
        terminal.resize(20)
        terminal.see('Fleet cannot be read · ctrl\\+x n', timeout=5)

    def test_many_long_pages_are_all_named(self):
        text = ' '.join(f'part-{i}' for i in range(30))
        self.board(*[task(f'pager-{i}', declared=[{'kind': 'Page', 'id': 'p', 'text': text}]) for i in range(7)])
        terminal = self.open()
        screen = terminal.see('pager-6')
        for i in range(7):
            self.assertIn(f'pager-{i}', screen)
        self.assertIn('ctrl+x n', screen)

    def test_the_overview_stays_on_one_line_when_it_is_narrow(self):
        self.board(task('child', phase='Concluded', outcome='stuck'), task('asker', {'needs': 'pick one'}),
                   task('asker', {'needs': 'pick two'}))
        terminal = self.open()
        terminal.see('pick one')
        for width in [80, 60, 40]:
            terminal.resize(30, width)
            lines = content(terminal.screen())
            self.assertRegex(lines[0], r'^VEGA  0 running', width)
            self.assertRegex(lines[1], r'^needs you', width)

    def test_a_small_window_keeps_the_needs_the_count_and_the_reply(self):
        self.board(task('pager', declared=[{'kind': 'Page', 'id': 'p', 'text': 'Checkout is down'}]),
                   *[task(f'asker-{i}', {'needs': 'choose'}) for i in range(6)])
        terminal = self.open()
        terminal.resize(24)
        terminal.say('SAYreply please')
        screen = terminal.see('Dispatched: fix-login', absent=['working'])
        self.assertIn('Checkout is down', screen)
        self.assertIn('7 need you', screen)
        self.assertRegex(screen, 'more: asker')

    def test_the_keys_leave_the_mode_and_show_everything(self):
        terminal = self.open()
        terminal.say('SAYnoise please')
        terminal.see('Done:', absent=['working', 'SAYnoise'])
        terminal.key('C-o')
        full = terminal.see('detailed transcript')
        for hidden in ['SAYnoise', 'Reading the board', 'noisy-output', 'Done: fix-login']:
            self.assertIn(hidden, full)
        terminal.key('C-o')
        terminal.see('SAYnoise', absent=['detailed transcript'])
        terminal.say('SAYother please')
        terminal.see('Dispatched', absent=['SAYnoise', 'working'])
        for turn, leave in [('first', lambda: terminal.key('C-x', 'v')), ('second', lambda: terminal.say('/vega-focus'))]:
            leave()
            terminal.see('SAYother please')
            terminal.say(f'SAYother {turn}')
            terminal.see(rf'SAYother {turn}\n\n\S+ Dispatched[^❯]+done')
            terminal.key('C-x', 'v')
            terminal.see('Dispatched', absent=['SAYother'])


class NeedsFleet(NeedsClaude):
    installer = 'install.sh'

    def setUp(self):
        super().setUp()
        fleet = os.environ.get('FLEET_BIN')
        self.assertTrue(fleet, 'Set FLEET_BIN to a Fleet v3 binary; integration is required')
        fleet = Path(fleet).resolve()
        self.assertTrue((fleet.parent / 'runtime-mux').exists(), 'runtime-mux ships beside FLEET_BIN')
        self.machine = Machine(self)
        (self.machine.bin / 'fleet').symlink_to(fleet)
        self.worker_folder = self.machine.dir / 'worker'
        self.worker_folder.mkdir()
        self.machine.trust(self.machine.workspace, self.worker_folder)
        self.config = self.machine.dir / 'fleet.toml'
        self.config.write_text(f'version = 1\n[data]\ndir = "data"\n[runtimes.mux]\nprogram = "{fleet.parent}/runtime-mux"\n'
                               'default = true\n[runtimes.mux.places.local]\n')
        self.own = {'FLEET_CONFIG': str(self.config), 'RUNTIME_MUX_DATA_DIR': str(self.machine.dir / 'mux'),
                    'RUNTIME_MUX_SOCKET': 'delivery', 'XDG_RUNTIME_DIR': str(self.machine.dir / 'run')}

    def sh(self, command, **kwargs):
        return self.machine.sh(command, **self.own, **kwargs)

    def install(self, *args):
        script = shlex.quote(str(self.machine.repo / self.installer))
        if self.installer == 'install.ps1':
            return self.sh(' '.join(['pwsh -NoProfile -NonInteractive -File', script, *[PS_FLAGS.get(a, a) for a in args]]))
        return self.sh(' '.join([script, *args]))


class Delivery(NeedsFleet):
    """A real Fleet and a real worker Task that talks to VEGA."""

    def until(self, what, probe, timeout=90):
        end = time.monotonic() + timeout
        while not (found := probe()):
            if time.monotonic() > end:
                self.fail(f'{what}: {self.sh("fleet list task --json")[-3000:]}')
            time.sleep(.5)
        return found

    def get(self, name):
        return json.loads(self.sh(f'fleet get task {name}'))

    def briefed(self, name):
        self.until(f'{name} is not briefed', lambda: self.get(name).get('status', {}).get('phase') == 'Briefed')

    def test_a_workers_messages_reach_vega_and_only_what_matters_shows(self):
        out = self.install('--harness', 'claude', '--focus-screen')
        self.assertIn('fleet restart vega', out)
        log = (self.machine.dir / 'up.log').open('w')
        up = subprocess.Popen(['fleet', 'up'], env=self.machine.env(**self.own), stdout=log, stderr=log,
                              cwd=self.machine.dir)
        self.addCleanup(log.close)
        self.addCleanup(up.wait, 30)
        self.addCleanup(up.terminate)
        probe = self.machine.terminal('delivery', '')
        self.briefed('vega')
        uid = self.get('vega')['metadata']['uid']
        panes = probe.tmux('list-panes', '-a', '-F', '#{pane_id} #{window_name}').splitlines()
        vega = self.machine.terminal('delivery', next(p.split()[0] for p in panes if p.endswith(uid)))
        vega.see('Nothing running')
        self.assertNotIn('You are VEGA', vega.screen())

        worker = {'apiVersion': 'fleet/v1alpha1', 'kind': 'Task',
                  'metadata': {'name': 'fix-login', 'labels': {
                      'gateway.fleet.dev/parent': 'vega',
                      'gateway.fleet.dev/parent-uid': self.get('vega')['metadata']['uid']}},
                  'spec': {'harness': 'claude', 'brief': 'Wait.', 'workspace': [self.worker_folder.as_uri()], 'dispatch': True}}
        (self.machine.dir / 'worker.json').write_text(json.dumps(worker))
        self.sh(f'fleet apply -f {self.machine.dir / "worker.json"}')
        self.briefed('fix-login')
        before = len(self.machine.model.prompts)
        vega.say('SAYerror please')
        vega.see('API Error: 400')
        for fact in [{'kind': 'Question', 'id': 'q1', 'text': 'Which base branch, main or release?'},
                     {'kind': 'Comment', 'id': 'c1', 'text': 'SAYreply: half of the login page works'}]:
            self.sh(f'fleet declare fix-login --json {shlex.quote(json.dumps(fact))}')
        self.until('VEGA never heard its worker', lambda: any(
            'half of the login page works' in p for p in self.machine.model.prompts[before:]))
        screen = vega.see(r'needs you +fix-login +Which base branch, main or release\?[^❯]+Dispatched: fix-login',
                          absent=['working'])
        self.assertNotIn('half of the login page works', screen, 'a relayed message is hidden')
        self.assertIn('API Error: 400', screen, "a worker's turn keeps the error of the user's own")
        vega.say('SAYreply please')
        vega.see('Dispatched: fix-login', absent=['API Error', 'working'])
        for comment, shown, gone in [('SAYerror', 'a turn failed', 'no such text'),
                                     ('SAYreply', 'Dispatched: fix-login', 'a turn failed')]:
            fact = {'kind': 'Comment', 'id': f'c-{comment}', 'text': f'{comment} from the worker'}
            self.sh(f'fleet declare fix-login --json {shlex.quote(json.dumps(fact))}')
            vega.see(shown, absent=[gone, 'working'])
        def comment(name, text):
            fact = json.dumps({'kind': 'Comment', 'id': name, 'text': text})
            self.sh(f'fleet declare fix-login --json {shlex.quote(fact)}')

        comment('c-slow', 'SAYslow from the worker')
        vega.see('working')
        vega.say('SAYerror please')
        vega.see('API Error: 400', absent=['working'])
        before = len(self.machine.model.prompts)
        comment('c-last', 'SAYreply after the error')
        self.until('VEGA never heard its worker', lambda: len(self.machine.model.prompts) > before)
        time.sleep(3)
        self.assertIn('API Error: 400', vega.see('Dispatched: fix-login', absent=['working']),
                      'the error of a message typed over a worker turn stays')
        page = {'kind': 'Page', 'id': 'p1', 'severity': 'high', 'text': 'Checkout is down'}
        self.sh(f'fleet declare fix-login --json {shlex.quote(json.dumps(page))}')
        vega.see(r'PAGE +fix-login +Checkout is down')
        vega.key('C-o')
        vega.see('SAYreply after the error')


class Installer(NeedsFleet):
    def test_other_sessions_keep_their_screen_and_removal_is_complete(self):
        settings = self.machine.home / '.claude/settings.json'
        self.install('--harness', 'claude')
        self.assertNotIn('vega', settings.read_text() if settings.exists() else '', 'opt-in only')
        self.install('--focus-screen')
        self.install('--focus-screen')
        self.machine.open('other', self.worker_folder).see('Claude Code v')
        self.machine.open('mine', **self.own).see('manual mode on', absent=['Claude Code v'])
        self.install('--uninstall')
        self.assertNotIn('"vega', settings.read_text())
        self.machine.open('after', **self.own).see('Claude Code v')

    def test_uninstall_survives_a_half_removed_focus_screen(self):
        settings = self.machine.home / '.claude/settings.json'
        self.install('--harness', 'claude', '--focus-screen')
        self.sh('claude plugin uninstall vega-focus@vega --scope local')
        self.install('--uninstall')
        self.assertNotIn('"vega', settings.read_text(), 'the marketplace goes even when the mod went first')

    def test_uninstall_leaves_another_checkouts_focus_screen(self):
        settings = self.machine.home / '.claude/settings.json'
        self.install('--harness', 'claude', '--focus-screen')
        other = self.machine.dir / 'other'
        shutil.copytree(self.machine.repo / '.claude-plugin', other / '.claude-plugin')
        shutil.copytree(self.machine.repo / 'mods', other / 'mods')
        self.sh(f'claude plugin marketplace remove vega; claude plugin marketplace add {other}', cwd=other)
        out = self.install('--uninstall')
        self.assertIn('Removing the Task vega', out)
        self.assertIn(str(other), settings.read_text(), "another checkout's marketplace stays")


class InstallerPowerShell(Installer):
    installer = 'install.ps1'

    def setUp(self):
        if not shutil.which('pwsh'):
            self.skipTest('pwsh is not on PATH')
        super().setUp()


if __name__ == '__main__':
    unittest.main()
