"""VEGA's logo files: the family set, still and animated, and where VEGA shows it."""
import re
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BRAND = ROOT / 'brand'
GROUNDS = ('light', 'dark')
PAIRS = {f'{kind}-{ground}.svg': f'{kind}-animated-{ground}.svg' for kind in ('mark', 'logo') for ground in GROUNDS}
STILL_ONLY = ('mark-mono.svg', 'icon.svg')
DRAWINGS = (*PAIRS, *PAIRS.values(), *STILL_ONLY)
SHOWN_ONLY_IN_MOTION = {'lit', 'turn', 'pulse'}
SVG = '{http://www.w3.org/2000/svg}'
RULES = 'https://github.com/Thurbeen/thurbeen.github.io/blob/main/brand/README.md'


def drawing(name):
    return ET.fromstring((BRAND / name).read_text(encoding='utf-8'))


def at_rest(root):
    for parent in list(root.iter()):
        for child in list(parent):
            if child.tag == SVG + 'style' or SHOWN_ONLY_IN_MOTION & set(child.get('class', '').split()):
                parent.remove(child)
    for element in root.iter():
        element.attrib.pop('class', None)
        element.text = (element.text or '').strip()
        element.tail = (element.tail or '').strip()
    return ET.tostring(root)


class Brand(unittest.TestCase):
    def test_the_folder_holds_the_set_of_the_family_and_nothing_else(self):
        self.assertEqual({path.name for path in BRAND.iterdir()}, {*DRAWINGS, 'icon.png', 'README.md'})

    def test_every_file_is_a_drawing_that_loads_nothing_from_outside(self):
        for name in DRAWINGS:
            with self.subTest(name):
                text = (BRAND / name).read_text(encoding='utf-8')
                self.assertEqual(drawing(name).tag, SVG + 'svg')
                for loader in ('href', 'url(', '@import', '<script', '<foreignObject'):
                    self.assertNotIn(loader, text)

    def test_an_animated_file_rests_on_its_still_file(self):
        for still, animated in PAIRS.items():
            with self.subTest(animated):
                self.assertEqual(at_rest(drawing(animated)), at_rest(drawing(still)))

    def test_an_animated_file_moves_only_for_a_reader_who_accepts_motion(self):
        for animated in PAIRS.values():
            with self.subTest(animated):
                style = drawing(animated).find(SVG + 'style').text
                moving = style[style.index('@media (prefers-reduced-motion:no-preference){'):style.index('@keyframes')]
                self.assertIn('animation:', moving)
                self.assertNotIn('animation:', style.replace(moving, ''))
                self.assertIn('.lit,.turn,.pulse{opacity:0}', style)

    def test_a_still_file_does_not_move(self):
        for name in (*PAIRS, *STILL_ONLY):
            with self.subTest(name):
                text = (BRAND / name).read_text(encoding='utf-8')
                self.assertNotIn('<style', text)
                self.assertNotIn('class=', text)

    def test_the_name_is_drawn_and_not_typed(self):
        for name in DRAWINGS:
            with self.subTest(name):
                self.assertNotIn('<text', (BRAND / name).read_text(encoding='utf-8'))

    def test_only_the_icon_has_a_plate(self):
        for name in DRAWINGS:
            with self.subTest(name):
                plated = '<rect width="64" height="64" rx="14"' in (BRAND / name).read_text(encoding='utf-8')
                self.assertEqual(plated, name == 'icon.svg')

    def test_the_one_colour_mark_takes_the_colour_of_its_text(self):
        colours = set(re.findall(r'(?:fill|stroke)="([^"]+)"', (BRAND / 'mark-mono.svg').read_text(encoding='utf-8')))
        self.assertEqual(colours, {'none', 'currentColor'})

    def test_the_readme_opens_with_the_logo_for_the_ground_and_stillness_of_the_reader(self):
        head = (ROOT / 'README.md').read_text(encoding='utf-8').split('\n## ')[0]
        for source in (
            '<source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="brand/logo-dark.svg">',
            '<source media="(prefers-reduced-motion: reduce)" srcset="brand/logo-light.svg">',
            '<source media="(prefers-color-scheme: dark)" srcset="brand/logo-animated-dark.svg">',
            '<img src="brand/logo-animated-light.svg" alt="VEGA logo"',
        ):
            self.assertIn(source, head)

    def test_the_window_shows_the_icon_of_the_set(self):
        self.assertEqual((ROOT / 'window' / 'icons' / 'icon.png').read_bytes(), (BRAND / 'icon.png').read_bytes())

    def test_the_folder_says_where_the_rules_are(self):
        self.assertIn(RULES, (BRAND / 'README.md').read_text(encoding='utf-8'))


if __name__ == '__main__':
    unittest.main()
