#!/usr/bin/env python3
"""Linux/Windows fault injection against an isolated server only; never touches user services.
Build qterm-server first. Requires websockets, plus psutil on Windows.
"""
import argparse
import asyncio
import subprocess
import importlib.util
import json
import os
from pathlib import Path
import re
import signal
import tempfile
from websockets.legacy.client import connect

spec = importlib.util.spec_from_file_location('local_fixture', Path(__file__).with_name('test-server-local.py'))
local = importlib.util.module_from_spec(spec)
spec.loader.exec_module(local)

async def attach(f, key):
    ws = await connect(f'ws://localhost:{f.port}/api/v1/local/sessions', origin=f.origin,
                       extra_headers={'Cookie': f.cookie})
    await ws.send(json.dumps({**f.proof(), 'version': 1, 'runtimeKey': key, 'columns': 90,
                              'rows': 30, 'osc7Enabled': True, 'initialDirectory': f.cwd}))
    ready = await local.receive(ws)
    assert ready['type'] == 'ready', ready
    assert not ready.get('failure'), ready
    output = b''
    while True:
        frame = await local.receive(ws)
        if isinstance(frame, bytes):
            output += frame
        elif frame.get('type') == 'restored':
            return ws, ready['sessionId'], output


def kill_fixture_worker(f):
    # Only direct children of this script's freshly spawned fixture are eligible.
    if f.container:
        # Only the disposable fixture container, its server binary and the
        # worker subcommand are eligible. The parent process and PTYs survive.
        subprocess.run(["docker", "exec", f.container_name, "bash", "-ec", r"""
workers=()
for path in /proc/[0-9]*; do
  [[ "$path/exe" -ef /usr/local/bin/qterm-server ]] || continue
  mapfile -d "" -t args < "$path/cmdline" || continue
  if [[ ${#args[@]} == 2 && ${args[1]} == screen-worker ]]; then
    workers+=("${path##*/}")
  fi
done
[[ ${#workers[@]} == 1 ]]
kill -KILL "${workers[0]}"
"""], check=True)
        return
    if f.windows:
        import psutil
        children = psutil.Process(f.process.pid).children()
        workers = [p for p in children if Path(p.exe()).samefile(local.BINARY)
                   and p.cmdline()[1:] == ['screen-worker']]
        assert len(workers) == 1
        workers[0].kill()
        workers[0].wait(timeout=5)
        return
    children = set()
    for task in Path(f'/proc/{f.process.pid}/task').glob('*/children'):
        try:
            children.update(task.read_text().split())
        except FileNotFoundError:
            pass
    workers = []
    for child in children:
        args = Path(f'/proc/{child}/cmdline').read_bytes().split(b'\0')
        if len(args) >= 2 and args[1] == b'screen-worker':
            workers.append(int(child))
    assert len(workers) == 1, workers
    os.kill(workers[0], signal.SIGKILL)


async def verify(f):
    f.login()
    first, identifier, _ = await attach(f, 'recovery-first')
    second, other_identifier, _ = await attach(f, 'recovery-second')
    if f.windows:
        import psutil
        def shells():
            return {p.pid for p in psutil.Process(f.process.pid).children(recursive=True)
                    if p.name().lower() == "cmd.exe"}
        initial = shells()
        assert len(initial) == 2, initial
        await first.send(b"set QTERM_SCREEN_TEST=survived\recho original-%QTERM_SCREEN_TEST%\r")
        before = b'original-survived'
        after = b'recovered-survived'
        await local.output_until(first, before)
    else:
        await first.send(b"export QTERM_SCREEN_TEST=survived; printf 'original-pid=%s\\n' $$\r")
        output = await local.output_until(first, rb'original-pid=([0-9]+)\r?\n')
        pid = re.search(rb'original-pid=([0-9]+)', output)[1]
        before = b'original-pid=' + pid
        after = b'recovered-survived-pid=' + pid
    # An externally killed worker must reconstruct both screens on reconnect.
    await first.close()
    await second.close()
    kill_fixture_worker(f)
    first, same_id, screen = await attach(f, 'recovery-first')
    assert same_id == identifier and before in screen
    second, same_other_id, _ = await attach(f, 'recovery-second')
    assert same_other_id == other_identifier
    # Also recover while attached and producing output, without restarting the shell.
    kill_fixture_worker(f)
    if f.windows:
        await first.send(b"echo recovered-%QTERM_SCREEN_TEST%\r")
    else:
        await first.send(b"printf 'recovered-%s-pid=%s\\n' \"$QTERM_SCREEN_TEST\" $$\r")
    await local.output_until(first, after)
    await first.close()
    first, same_id, screen = await attach(f, 'recovery-first')
    assert same_id == identifier and after in screen
    if f.windows:
        assert shells() == initial, "original cmd processes were replaced"
    # New terminals remain available after the failure as well.
    third, _, _ = await attach(f, 'recovery-new')
    await first.close()
    await second.close()
    await third.close()
    for session in f.api("/runtime/sessions"):
        f.api("/runtime/sessions/" + session["sessionId"], "DELETE")
    assert not f.api("/runtime/sessions")
    if f.windows:
        for _ in range(100):
            if not shells():
                break
            await asyncio.sleep(0.05)
        assert not shells(), "session stop left a fixture shell running"
    f.api("/logout", "POST", status=204)
    print('PASS: killed worker recovery, multiple screens, original PTY/PID/environment, offline snapshot, active output, new terminals')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument("--container", action="store_true")
    args = parser.parse_args()
    if not args.container and os.name != 'nt' and not Path('/proc/self/task').exists():
        raise SystemExit('This isolated process-kill acceptance requires Linux or Windows; Rust recovery tests are cross-platform.')
    with tempfile.TemporaryDirectory(prefix='qterm-screen-recovery-') as directory:
        fixture = local.Fixture(directory, args.container)
        try:
            asyncio.run(verify(fixture))
        finally:
            fixture.close()
