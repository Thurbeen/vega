"""VEGA's logo files: one drawing, still and animated, and the README shows it."""
import re
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BRAND = ROOT / 'brand'
PAIRS = {'vega-mark.svg': 'vega-mark-animated.svg', 'vega-logo.svg': 'vega-logo-animated.svg'}
STILL_ONLY = ('vega-mark-small.svg', 'vega-mark-mono.svg')
SVG = '{http://www.w3.org/2000/svg}'


def drawing(name):
    return ET.fromstring((BRAND / name).read_text(encoding='utf-8'))


def at_rest(root):
    for parent in list(root.iter()):
        for child in list(parent):
            if child.tag == SVG + 'style' or child.get('data-a') == 'pulse':
                parent.remove(child)
    for element in root.iter():
        element.attrib.pop('data-a', None)
        element.attrib.pop('style', None)
        element.text = (element.text or '').strip()
        element.tail = (element.tail or '').strip()
    return ET.tostring(root)


class Brand(unittest.TestCase):
    def test_every_file_is_a_drawing_that_loads_nothing_from_outside(self):
        for name in (*PAIRS, *PAIRS.values(), *STILL_ONLY):
            with self.subTest(name):
                text = (BRAND / name).read_text(encoding='utf-8')
                self.assertEqual(drawing(name).tag, SVG + 'svg')
                for loader in ('href', 'url(', '@import', '<script', '<foreignObject'):
                    self.assertNotIn(loader, text)

    def test_an_animated_file_ends_on_its_still_file(self):
        for still, animated in PAIRS.items():
            with self.subTest(animated):
                self.assertIn('data-a=', (BRAND / animated).read_text(encoding='utf-8'))
                self.assertEqual(at_rest(drawing(animated)), at_rest(drawing(still)))

    def test_an_animated_file_stays_still_under_reduced_motion(self):
        for animated in PAIRS.values():
            with self.subTest(animated):
                style = drawing(animated).find(SVG + 'style').text
                self.assertRegex(style, r'@media \(prefers-reduced-motion:\s*reduce\)\{\[data-a\]\{animation:none\}\}')
                self.assertRegex(style, r'\[data-a=pulse\]\{opacity:0')

    def test_a_still_file_does_not_move(self):
        for name in (*PAIRS, *STILL_ONLY):
            with self.subTest(name):
                text = (BRAND / name).read_text(encoding='utf-8')
                self.assertNotIn('data-a', text)
                self.assertNotIn('<style', text)

    def test_the_one_colour_mark_takes_the_colour_of_its_text(self):
        colours = set(re.findall(r'(?:fill|stroke)="([^"]+)"', (BRAND / 'vega-mark-mono.svg').read_text(encoding='utf-8')))
        self.assertEqual(colours, {'none', 'currentColor'})

    def test_the_readme_opens_with_the_logo(self):
        head = (ROOT / 'README.md').read_text(encoding='utf-8').split('\n## ')[0]
        self.assertIn('<img src="brand/vega-logo-animated.svg" alt="VEGA logo"', head)


if __name__ == '__main__':
    unittest.main()
