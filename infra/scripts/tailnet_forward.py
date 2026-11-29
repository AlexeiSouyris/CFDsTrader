"""Reenvía la terminal (Vite en 127.0.0.1:5173) SOLO a la IP de Tailscale de esta Mac (#859).

Escucha únicamente en la dirección 100.x de Tailscale, así que solo los aparatos de la red
privada del dueño pueden entrar. Nada queda abierto al wifi ni a internet.

Uso: python3 infra/scripts/tailnet_forward.py [--port 5173]
"""

from __future__ import annotations

import argparse
import asyncio
import ipaddress
import re
import subprocess

TAILSCALE = "/Applications/Tailscale.app/Contents/MacOS/Tailscale"
# Vite escucha en "localhost" (en macOS suele ser ::1, no 127.0.0.1).
TARGET = ("localhost", 5173)


# Rango de direcciones que usa Tailscale (CGNAT). Fuera de este rango no se escucha nunca.
TAILNET = ipaddress.ip_network("100.64.0.0/10")


def is_tailnet(ip: str) -> bool:
    try:
        return ipaddress.ip_address(ip) in TAILNET
    except ValueError:
        return False


def ip_from_ifconfig(text: str) -> str | None:
    """Primera IPv4 del rango de Tailscale en la salida de `ifconfig`, o None."""
    for ip in re.findall(r"^\s*inet (\d+\.\d+\.\d+\.\d+)", text, re.MULTILINE):
        if is_tailnet(ip):
            return ip
    return None


def tailnet_ip() -> str:
    # La CLI de la app de la App Store falla cuando la llama launchd ("Tailscale GUI failed
    # to start", #867). En ese caso se lee la IP de la interfaz de red.
    out = subprocess.run([TAILSCALE, "ip", "-4"], capture_output=True, text=True)
    lines = out.stdout.strip().splitlines()
    if out.returncode == 0 and lines and is_tailnet(lines[0]):
        return lines[0]
    ifc = subprocess.run(["/sbin/ifconfig"], capture_output=True, text=True, check=True)
    ip = ip_from_ifconfig(ifc.stdout)
    if ip is None:
        raise SystemExit(
            "No encontré una IP de Tailscale (100.64.0.0/10). ¿Tailscale está conectado?"
        )
    return ip


async def pipe(reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
    try:
        while data := await reader.read(65536):
            writer.write(data)
            await writer.drain()
    except (ConnectionError, asyncio.CancelledError):
        pass
    finally:
        writer.close()


async def handle(client_r: asyncio.StreamReader, client_w: asyncio.StreamWriter) -> None:
    try:
        up_r, up_w = await asyncio.open_connection(*TARGET)
    except OSError:
        client_w.close()
        return
    await asyncio.gather(pipe(client_r, up_w), pipe(up_r, client_w))


async def main(port: int) -> None:
    ip = tailnet_ip()
    server = await asyncio.start_server(handle, ip, port)
    print(f"terminal en http://{ip}:{port} (solo red de Tailscale)", flush=True)
    async with server:
        await server.serve_forever()


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, default=5173)
    asyncio.run(main(ap.parse_args().port))
