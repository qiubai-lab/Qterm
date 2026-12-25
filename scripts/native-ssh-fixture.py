"""Loopback-only SSH integration fixture. Requires AsyncSSH 2.25.
Only the ephemeral echo service and target SSH port accept forwarding.
The pseudo-shell never executes commands. No keys or passwords are persisted.
"""
import asyncio
import json
from pathlib import Path
import secrets
import sys
import tempfile

import asyncssh


async def echo(reader, writer):
    try:
        while data := await reader.read(65536):
            writer.write(data)
            await writer.drain()
    finally:
        writer.close()


async def shell(process):
    if process.command:
        process.exit(1)
        return
    process.stdout.write(b"fixture-terminal\r\n")
    try:
        while True:
            try:
                data = await process.stdin.read(65536)
            except asyncssh.TerminalSizeChanged as size:
                process.stdout.write(f"resized-{size.width}x{size.height}\r\n".encode("ascii"))
                continue
            if not data:
                break
            process.stdout.write(b"received-" + data)
    finally:
        process.exit(0)


async def serve(root):
    password = secrets.token_urlsafe(24)
    target_ports = set()

    class Server(asyncssh.SSHServer):
        def password_auth_supported(self):
            return True

        def validate_password(self, username, candidate):
            return username == "fixture" and secrets.compare_digest(password, candidate)

        def connection_requested(self, host, port, orig_host, orig_port):
            return host == "127.0.0.1" and port in target_ports

    first_key = asyncssh.generate_private_key("ssh-ed25519")

    async def open_service(port=0, key=None):
        return await asyncssh.create_server(
            Server, "127.0.0.1", port,
            server_host_keys=[key or asyncssh.generate_private_key("ssh-ed25519")],
            process_factory=shell, encoding=None, line_editor=False,
            sftp_factory=lambda channel: asyncssh.SFTPServer(channel, chroot=str(root)),
        )

    listener = await asyncio.start_server(echo, "127.0.0.1", 0)
    echo_port = listener.sockets[0].getsockname()[1]
    target = await open_service(key=first_key)
    jump = await open_service()
    port = target.get_port()
    target_ports.update((port, echo_port))
    print(json.dumps({
        "port": port, "jump": jump.get_port(), "echo": echo_port,
        "password": password, "fingerprint": first_key.get_fingerprint("sha256"),
    }), flush=True)
    try:
        while instruction := await asyncio.to_thread(sys.stdin.readline):
            if instruction.strip() == "rotate":
                target.close()
                await target.wait_closed()
                target = await open_service(port)
                print("rotated", flush=True)
            else:
                return
    finally:
        for service in (listener, target, jump):
            service.close()
            await service.wait_closed()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        (root / "tmp").mkdir()
        (root / "readme.txt").write_text("loopback", encoding="utf-8")
        # Selector sockets avoid spurious Proactor callback errors when
        # the SSH client deliberately rejects a host key and closes the TCP stream.
        if sys.platform == "win32" and sys.version_info >= (3, 12):
            asyncio.run(serve(root), loop_factory=asyncio.SelectorEventLoop)
        else:
            if sys.platform == "win32":
                asyncio.set_event_loop_policy(asyncio.WindowsSelectorEventLoopPolicy())
            asyncio.run(serve(root))
