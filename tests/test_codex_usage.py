"""Offline tests: no credentials, network, or OMP installation required."""

import importlib.util
from pathlib import Path
import subprocess
import sys
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'examples' / 'codex-usage.py'
spec = importlib.util.spec_from_file_location('codex_usage', SCRIPT)
usage = importlib.util.module_from_spec(spec)
spec.loader.exec_module(usage)


def report(amount, window='5h', key='primary'):
    return {'provider': 'openai-codex', 'limits': [{
        'id': f'openai-codex:{key}', 'window': {'id': window}, 'amount': amount,
    }]}


class CodexUsage(unittest.TestCase):
    def test_offline_cli(self):
        output = subprocess.check_output([sys.executable, SCRIPT, '--demo'], env={'PATH': ''}, text=True)
        self.assertIn('DEMO', output)
        self.assertIn('offline sample', output)
        self.assertEqual([line.split()[:2] for line in output.splitlines() if 'slot-' in line], [
            ['slot-03', '92%'], ['slot-01', '64%'], ['slot-04', '41%'], ['slot-02', '8%'],
        ])
        self.assertIn('4h 08m', output)
        self.assertIn('5d 05h', output)

    def test_live_never_falls_back_to_demo(self):
        proc = subprocess.run([sys.executable, SCRIPT], env={'PATH': ''}, capture_output=True, text=True)
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn('Check OMP', proc.stderr)
        self.assertEqual(proc.stdout, '')

    def test_stable_aliases_and_normalization(self):
        payload = {'reports': [report(dict(unit='percent', **amount)) for amount in [
            {'used': 89}, {'remaining': 11}, {'usedFraction': 0.89}, {'remainingFraction': 0.8},
        ]]}
        self.assertEqual([row[:2] for row in usage.ranked(payload)], [
            ('slot-04', 80), ('slot-01', 11), ('slot-02', 11), ('slot-03', 11),
        ])

    def test_unavailable_is_not_exhausted(self):
        payload = {'reports': [
            report({'unit': 'usd', 'remaining': 97, 'remainingFraction': 0.97}),
            report({'unit': 'percent'}), report({'unit': 'percent', 'used': 100}),
            report({'unit': 'percent', 'remaining': 70}, window='7d'),
            report({'unit': 'percent', 'remaining': 93}, key='spark:primary'),
            report({'unit': 'credits', 'remaining': 18}, key='spend-cap'),
            report({'unit': 'percent', 'used': -5}), report({'unit': 'percent', 'used': True}),
            {'provider': 'other', 'limits': []},
        ], 'accountsWithoutUsage': [{'provider': 'openai-codex'}]}
        rows = usage.ranked(payload)
        self.assertEqual(rows[0], ('slot-03', 0, 'N/A', None, 'N/A'))
        self.assertEqual(rows[3], ('slot-04', None, 'N/A', 70, 'N/A'))
        self.assertEqual([row[1] for row in rows[1:]], [None] * 8)

    def test_separate_windows_and_resets_ignore_identity(self):
        short = report({'unit': 'percent', 'remaining': 12}, key='secondary')
        week = report({'unit': 'percent', 'remaining': 92}, window='7d')
        short['limits'][0]['window']['resetsAt'] = 121000
        week['limits'][0]['window']['resetsAt'] = 90001000
        short['limits'] = week['limits'] + short['limits']
        short['metadata'] = {'email': 'not-for-display', 'accountId': 'private'}
        rows = usage.ranked({'generatedAt': 1000, 'reports': [short]})
        self.assertEqual(rows, [('slot-01', 12, '2m', 92, '1d 01h')])


if __name__ == '__main__':
    unittest.main()
