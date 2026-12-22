"""Exercise the real binary and a foreground child on an isolated POSIX PTY."""

import fcntl
import json
import os
from pathlib import Path
import pty
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time

import pyte


BINARY = Path(sys.argv[1] if len(sys.argv) > 1 else 'target/debug/lacish').resolve(strict=True)
WIDTH, HEIGHT = 148, 30
ESC, ENTER, TAB = b'\x1b', b'\r', b'\t'
CLEAR, SAVE, EDIT, NEW, DELETE = b'\x15', b'\x13', b'\x05', b'\x0e', b'\x04'
SCRIPT = '''set -eu
[ -t 0 ] && [ -t 1 ] && [ -t 2 ] || exit 98
echo started >> "$LOGFILE"
printf 'config=%s args=<%s><%s>\\n' "$(cat ./config.toml)" "$1" "$2"
echo 'stderr connected' >&2
printf 'Your input #%s: ' "$(wc -l < "$LOGFILE" | tr -d ' ')"
read -r answer
printf 'received=%s\\n' "$answer"
if [ "$answer" = fail ]; then stty -echo; exit 7; fi
'''


class TerminalScreen(pyte.Screen):
    """pyte doesn't swap buffers for DECSET 1049. Keep the shell screen separate."""

    def set_mode(self, *modes, **kwargs):
        if kwargs.get('private') and 1049 in modes:
            self.primary = self.buffer, self.cursor
            blank = pyte.Screen(self.columns, self.lines)
            self.buffer, self.cursor = blank.buffer, blank.cursor
        super().set_mode(*modes, **kwargs)

    def reset_mode(self, *modes, **kwargs):
        if kwargs.get('private') and 1049 in modes:
            self.buffer, self.cursor = self.primary
        super().reset_mode(*modes, **kwargs)


class Session:
    def __init__(self, cwd, env, width=WIDTH, height=HEIGHT):
        self.screen = TerminalScreen(width, height)
        self.stream = pyte.ByteStream(self.screen)
        self.pid, self.fd = pty.fork()
        if not self.pid:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack('HHHH', height, width, 0, 0))
            os.chdir(cwd)
            os.execve('/bin/sh', ['/bin/sh', '-c', '''
                # This non-interactive supervisor shares the foreground process
                # group. Catch SIGINT here; exec resets it for Lacish and its child.
                trap ':' INT
                initial=$(stty -g)
                before=$PWD
                "$LACISH" || exit 81
                [ "$(stty -g)" = "$initial" ] || exit 82
                [ "$before" = "$PWD" ] || exit 83
                echo RESTORED
            '''], env)

    def resize(self, width, height):
        self.screen.resize(lines=height, columns=width)
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack('HHHH', height, width, 0, 0))

    def expect(self, *texts, keys=b'', absent=(), settle=True):
        if keys:
            os.write(self.fd, keys)
        deadline = time.monotonic() + 6
        while True:
            screen = '\n'.join(s.rstrip() for s in self.screen.display)
            if all(text in screen for text in texts) and not any(s in screen for s in absent):
                # An early draw can still contain the previous footer. Drain
                # split PTY writes before sending keys to the next mode.
                if not settle or not select.select([self.fd], [], [], 0.01)[0]:
                    return screen
            left = deadline - time.monotonic()
            if left <= 0 or not select.select([self.fd], [], [], left)[0]:
                raise AssertionError(f'Expected {texts} in:\n{screen}')
            data = os.read(self.fd, 65536)
            if not data:
                raise AssertionError(f'Unexpected EOF waiting for {texts}:\n{screen}')
            self.stream.feed(data)

    def close(self):
        self.expect('RESTORED', keys=b'\x03', settle=False)
        _, status = os.waitpid(self.pid, 0)
        self.pid = None
        assert status == 0, status
        print('RESTORED termios and parent cwd')

    def cleanup(self):
        if self.pid:
            os.killpg(self.pid, signal.SIGKILL)
            os.waitpid(self.pid, 0)
        os.close(self.fd)


def smoke(root):
    core, edge, launch = (root / name for name in ('core api', 'edge api', 'Downloads'))
    script = core / 'tools' / 'check build.sh'
    script.parent.mkdir(parents=True)
    edge.mkdir()
    launch.mkdir()
    script.write_text(SCRIPT)
    (core / 'config.toml').write_text('CORE')
    (edge / 'config.toml').write_text('EDGE')
    log = root / 'runs'
    env = dict(HOME=str(root), PATH='/bin:/usr/bin', TERM='xterm-256color', LANG='en_US.UTF-8',
               LACISH_HOME=str(root / 'library'), LACISH=str(BINARY), LOGFILE=str(log))
    t = Session(launch, env, 52, 17)
    try:
        t.expect('No saved scripts', 'Ctrl+N')
        t.resize(44, 13)
        t.expect('Resize to at least')
        t.resize(WIDTH, HEIGHT)
        t.expect('No saved scripts', 'Add your first reference')
        t.close()
    finally:
        t.cleanup()
    for label, options, cwd in [('Core', [], core), ('Edge', ['--cwd', str(edge)], edge)]:
        args = [BINARY, 'add', script.relative_to(core), '-n', 'Check build', '-i', 'sh',
                '-d', 'Check target platform', '-t', 'ci,build', '--project', label,
                *options, '--', '--target', 'Linux arm64']
        output = subprocess.check_output(args, cwd=core, env=env, text=True)
        assert f'Cwd: {cwd}\n' in output and str(script) in output, output

    t = Session(launch, env)
    try:
        t.expect('Lacish', '2 of 2')
        t.expect('No matches', keys=b'zzzzzz')
        t.expect('Search   check build', 'Core   …/core api', 'Edge …/edge api', '$ sh',
                 'Linux arm64', keys=CLEAR + b'check build')
        t.expect('Full preview', str(core), str(script), 'Exact command', keys=TAB)
        t.expect('Lacish', 'Core   …/core api', keys=TAB)
        assert not log.exists(), 'Preview executed the script'
        runs = [('CORE', core, 'yes', 0), ('EDGE', edge, 'ok', 0), ('EDGE', edge, 'fail', 7)]
        for n, (config, folder, answer, status) in enumerate(runs, 1):
            if answer == 'ok':
                t.expect('Edge   …/edge api', keys=ESC + b'[B')
            line = f'config={config} args=<--target><Linux arm64>'
            t.expect(line, 'stderr connected', f'Your input #{n}:', keys=ENTER)
            t.expect(f'received={answer}\n\n[lacish] exit status: {status}  |  Enter to return', keys=answer.encode() + ENTER)
            print(f'{line} stderr connected; received={answer}; exit status: {status}')
            t.expect('Lacish', f'   …/{folder.name}', keys=ENTER)
        t.expect('Your input #4:', keys=ENTER)
        t.expect('signal: 2', 'Enter to return', keys=b'\x03')
        t.expect('Lacish', 'Edge   …/edge api', keys=ENTER)
        print('Ctrl+C interrupted child; returned to filtered results')

        moved = edge.rename(root / 'relocated')
        t.expect('Not run. Working directory', 'Edit reference', keys=ENTER)
        t.expect('Saved reference', 'Edge   …/relocated', keys=CLEAR + os.fsencode(moved) + SAVE)
        new_script = script.rename(script.with_name('moved.sh'))
        t.expect('Not run. Script', 'Edit reference', keys=ENTER)
        t.expect('Saved reference', 'moved.sh', keys=CLEAR + os.fsencode(new_script) + SAVE)
        assert log.read_text().splitlines() == ['started'] * 4
        print('Missing cwd + script blocked; both repaired in place; no extra launches')
        t.expect('config=EDGE', 'Your input #5:', keys=ENTER)
        t.expect('received=repaired\n\n[lacish] exit status: 0  |  Enter to return', keys=b'repaired' + ENTER)
        t.expect('Lacish', '2 of 2', keys=ENTER)
        t.expect('Edit reference', 'Labels', keys=b'\x0c')
        t.expect('#audit', 'Edge   …/relocated', keys=CLEAR + b'audit:rose' + SAVE)
        t.expect('Edit reference', 'Project', keys=b'\x10')
        t.expect('Saved reference', 'West   …/relocated', keys=CLEAR + b'West' + TAB + b'sky' + SAVE)
        t.expect('Edit reference', 'Notes', keys=b'\x0f')
        t.expect('Saved reference', 'Review / warnings', keys=b'Review' + ESC + b'OQwarnings' + SAVE)

        t.expect('New reference', str(launch), keys=NEW)
        t.expect('Unmatched quote', keys=b'Example' + TAB + os.fsencode(new_script) + TAB * 2 + b'sh' + TAB + b"'open" + SAVE)
        t.expect('3 of 3', 'Example', keys=CLEAR + b"'two words'" + SAVE)
        t.expect('Edit reference', keys=EDIT)
        t.expect('Saved reference', 'Renamed', keys=CLEAR + b'Renamed' + SAVE)
        t.expect('Remove selected reference', keys=DELETE)
        t.expect('3 of 3', 'Ctrl+E Edit', keys=b'n')
        t.expect('Remove selected reference', keys=DELETE)
        t.expect('2 of 2', 'Reference removed', keys=b'y')
        assert new_script.read_text() == SCRIPT
        print('Keyboard add/edit, invalid quotes, delete cancel/confirm: original intact')
        t.close()
    finally:
        t.cleanup()

    t = Session(launch, env)
    try:
        t.expect('Lacish', '2 of 2')
        t.expect('1 of 2', 'West   …/relocated', '#audit', 'moved.sh', keys=b'chck west audit warnings')
        t.expect('Full preview', str(new_script), str(moved), 'Review', 'warnings', keys=TAB)
        t.expect('Lacish', '1 of 2', keys=ESC)
        t.expect('Edit reference', keys=EDIT)
        t.expect('1 of 2', 'Ctrl+E Edit', keys=ESC)
        t.expect('Edit reference', 'Notes', keys=b'\x0f')
        t.expect('Saved reference', 'West   …/relocated', keys=CLEAR + SAVE)
        t.expect('Edit reference', 'Labels', keys=b'\x0c')
        t.expect('Saved reference', 'West   …/relocated', keys=CLEAR + SAVE)
        records = json.loads((root / 'library' / 'entries.json').read_text())
        assert records[0]['project'] == 'Core' and records[0]['tags'] == 'ci,build'
        assert records[1]['project_color'] == 'sky' and not records[1]['tags'] and not records[1]['notes']
        t.expect('1 of 2', 'West   …/relocated', keys=b'west relocated')
        t.expect('Remove selected reference', keys=DELETE)
        t.expect('Reference removed', '0 of 1', keys=b'y')
        t.expect('1 of 1', 'Core   …/core api', keys=CLEAR)
        assert new_script.is_file()
        t.close()
    finally:
        t.cleanup()
    print('PASS: persisted edits and fuzzy lookup in a fresh session without history')


def shared_leaf(root):
    launch = root / 'Downloads'
    launch.mkdir()
    script = root / ('long folder ' * 8) / 'same name.sh'
    script.parent.mkdir()
    script.write_text('cat config.toml; printf " args=%s" "$#"')
    env = dict(HOME=str(root), PATH='/usr/bin:/bin', TERM='xterm-256color',
               LACISH_HOME=str(root / 'library'), LACISH=str(BINARY), NO_COLOR='1')
    for site in ('west', 'east'):
        cwd = root / site / 'src'
        cwd.mkdir(parents=True)
        (cwd / 'config.toml').write_text(f'loaded={site}')
        subprocess.check_output([BINARY, 'add', script, '-n', 'Report', '-i', 'sh',
                                 '--notes', 'line\n' * 18 + 'Last line'], cwd=cwd, env=env)
    t = Session(launch, env, 80, 24)
    try:
        t.expect('> Report', '…/west/src', '…/east/src')
        t.expect('Full preview', 'Exact command', 'PgUp/Dn', keys=TAB)
        t.expect('Last line', keys=(ESC + b'[6~') * 10)
        t.expect('Lacish', '…/west/src', keys=TAB)
        t.expect('Lacish', '…/east/src', keys=ESC + b'[B')
        t.expect('loaded=east args=0', 'exit status: 0', keys=ENTER)
        t.expect('Lacish', keys=ENTER)
        t.expect('loaded=west args=0', 'exit status: 0', keys=ESC + b'[A' + ENTER)
        t.expect('Lacish', keys=ENTER)
        t.close()
    finally:
        t.cleanup()
    print('PASS: monochrome, same leaf, long path, long notes, two configs, no metadata in argv')


def demo(width, height):
    project = Path(__file__).resolve().parents[1]
    fixture = tempfile.TemporaryDirectory(prefix='l-', dir='/tmp')
    root = Path(fixture.name).resolve()
    launcher = root / 'demo-launcher'
    launcher.write_text('#!/bin/sh\nexec sh "$DEMO_SCRIPT"\n')
    launcher.chmod(0o755)
    env = dict(PATH='/usr/bin:/bin', LANG='en_US.UTF-8', TERM='xterm-256color',
               LACISH=str(launcher), LACISH_BIN=str(BINARY), TMPDIR=str(root),
               HOME=str(root), LACISH_HOME=str(root / 'original'),
               DEMO_SCRIPT=str(project / 'examples/demo.sh'))
    t = Session(project, env, width, height)
    try:
        t.expect('Lacish', '6 of 6', 'Codex usage', 'omp usage --provider')
        workspace, = root.glob('lacish.*')
        t.expect('Search   codex', 'Codex usage', '#quota #demo', 'OMP   …/examples', keys=b'codex')
        full = t.expect('Full preview', 'Exact command', 'Working directory', keys=TAB)
        preview = ''.join(row.strip() for row in full.splitlines())
        assert str(workspace / 'examples') in preview, full
        if '--demo' not in preview:
            full = t.expect('--demo', keys=ESC + b'[6~')
            preview = ''.join(row.strip() for row in full.splitlines())
        assert f'python3 {workspace}/examples/codex-usage.py --demo' in preview, full
        t.expect('Lacish', 'Search   codex', '#quota #demo', keys=TAB)
        output = t.expect('DEMO', '5h left', '7d left', 'exit status: 0', 'Enter to return', keys=ENTER)
        assert [row.split()[:2] for row in output.splitlines() if row.strip().startswith('slot-')] == [
            ['slot-03', '92%'], ['slot-01', '64%'], ['slot-04', '41%'], ['slot-02', '8%'],
        ], output
        t.expect('Lacish', 'Search   codex', keys=ENTER)
        t.expect('Search   git status', '2 of 6', keys=CLEAR + b'git status')
        for folder, target, label, note, branch, status in [
            ('api', 'Server   …/api', '#api', 'Inspect staged changes.', 'feature/health', 'A  routes.py'),
            ('web', 'Client   …/web', '#web', 'Inspect new files.', 'fix/navigation', '?? index.html'),
        ]:
            t.expect(target, label, note, 'Git status', keys=ESC + b'[B' if folder == 'web' else b'')
            full = t.expect('Full preview', 'Exact command', keys=TAB)
            if 'Labels' not in full:
                t.expect('Labels', note, keys=(ESC + b'[6~') * 2)
            preview = ''.join(row.strip() for row in full.splitlines())
            assert str(workspace / 'examples/git-status.sh') in preview and str(workspace / folder) in preview, full
            t.expect('Lacish', target, keys=TAB)
            t.expect('Keyboard help', 'Ctrl+O', keys=ESC + b'OP')
            t.expect('Lacish', target, keys=ESC)
            t.resize(64, 19)
            t.expect('Full paths and command', 'Lacish', target, absent=('WORKING DIRECTORY',))
            t.resize(max(80, width), max(24, height))
            t.expect('WORKING DIRECTORY', target, label, note, 'F1 Help')
            if width < 80 or height < 24:
                t.resize(width, height)
                t.expect(target, label, note, 'F1 Help', absent=('WORKING DIRECTORY',))
            t.expect(branch, f'{status}\n\n[lacish] exit status: 0  |  Enter to return', keys=ENTER)
            t.expect('Lacish', 'Search   git status', target, keys=ENTER)
            print(f'{width}x{height}: {target} / {branch} / {status} / exit 0')
        for query, expected in [('staged diff', '+routes ='), ('find routes', 'routes.py:1:routes'),
                                ('untracked files', 'index.html')]:
            t.expect('Search   ' + query, query.capitalize(), keys=CLEAR + query.encode())
            t.expect(expected, 'exit status: 0', keys=ENTER)
            t.expect('Lacish', 'Search   ' + query, keys=ENTER)
        t.close()
        assert not workspace.exists() and not (root / 'original').exists()
    finally:
        t.cleanup()
        fixture.cleanup()


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='lacish-') as tmp:
        smoke(Path(tmp).resolve())
    with tempfile.TemporaryDirectory(prefix='lacish-') as tmp:
        shared_leaf(Path(tmp).resolve())
    for size in [(112, 30), (80, 24), (64, 19)]:
        demo(*size)
