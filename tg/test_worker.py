import json
import os
from pathlib import Path
import secrets
import socket
import subprocess
import sys
import tempfile

exe = Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as root:
    folder = Path(root) / 'TgWsProxy'
    folder.mkdir()
    def start():
        return subprocess.Popen([exe], env=dict(os.environ, APPDATA=root),
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                creationflags=subprocess.CREATE_NO_WINDOW)
    assert start().wait(10) == 10
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    config = dict(port=port, secret=secrets.token_hex(16), host='0.0.0.0',
                  dc_ip=[], pool_size=0, cfproxy=False,
                  cfproxy_user_domain_enabled=True, cfproxy_user_domain='localhost')
    (folder / 'config.json').write_text(json.dumps(config))
    with start() as p:
        try:
            line = p.stdout.readline()
            assert line.strip() == str(port).encode(), p.poll()
            with socket.create_connection(('127.0.0.1',port), timeout=2):
                pass
            with start() as other:
                assert other.wait(10) == 11, other.returncode
        finally:
            p.stdin.close()
            assert p.wait(8) == 0, p.returncode
    with socket.socket() as sock:
        assert sock.connect_ex(('127.0.0.1', port)) != 0
    print("Worker OK")
