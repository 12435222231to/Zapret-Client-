"""Local MTProto worker. stdin belongs to the panel, stdout reports readiness."""
import asyncio
import json
import logging
import os
from pathlib import Path
import re
import sys
import threading
from proxy import proxy_config as cfg, parse_dc_ip_list, coerce_domain_list
from proxy import tg_ws_proxy as engine


def configure(path):
    data = json.loads(path.read_text(encoding="utf-8-sig"))
    secret = data["secret"]
    port = data["port"]
    if not re.fullmatch("[a-fA-F0-9]{32}", secret) or type(port) is not int or not 1 <= port <= 65535:
        raise ValueError()
    cfg.host = "127.0.0.1"
    cfg.port = port
    cfg.secret = secret
    cfg.dc_redirects = parse_dc_ip_list(data["dc_ip"])
    cfg.buffer_size = min(4096, max(4, int(data.get("buf_kb", 256)))) * 1024
    cfg.pool_size = min(32, max(0, int(data.get("pool_size", 4))))
    cfg.fallback_cfproxy = bool(data.get("cfproxy", True))
    cfg.cfproxy_h2_media = bool(data.get("h2", True))
    for key in ("cfproxy_user_domain", "cfproxy_worker_domain"):
        domains = coerce_domain_list(data[key]) if data.get(key + "_enabled") else []
        setattr(cfg, key + "s", domains)


async def serve():
    stop = asyncio.Event()
    loop = asyncio.get_running_loop()

    def watch_panel():
        os.read(sys.stdin.fileno(), 1)
        loop.call_soon_threadsafe(stop.set)

    threading.Thread(target=watch_panel, daemon=True).start()
    task = asyncio.create_task(engine._run(stop))
    while not task.done():
        if engine._server_instance and engine._server_instance.is_serving():
            print(cfg.port, flush=True)
            break
        await asyncio.sleep(.05)
    await task


if __name__ == "__main__":
    logging.disable(logging.CRITICAL)
    try:
        configure(Path(os.environ["APPDATA"]) / "TgWsProxy" / "config.json")
    except Exception:
        sys.exit(10)
    try:
        asyncio.run(serve())
    except OSError as exc:
        sys.exit(11 if exc.errno in (10048, 10013) else 12)
