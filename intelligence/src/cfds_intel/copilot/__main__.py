"""Copiloto local (#1124):

    uv run python -m cfds_intel.copilot serve

Lo corre launchd (`infra/launchd/com.cfdstrader.copilot.plist`) **sin** el `.env`: no necesita
ninguna credencial. Escucha en `[copilot] bind` (127.0.0.1).
"""

import argparse

from cfds_intel.copilot.config import copilot_config
from cfds_intel.copilot.server import make_server
from cfds_intel.llm.config import load
from cfds_intel.llm.ollama import Ollama


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(prog="python -m cfds_intel.copilot")
    p.add_argument("command", choices=["serve"])
    p.parse_args(argv)
    llm = load()
    cfg = copilot_config(llm.raw)
    server = make_server(llm, cfg, Ollama(llm))
    print(f"copiloto en http://{cfg.host}:{cfg.port} (modelo {llm.model})", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
