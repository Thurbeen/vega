"""VEGA's logo files: the family set, still and animated, and where VEGA shows it."""
import math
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
PNG_RGBA = 6
ANDROID = ROOT / 'android' / 'src' / 'main' / 'res'
ANDROID_NAME = '{http://schemas.android.com/apk/res/android}'
SAFE_RADIUS_DP = 33
RULES_HOME = '(https://github.com/Thurbeen/thurbeen.github.io)'
RULES_FILE = '`brand/README.md`'


def drawing(name):
    return ET.fromstring((BRAND / name).read_text(encoding='utf-8'))


def svg_paths(name):
    def colour(value):
        return {None: None, 'none': None, 'currentColor': '#ffffff'}.get(value, value)
    return [
        (path.get('d'), colour(path.get('fill')), colour(path.get('stroke')), path.get('stroke-width'))
        for path in drawing(name).iter(SVG + 'path')
    ]


def android_paths(name):
    parts = ('pathData', 'fillColor', 'strokeColor', 'strokeWidth')
    root = ET.parse(ANDROID / 'drawable' / f'{name}.xml').getroot()
    return [tuple(path.get(ANDROID_NAME + part) for part in parts) for path in root.iter('path')]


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

    def test_the_android_app_draws_the_icon_and_the_one_colour_mark_of_the_set(self):
        for name, source in (('mark', 'icon.svg'), ('mark_mono', 'mark-mono.svg'), ('notice', 'mark-mono.svg')):
            with self.subTest(name):
                self.assertEqual(android_paths(name), svg_paths(source))
        plate = drawing('icon.svg').find(SVG + 'rect').get('fill')
        look = (ANDROID / 'values' / 'look.xml').read_text(encoding='utf-8')
        self.assertIn(f'<color name="plate">{plate}</color>', look)

    def test_the_android_mark_stays_inside_every_launcher_shape(self):
        root = ET.parse(ANDROID / 'drawable' / 'mark.xml').getroot()
        group = root.find('group')
        units_per_dp = float(root.get(ANDROID_NAME + 'viewportWidth')) / 108
        centre = float(root.get(ANDROID_NAME + 'viewportWidth')) / 2
        moved = [float(group.get(ANDROID_NAME + 'translate' + axis)) for axis in 'XY']
        for path in group.iter('path'):
            half_a_line = float(path.get(ANDROID_NAME + 'strokeWidth', 0)) / 2
            numbers = [float(n) for n in re.findall(r'[\d.]+', path.get(ANDROID_NAME + 'pathData'))]
            for x, y in zip(numbers[::2], numbers[1::2]):
                reach = math.dist((x + moved[0], y + moved[1]), (centre, centre)) + half_a_line
                self.assertLess(reach, SAFE_RADIUS_DP * units_per_dp)

    def test_the_icon_is_a_square_of_256_with_transparency_as_the_window_build_needs(self):
        header = (BRAND / 'icon.png').read_bytes()[:26]
        self.assertEqual(header[:8], b'\x89PNG\r\n\x1a\n')
        width, height = (int.from_bytes(header[at:at + 4], 'big') for at in (16, 20))
        bit_depth, colour_type = header[24], header[25]
        self.assertEqual((width, height, bit_depth, colour_type), (256, 256, 8, PNG_RGBA))

    def test_ci_runs_this_test_when_what_it_reads_changes(self):
        workflow = (ROOT / '.github' / 'workflows' / 'ci.yml').read_text(encoding='utf-8')
        gate = workflow[workflow.index('            gate:\n'):workflow.index('            docs:\n')]
        for watched in ('brand/**', 'README.md', 'window/icons/**', 'android/src/main/res/**', 'tests/**'):
            self.assertIn(f"- '{watched}'", gate)

    def test_the_folder_says_where_the_rules_are(self):
        guide = (BRAND / 'README.md').read_text(encoding='utf-8')
        self.assertIn(RULES_HOME, guide)
        self.assertIn(RULES_FILE, guide)


if __name__ == '__main__':
    unittest.main()
