# Entrar a la terminal desde otra compu (Tailscale)

La Mac mini hace de servidor: los backtests corren ahí, y la MacBook o el celu solo muestran la pantalla.

## Cómo está armado (#859)

- **Tailscale** arma una red privada entre los aparatos del dueño (misma cuenta). Nada queda abierto a internet ni al wifi donde estés.
- `infra/scripts/tailnet_forward.py` escucha **solo en la IP de Tailscale** de la Mac mini (100.x) y le pasa el tráfico a la terminal (Vite, `localhost:5173`; en modo producción, el gateway: ver abajo). Desde el wifi de la casa o de la facu esa dirección no existe.
- La terminal sigue igual que en la Mac mini: el gateway queda en `127.0.0.1` y el token de escritura lo pone el servidor de Vite, nunca el navegador.

## Para entrar

1. En la MacBook (o el celu): instalá Tailscale e iniciá sesión con **la misma cuenta**.
2. Abrí `http://<IP de Tailscale de la Mac mini>:5173`. La IP sale con `tailscale ip -4` en la Mac mini, o en el ícono de Tailscale.

## En la Mac mini

- Tienen que estar andando: Docker, el gateway + Vite (`sh infra/scripts/ui_liquidez.sh`) y el reenvío (`python3 -I infra/scripts/tailnet_forward.py`).
- La Mac no se duerme (`pmset sleep 0`); la pantalla sí se apaga a los 10 min.
- Arranque automático al prender la Mac: ver abajo (#863).

## Arranque automático (#863)

Una sola vez, en la Mac mini:

```sh
sh infra/scripts/install_autostart.sh
```

Desde ahí, al iniciar sesión arrancan solos:

- **Docker Desktop** (ítem de inicio de sesión), que levanta PostgreSQL y Redis.
- **La terminal** (`com.cfdstrader.terminal`): espera a la base y corre `ui_liquidez.sh` sin abrir el navegador.
- **El link** (`com.cfdstrader.tailnet`): `tailnet_forward.py`. Si Tailscale todavía no tiene IP, reintenta cada 30 s.
  Desde launchd, la CLI de la app de la App Store falla, así que el script lee la IP de la interfaz de red. Solo acepta una IP del rango de Tailscale, 100.64.0.0/10 (#867).

Si alguno se cae, `launchd` lo vuelve a levantar. Los registros quedan en `logs/autostart_*.log`.
Para sacarlo: `sh infra/scripts/install_autostart.sh --remove`.

**El repo no puede vivir en `~/Documents`.** macOS no deja que launchd ni cron lean esa carpeta. Desde el 29-11 vive en `~/CFDsTrader` (#867).

**Límite:** con FileVault prendido, después de un corte de luz la Mac pide la contraseña al arrancar.
Hasta que alguien la escriba, no arranca nada. Eso no se puede (ni se debe) saltear.

## Modo producción: el gateway sirve la UI (#878)

Desde el ADR 0019 (fase 1) hay un modo **producción**, opcional: sin Vite, el gateway compila en release y sirve él mismo la UI compilada (`ui/dist`) en `127.0.0.1:8787` (`[server] bind` de `config/gateway.toml`). El modo dev de arriba sigue siendo el que viene por defecto.

**Hoy la Mac mini sigue en modo dev.** Pasarla a producción es una decisión del dueño, después del merge.

### Instalar en producción (un comando)

```sh
sh infra/scripts/install.sh
```

Revisa las herramientas y el `.env`, levanta PostgreSQL y Redis, compila la UI y el gateway en release, e instala el arranque con `CFDS_UI_MODE=prod`. En macOS usa launchd y en Linux un servicio de usuario de systemd (en Linux no se probó todavía). Con `--no-autostart` solo compila. Después de un `git pull`, correrlo de nuevo.

A mano, sin arranque automático: `CFDS_UI_MODE=prod sh infra/scripts/ui_liquidez.sh`.

Para volver al modo dev: `sh infra/scripts/install_autostart.sh` (sin la variable).

### El link de Tailscale en producción

`tailnet_forward.py` tiene `--target` (por defecto `localhost:5173`, Vite). En producción apunta al gateway:

```sh
python3 -I infra/scripts/tailnet_forward.py --target 127.0.0.1:8787
```

`install_autostart.sh` lo pone solo con `CFDS_UI_MODE=prod`. El puerto de la tailnet sigue siendo **5173** en los dos modos, así que la dirección `http://<IP de Tailscale>:5173` no cambia. Solo acepta destinos en la misma máquina (localhost o loopback).

Con `tailscale serve` (HTTPS, `*.ts.net`) el destino es el mismo, `http://127.0.0.1:8787`. El gateway acepta los nombres `.ts.net` por `[ui] allowed_hosts`.

### Cómo se protegen las escrituras sin Vite

En modo dev, el proxy de Vite pone el token `x-cfds-token`. En producción lo pone el gateway, y el token **nunca llega al navegador**:

1. Al servir `index.html`, el gateway pone una cookie `cfds_ui` con un valor al azar que cambia en cada arranque. No es el token. Es `HttpOnly`, así que el JavaScript no la puede leer, y `SameSite=Strict`, así que el navegador no la manda desde otra web.
2. En un `POST` o `DELETE` sin la cabecera, el gateway usa su propio token solo si se cumplen las cuatro condiciones:
   - la cookie coincide;
   - el `Host` es `localhost`, una IP o un `.ts.net`;
   - el `Origin` es ese mismo host;
   - `Sec-Fetch-Site`, si viene, es `same-origin`.
3. Si falta cualquiera, responde 403, como siempre.

Así, otra web abierta en el navegador no puede escribir, ni siquiera haciendo que su dominio apunte a esta máquina (DNS rebinding): el nombre no está permitido.

**Después de reiniciar el gateway**, la UI que ya estaba abierta tiene que recargar la página para poder escribir.
