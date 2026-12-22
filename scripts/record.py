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
import errno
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
            os.execve('/bin/sh', ['sh', 'examples/demo.sh'], env)

    def text(self) -> str:
        return '\n'.join(line.rstrip() for line in self.screen.display)

    def wait_for(self, *expected: str, timeout: float = 5) -> str:
        deadline = time.monotonic() + timeout
        while True:
            text = self.text()
            if all(token in text for token in expected) and not select.select([self.fd], [], [], 0.02)[0]:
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

    def close(self, finished: bool):
        try:
            if finished:
                os.write(self.fd, b'\x03')
                # macOS can block the slave's close until all output is read.
                while select.select([self.fd], [], [], 5)[0]:
                    try:
                        if not os.read(self.fd, 65536):
                            break
                    except OSError as error:
                        if error.errno != errno.EIO:  # Linux PTY EOF
                            raise
                        break
                else:
                    raise RuntimeError('Demo failed to exit')
                _, status = os.waitpid(self.pid, 0)
                self.pid = None
                if status:
                    raise RuntimeError(f'Demo exited with status {status}')
        finally:
            os.close(self.fd)
            if self.pid:
                os.killpg(self.pid, signal.SIGKILL)
                os.waitpid(self.pid, 0)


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
    with tempfile.TemporaryDirectory(prefix='l-', dir='/tmp') as tmp:
        root = Path(tmp)
        env = {
            'TMPDIR': str(root),
            'HOME': str(root),
            'PATH': '/usr/bin:/bin',
            'TERM': 'xterm-256color',
            'LANG': 'en_US.UTF-8',
            'COLORTERM': 'truecolor',
        }
        session = Capture(ROOT, env)
        finished = False
        try:
            frames = []

            def hold(seconds: float, screenshot: str | None = None):
                if any(marker in session.text() for marker in ('/Users/', '/home/', '/var/folders/', str(ROOT), '@', 'sk-')):
                    raise RuntimeError('Possible personal data in terminal capture')
                image = render(session.screen, mono)
                if screenshot:
                    image.save(root / screenshot, optimize=True)
                frames.append((image, round(seconds * FPS)))

            session.wait_for('6 of 6', 'Codex usage', 'Git status', 'Staged diff', 'Find routes',
                             'Untracked files', 'omp usage --provider openai-codex', 'F1 Help')
            workspace, = root.glob('lacish.*')
            examples = workspace / 'examples'
            hold(2.5, 'library.png')
            for i, key in enumerate(b'codex', 1):
                session.send(bytes([key]), 'Search   ' + 'codex'[:i])
                hold(0.25)
            session.wait_for('Search   codex', 'OMP   …/examples', '#quota #demo')
            hold(1.5)
            session.send(b'\t', 'Full preview', f'Working directory\n    {examples}',
                         f'Exact command\n    python3 {examples}/codex-usage.py --demo', 'Tab  Back')
            hold(3.5, 'detail.png')
            session.send(b'\t', 'Search   codex', 'OMP   …/examples', 'Absolute paths and exact command')
            hold(1.5)
            session.send(b'\r', 'DEMO · offline sample', 'slot-03', '92%', 'slot-02', '8%',
                         'exit status: 0', 'Enter to return')
            hold(6)
            session.send(b'\r', 'exit status: 0', 'Search   codex', 'F1 Help')
            hold(2)
            session.send(b'\x1b', '6 of 6', 'Git status', 'F1 Help')
            hold(1.5)
            finished = True
        finally:
            session.close(finished)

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
    print('Wrote site/media/library.png, detail.png, demo.mp4')


if __name__ == '__main__':
    main()
