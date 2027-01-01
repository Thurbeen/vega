"""The film of VEGA: its story, its words for people who cannot see it, and how it is recorded again."""
import json
import os
import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEMO = ROOT / 'scripts/demo'
MEDIA = 'https://github.com/Thurbeen/vega/releases/download/media/'
LONGEST_CAPTION = 60


def story():
    return json.loads((DEMO / 'story.json').read_text(encoding='utf-8'))


class Demo(unittest.TestCase):
    def test_the_film_lasts_as_long_as_the_pages_say(self):
        filmed = sum(shot['seconds'] for scene in story()['scenes'] for shot in scene['shots'])
        seconds = filmed / story()['speed']
        self.assertEqual(seconds, 50)
        for page in ('README.md', 'docs/demo.md'):
            self.assertIn(f'{seconds:.0f} seconds', (ROOT / page).read_text(encoding='utf-8'), page)

    def test_every_shot_has_a_caption_that_fits_on_one_line(self):
        for scene in story()['scenes']:
            for shot in scene['shots']:
                self.assertTrue(0 < len(shot['caption']) <= LONGEST_CAPTION, shot)

    def test_the_description_tells_every_scene_with_its_captions(self):
        words = ' '.join((ROOT / 'docs/demo.md').read_text(encoding='utf-8').split())
        for scene in story()['scenes']:
            self.assertIn(scene['title'], words)
            for shot in scene['shots']:
                self.assertIn(shot['caption'], words)

    def test_a_worker_follows_one_that_started_before_it(self):
        started = []
        for worker in story()['workers']:
            if 'lead' in worker:
                self.assertIn(worker['lead'], started, worker['name'])
            started.append(worker['name'])
        self.assertTrue(any('lead' in worker for worker in story()['workers']))

    def test_the_story_names_nothing_outside_itself(self):
        texts = [path.read_text(encoding='utf-8') for path in DEMO.rglob('*') if path.suffix in {'.json', '.md', '.html'}]
        self.assertTrue(texts)
        for text in texts:
            self.assertEqual(re.findall(r'/home/|/Users/|@[\w-]+\.\w+|\b\d{1,3}(?:\.\d{1,3}){3}\b', text), [])

    def test_the_pages_link_the_film_at_the_address_that_stays(self):
        for page in ('README.md', 'docs/demo.md'):
            text = (ROOT / page).read_text(encoding='utf-8')
            self.assertIn(MEDIA + 'vega-tour.mp4', text, page)
            self.assertNotIn('vega-demo.', text, page)

    def test_the_recorder_names_what_is_missing_before_it_starts(self):
        ran = subprocess.run(['/bin/bash', str(DEMO / 'record.sh'), '--check'], text=True, capture_output=True, timeout=60,
                             env={**os.environ, 'PATH': '/nonexistent'})
        self.assertEqual(ran.returncode, 2, ran.stdout + ran.stderr)
        self.assertIn('missing: ', ran.stderr)
