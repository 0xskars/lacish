#!/usr/bin/env python3
"""Record Lacish's real TUI into screenshots and a short demo.

Run from the repository root after building target/release/lacish:
  python3 -m pip install -r scripts/requirements-media.txt
  cargo build --release --locked
  python3 scripts/record.py [--font /path/to/JetBrainsMono-Regular.ttf]

Prerequisites: Python 3.10+, pyte, Pillow, ffmpeg, and the release binary.
The script uses an isolated /tmp library and writes only site/media outputs.
"""
from __future__ import annotations

import argparse
import fcntl
import os
from pathlib import Path
import pty
import select
import shutil
import signal
import struct
import subprocess
import tempfile
import termios
import time

import pyte
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / 'target/release/lacish'
MEDIA = ROOT / 'site/media'
WIDTH, HEIGHT = 112, 30
BG = '#17191e'
FG = '#e7e5df'
AMBER = '#ffbc6b'
FPS = 8


def font_path(explicit: str | None) -> str:
    candidates = [explicit] if explicit else []
    candidates += [
        '/System/Library/Fonts/Menlo.ttc',
        '/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf',
        '/usr/share/fonts/truetype/liberation2/LiberationMono-Regular.ttf',
        '/usr/share/fonts/truetype/DejaVuSansMono.ttf',
    ]
    for candidate in candidates:
        if candidate and Path(candidate).is_file():
            return candidate
    raise SystemExit('No monospace font found; pass --font /path/to/monospace.ttf')


class TerminalScreen(pyte.Screen):
    """Keep DECSET 1049's transient child screen separate from the TUI."""

    def set_mode(self, *modes, **kwargs):
        if kwargs.get('private') and 1049 in modes:
            self.primary = self.buffer, self.cursor
            blank = pyte.Screen(self.columns, self.lines)
            self.buffer, self.cursor = blank.buffer, blank.cursor
        super().set_mode(*modes, **kwargs)

    def reset_mode(self, *modes, **kwargs):
        if kwargs.get('private') and 1049 in modes and hasattr(self, 'primary'):
            self.buffer, self.cursor = self.primary
        super().reset_mode(*modes, **kwargs)


class Capture:
    def __init__(self, cwd: Path, env: dict[str, str]):
        self.screen = TerminalScreen(WIDTH, HEIGHT)
        self.stream = pyte.ByteStream(self.screen)
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack('HHHH', HEIGHT, WIDTH, 0, 0))
            os.chdir(cwd)
            os.execve(str(BINARY), [str(BINARY)], env)
        self.closed = False

    def text(self) -> str:
        return '\n'.join(line.rstrip() for line in self.screen.display)

    def wait_for(self, *expected: str, timeout: float = 5) -> str:
        deadline = time.monotonic() + timeout
        while True:
            text = self.text()
            if all(token in text for token in expected):
                return text
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise RuntimeError(f'timed out waiting for {expected!r}:\n{text}')
            ready, _, _ = select.select([self.fd], [], [], remaining)
            if not ready:
                continue
            try:
                data = os.read(self.fd, 65536)
            except OSError as error:
                raise RuntimeError(f'PTY closed while waiting for {expected!r}') from error
            if not data:
                raise RuntimeError(f'PTY reached EOF while waiting for {expected!r}')
            self.stream.feed(data)

    def send(self, data: bytes, *expected: str) -> str:
        os.write(self.fd, data)
        return self.wait_for(*expected)

    def close(self):
        if self.closed:
            return
        self.closed = True
        if self.pid:
            try:
                os.kill(self.pid, signal.SIGTERM)
                os.waitpid(self.pid, 0)
            except ProcessLookupError:
                pass
        os.close(self.fd)


def color(value: str | None, default: str) -> str:
    if not value:
        return default
    if value.startswith('#') and len(value) == 7:
        return value.lower()
    try:
        number = int(value, 16)
        return f'#{(number >> 16) & 255:02x}{(number >> 8) & 255:02x}{number & 255:02x}'
    except ValueError:
        palette = {
            'black': '#15171c',
            'red': '#f28b82',
            'green': '#9bd7bd',
            'yellow': AMBER,
            'sky': '#83c4e8',
            'blue': '#9bbcff',
            'magenta': '#c5a3ff',
            'lilac': '#c5a3ff',
            'cyan': '#83d8d0',
            'mint': '#9bd7bd',
            'rose': '#f28b82',
            'amber': AMBER,
            'white': '#e9e8e3',
            'default': default,
        }
        return palette.get(value.lower(), default)


def render(screen: pyte.Screen, font: ImageFont.FreeTypeFont) -> Image.Image:
    cell_width = round(font.getlength('M'))
    cell_height = font.size + 4
    image = Image.new('RGB', (cell_width * WIDTH, cell_height * HEIGHT), BG)
    draw = ImageDraw.Draw(image)

    for y in range(HEIGHT):
        row = screen.buffer[y]
        for x in range(WIDTH):
            cell = row[x]
            fg = color(cell.fg, FG)
            bg = color(cell.bg, BG)
            if cell.reverse:
                fg, bg = bg, fg
            px, py = x * cell_width, y * cell_height
            if bg != BG:
                draw.rectangle(
                    (px, py, px + cell_width - 1, py + cell_height - 1),
                    fill=bg,
                )
            if cell.data != ' ':
                if cell.bold and fg == FG:
                    fg = '#fffaf0'
                draw.text((px, py - 1), cell.data, font=font, fill=fg)
    if not screen.cursor.hidden:
        x, y = screen.cursor.x * cell_width, screen.cursor.y * cell_height
        draw.rectangle((x, y, x + 1, y + cell_height - 1), fill=FG)
    return image


def fixtures(root: Path, env: dict[str, str]):
    studio = root / 'studio'
    market = root / 'shop'
    tools = root / 'tools'
    for directory in (studio, market, tools, root / 'Downloads'):
        directory.mkdir()

    invoice = tools / 'invoice-summary.sh'
    invoice.write_text('''#!/bin/sh
set -eu
project=$(cat project.txt)
awk -F, -v project="$project" '
    NR > 1 { count++; total += $2 }
    END {
        printf "Project: %s\\nInvoices: %d\\nTotal: $%.2f\\n", project, count, total
    }
' invoices.csv
''')
    invoice.chmod(0o755)

    inventory = tools / 'inventory-watch.sh'
    inventory.write_text('''#!/bin/sh
set -eu
awk -F, 'NR > 1 && $2 < 8 { printf "RESTOCK  %-18s %2d remaining\\n", $1, $2 }' stock.csv
''')
    inventory.chmod(0o755)
    refunds = tools / 'refund-review.sh'
    refunds.write_text('''#!/bin/sh
set -eu
awk -F, 'NR > 1 { count++; total += $2 } END { printf "Refunds to review: %d\\nAmount at risk: $%.2f\\n", count, total }' refunds.csv
''')
    refunds.chmod(0o755)
    archive = tools / 'brief-archive.sh'
    archive.write_text('''#!/bin/sh
set -eu
find briefs -maxdepth 1 -type f -name '*.approved' -print | sort
''')
    archive.chmod(0o755)
    catalog = tools / 'catalog-refresh.sh'
    catalog.write_text('''#!/bin/sh
set -eu
awk -F, 'NR > 1 && $3 == "draft" { print "REVIEW  " $1 ": " $2 }' catalog.csv
''')
    catalog.chmod(0o755)

    examples = [
        (studio, 'Invoice summary', 'finance:mint,monthly:sky',
         'Total the studio invoices.', 'Review at month-end.', invoice),
        (market, 'Invoice summary', 'finance:mint,wholesale:rose',
         'Total invoices for the wholesale account.', 'Check wholesale invoices before close.', invoice),
        (studio, 'Inventory watch', 'ops:sky,weekly:mint',
         'List low-stock materials.', 'Review before Monday.', inventory),
        (market, 'Refund review', 'support:rose,review:lilac',
         'Count outstanding refunds.', 'Check against settled orders.', refunds),
        (studio, 'Brief archive', 'cleanup:amber,monthly:sky',
         'List approved briefs.', 'Archive after client sign-off.', archive),
        (market, 'Catalog refresh', 'content:mint,release:sky',
         'List drafts in the catalog.', 'Review descriptions before launch.', catalog),
    ]

    (studio / 'project.txt').write_text('Northstar Studio\n')
    (studio / 'invoices.csv').write_text(
        'invoice,total\nINV-1042,128.50\nINV-1048,72.00\nINV-1051,249.50\n'
    )
    (market / 'project.txt').write_text('Harbor Goods\n')
    (market / 'invoices.csv').write_text('invoice,total\nINV-2081,315.00\nINV-2084,86.25\n')
    (studio / 'stock.csv').write_text('item,count\nPaper stock,14\nInk sets,6\n')
    (market / 'refunds.csv').write_text('order,amount\nHB-8821,32.00\nHB-8830,18.50\n')
    (studio / 'briefs').mkdir()
    (studio / 'briefs' / 'spring-launch.approved').write_text('Approved\n')
    (market / 'catalog.csv').write_text(
        'sku,name,status\nHG-44,Canvas tote,draft\nHG-47,Travel mug,ready\n'
    )

    for cwd, name, tags, description, note, script in examples:
        command = [
            str(BINARY), 'add', str(script), '-n', name, '-i', 'sh',
            '--cwd', str(cwd), '-d', description, '-t', tags,
            '--project', 'Northstar' if cwd == studio else 'Harbor Goods',
            '--project-color', 'sky' if cwd == studio else 'lilac',
            '--notes', note,
        ]
        subprocess.run(command, cwd=cwd, env=env, check=True, stdout=subprocess.DEVNULL)
    return market, invoice


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--font', help='monospace TTF/TTC path (for example JetBrains Mono)')
    args = parser.parse_args()
    if not BINARY.is_file():
        raise SystemExit('Build first: cargo build --release --locked')
    if not shutil.which('ffmpeg'):
        raise SystemExit('ffmpeg is required and must be on PATH')

    mono = ImageFont.truetype(font_path(args.font), 20)
    MEDIA.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='lacish-', dir='/tmp') as tmp:
        root = Path(tmp)
        env = {
            'LACISH_HOME': str(root / 'library'),
            'HOME': str(root),
            'PATH': '/usr/bin:/bin',
            'TERM': 'xterm-256color',
            'LANG': 'en_US.UTF-8',
            'COLORTERM': 'truecolor',
        }
        market, invoice = fixtures(root, env)
        session = Capture(root / 'Downloads', env)
        try:
            frames = []

            def hold(seconds: float, screenshot: str | None = None):
                if any(path in session.text() for path in ('/Users/', '/home/', str(ROOT))):
                    raise RuntimeError('Personal path found in terminal capture')
                image = render(session.screen, mono)
                if screenshot:
                    image.save(root / screenshot, optimize=True)
                frames.append((image, round(seconds * FPS)))

            session.wait_for('6 of 6', 'Invoice summary', 'Inventory watch', 'Refund review',
                             'Brief archive', 'Catalog refresh', 'Review at month-end.', 'F1 Help')
            hold(2.5, 'library.png')
            for i, key in enumerate(b'invoice', 1):
                session.send(bytes([key]), 'Search   ' + 'invoice'[:i])
                hold(0.25)
            session.wait_for('2 of 6', 'Northstar   …/studio')
            hold(1)
            session.send(b'\x1b[B', 'Harbor Goods   …/shop', 'Check wholesale invoices before close.')
            hold(1.75)
            detail = session.send(b'\t', 'Full preview', 'Project\n    Harbor Goods',
                                  f'Working directory\n    {market}', f'Script\n    {invoice}',
                                  f'Exact command\n    sh {invoice}', 'Tab  Back')
            print(detail.strip())
            hold(3, 'detail.png')
            session.send(b'\t', '2 of 6', 'Harbor Goods   …/shop', 'Absolute paths and exact command')
            hold(1.5)
            output = session.send(b'\r', 'Project: Harbor Goods\nInvoices: 2\nTotal: $401.25',
                                  'exit status: 0', 'Enter to return')
            print(output.strip())
            hold(4)
            session.send(b'\r', 'exit status: 0', '2 of 6', 'Harbor Goods   …/shop', 'F1 Help')
            hold(2)
            width, height = frames[0][0].size
            command = [
                'ffmpeg', '-hide_banner', '-loglevel', 'error', '-y',
                '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-s', f'{width}x{height}',
                '-r', str(FPS), '-i', 'pipe:0', '-an', '-c:v', 'libx264',
                '-preset', 'medium', '-crf', '17', '-pix_fmt', 'yuv420p',
                '-movflags', '+faststart', str(root / 'demo.mp4'),
            ]
            with subprocess.Popen(command, stdin=subprocess.PIPE) as process:
                for frame, count in frames:
                    data = frame.tobytes()
                    for _ in range(count):
                        process.stdin.write(data)
            if process.returncode:
                raise RuntimeError('ffmpeg failed to encode the demo')
            for name in ('library.png', 'detail.png', 'demo.mp4'):
                shutil.move(root / name, MEDIA / name)
        finally:
            session.close()
    print('Wrote site/media/library.png, detail.png, demo.mp4')


if __name__ == '__main__':
    main()
