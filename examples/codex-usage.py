#!/usr/bin/env python3
"""Rank Codex plan quotas by 5h remaining. Aliases follow OMP report order, not routing priority."""

import argparse
import json
import os
import subprocess
import sys

PROVIDER = 'openai-codex'
COMMAND = ['omp', 'usage', '--provider', PROVIDER, '--json', '--redact']


def demo_snapshot():
    # Synthetic OMP UsageReports. All times are milliseconds since the epoch.
    now = 1800000000000

    def limit(key, window, used, minutes):
        return {
            'id': f'{PROVIDER}:{key}',
            'window': {'id': window, 'resetsAt': now + minutes * 60000},
            'amount': {'unit': 'percent', 'used': used, 'limit': 100},
        }

    reports = []
    for short, short_reset, week, week_reset in [
        (36, 79, 51, 3090), (92, 14, 78, 730), (8, 248, 23, 7515), (59, 162, 64, 1980),
    ]:
        reports.append({'provider': PROVIDER, 'limits': [
            limit('primary', '5h', short, short_reset),
            limit('secondary', '7d', week, week_reset),
        ]})
    return {'generatedAt': now, 'reports': reports}


def remaining(amount):
    if amount.get('unit') != 'percent':
        return None
    for field, scale in [('remaining', 100), ('used', 100), ('remainingFraction', 1), ('usedFraction', 1)]:
        value = amount.get(field)
        if type(value) in (int, float) and 0 <= value <= scale:
            left = scale - value if field.startswith('used') else value
            return round(left * 100 / scale, 6)
    return None


def reset_in(reset, now):
    if type(reset) is not int or type(now) is not int or reset <= now:
        return 'N/A'
    minutes = (reset - now + 59999) // 60000
    if minutes >= 1440:
        return f'{minutes // 1440}d {minutes % 1440 // 60:02}h'
    return f'{minutes // 60}h {minutes % 60:02}m' if minutes >= 60 else f'{minutes}m'


def ranked(snapshot):
    if not isinstance(snapshot, dict) or not isinstance(snapshot.get('reports'), list):
        raise ValueError('Expected OMP reports')
    rows = []
    for report in snapshot['reports'] + snapshot.get('accountsWithoutUsage', []):
        if report.get('provider') != PROVIDER:
            continue
        windows = {}
        for limit in report.get('limits', []):
            # Model-specific meters and spend caps are not account plan windows.
            if limit.get('id') not in ('openai-codex:primary', 'openai-codex:secondary'):
                continue
            window = limit.get('window') or {}
            key = window.get('id')
            if key in ('5h', '7d'):
                windows[key] = (remaining(limit.get('amount') or {}),
                                reset_in(window.get('resetsAt'), snapshot.get('generatedAt')))
        missing = (None, 'N/A')
        rows.append((f'slot-{len(rows) + 1:02}', *windows.get('5h', missing), *windows.get('7d', missing)))
    rows.sort(key=lambda row: row[1] if row[1] is not None else -1, reverse=True)
    return rows


def display(rows, demo):
    color = sys.stdout.isatty() and 'NO_COLOR' not in os.environ

    def percent(value):
        return 'N/A' if value is None else f'{value:g}%'

    print('\n  Codex usage' + ('  /  DEMO · offline sample' if demo else '  /  OMP'))
    print('  Highest 5h remaining first\n')
    print('  Alias     5h left              Reset in   7d left   Reset in')
    for alias, short, short_reset, week, week_reset in rows:
        filled = round(short / 10) if short is not None else 0
        bar = '━' * filled + '·' * (10 - filled) if short is not None else ' ' * 10
        if color and short is not None:
            shade = 114 if short >= 50 else 215 if short >= 20 else 210
            bar = f'\033[38;5;{shade}m{bar}\033[0m'
        print(f'  {alias}   {percent(short):>7}  {bar}   {short_reset:>7}   {percent(week):>7}   {week_reset:>8}')
    print('\n  Aliases follow report order. N/A = unavailable.')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--demo', action='store_true', help='use offline sample data; never invoke OMP')
    args = parser.parse_args()
    try:
        if args.demo:
            snapshot = demo_snapshot()
        else:
            result = subprocess.run(COMMAND, check=True, stdout=subprocess.PIPE,
                                    stderr=subprocess.DEVNULL, timeout=60)
            snapshot = json.loads(result.stdout)
        rows = ranked(snapshot)
    except (OSError, subprocess.SubprocessError):
        return 'Cannot get Codex usage. Check OMP installation and login, or use --demo.'
    except (ValueError, TypeError, AttributeError):
        return 'Unsupported OMP usage response. Check your OMP version.'
    if not rows:
        return 'No Codex accounts reported by OMP. Check login, or use --demo.'
    display(rows, args.demo)
    return 0


if __name__ == '__main__':
    sys.exit(main())
