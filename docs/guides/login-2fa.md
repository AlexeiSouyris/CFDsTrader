# Ingreso con contraseña y verificación en dos pasos

Guía del dueño para activar y usar el ingreso real de la app (#960, ADR 0014 §1, aprobado el 30-11-2026). Una sola cuenta: la tuya.

## Qué cambia

- La app pide **email, contraseña y el código de 6 dígitos** de una app de autenticación (TOTP). Si no tenés el celular, sirve uno de los **10 códigos de recuperación**, cada uno una sola vez.
- La sesión dura **7 días** en cada navegador. En **Ajustes** podés cerrar la sesión o **cerrar todas las sesiones** (todos los navegadores y celulares).
- **5 fallos seguidos** (contraseña o código) bloquean el ingreso **15 minutos**. Todo queda en el registro de auditoría (`member_auth_events`).
- Desde el alta, **toda la API pide sesión**. Quedan afuera:
  - la pantalla de ingreso y de alta (los archivos de la UI no tienen datos),
  - `GET /api/v1/health` (lo usan los scripts para saber si el gateway arrancó),
  - `POST /api/v1/tradingview/webhook`, que tiene su propio secreto y es lo único que se publica con Tailscale Funnel (sigue andando igual, ver `tradingview-alertas.md`).
- **Antes del alta no cambia nada:** la app sigue abierta como hoy, solo dentro de la tailnet (`config/auth.toml`, `before_enrollment = "open"`). Así no quedás afuera si todavía no hiciste el alta. Desde el alta, la API queda cerrada para siempre, también después de un reseteo.

## Apps de autenticación que sirven

Cualquiera que use TOTP estándar (RFC 6238, 6 dígitos cada 30 s), por ejemplo:

- **Google Authenticator** o **Microsoft Authenticator** (iPhone y Android).
- **1Password** o **Bitwarden**, si ya usás uno de estos gestores.
- **Contraseñas de Apple** (iPhone): también guarda códigos de verificación.
- **Aegis** (Android, código abierto).

Elegí una que haga copia de seguridad del código, o guardá bien los códigos de recuperación: si perdés el celular y la app no tenía copia, solo te quedan esos códigos.

## Paso 1 (una vez, en el Mac mini): la clave y el reinicio

Hacelo después de que estén mergeados los dos PRs de #960 (backend y UI).

1. Bajá el código: `cd ~/CFDsTrader && git pull`.
2. Generá la clave que cifra el secreto TOTP y agregala al `.env` (no se muestra en pantalla):

   ```sh
   echo "CFDS_AUTH_KEY=$(openssl rand -hex 32)" >> .env
   ```

   Guardá una copia de esa línea en tu gestor de contraseñas. Si la clave se pierde o cambia, el TOTP guardado ya no se puede leer y hay que resetear la cuenta (paso 5).
3. Confirmá que el `.env` tiene `CFDS_GATEWAY_TOKEN` (ya lo usan las órdenes simuladas). El ingreso pasa por la misma defensa anti-CSRF: sin el token, el gateway no acepta el ingreso.
4. Aplicá la migración y reiniciá la terminal:

   ```sh
   cd engine && cargo run -q -p cfds-storage --example migrate && cd ..
   launchctl kickstart -k gui/$(id -u)/com.cfdstrader.terminal
   ```

Hasta acá la app sigue abierta como siempre.

## Paso 2: el alta (código del Mac mini + cualquier compu de la tailnet)

1. **En el Mac mini**, cuando estés listo para hacer el alta (el código vence a los 30 minutos):

   ```sh
   sh infra/scripts/auth.sh enroll
   ```

   Imprime un **código de alta** de un solo uso (5 grupos de 4 letras y números). Cada vez que lo corrés, el código anterior deja de valer.
2. **Desde cualquier compu de la tailnet** (o el mismo Mac), abrí la app y elegí **"Dar de alta con un código"** en la pantalla de ingreso.
3. Escribí el código de alta. La app muestra un **QR** (se dibuja en tu navegador, no se manda a ningún servicio) y el mismo secreto en texto, por si preferís escribirlo a mano.
4. Escaneá el QR con la app de autenticación.
5. Completá tu **email**, una **contraseña** de 12 caracteres o más y el **código de 6 dígitos** que muestra la app.
6. La app muestra los **10 códigos de recuperación una sola vez**. Guardalos (ver abajo) y marcá "Ya los guardé". Desde ahí ya estás adentro, y la API pide sesión.

### Si hoy estás lejos del Mac mini

No hace falta hacer nada todavía: mientras no hagas el alta, todo sigue como hoy (solo en la tailnet). El paso 1 se puede hacer cuando vuelvas, o desde una terminal del Mac si ya la tenés por la tailnet. El alta en sí (paso 2) la podés hacer desde cualquier compu de la tailnet, pero el código siempre lo genera el Mac mini, y vence a los 30 minutos: generalo cuando vayas a usarlo.

## Cómo guardar los códigos de recuperación

- En tu **gestor de contraseñas**, en una nota aparte de la contraseña de la app.
- O **impresos en papel**, en un lugar seguro.
- **No** en el repo, ni en un chat, ni en una captura de pantalla que se sube sola a la nube.
- Cada código sirve **una vez**. Si te quedan pocos, hacé un reseteo (paso 5) para tener 10 nuevos.

## Paso 3: entrar

Email, contraseña y el código de 6 dígitos de la app. Si no tenés el celular: **"Usar un código de recuperación"** y escribí uno de los 10 (con o sin guiones).

- Cada código de la app sirve una sola vez: si fallás, esperá el siguiente.
- Tras 5 fallos seguidos, esperá 15 minutos (la pantalla dice hasta qué hora).

## Paso 4: cerrar sesiones

En **Ajustes → Sesión**:

- **Cerrar sesión**: solo este navegador.
- **Cerrar todas las sesiones**: todos los navegadores y celulares (por ejemplo si perdiste un equipo). Después tenés que volver a entrar.

## Paso 5: resetear (perdiste el celular y los códigos, o cambiaste la clave)

Solo en el Mac mini:

```sh
sh infra/scripts/auth.sh reset
```

Pide escribir `RESET`. Borra la contraseña, el TOTP y los códigos de recuperación, **cierra todas las sesiones** (queda en el registro de auditoría) e imprime un **código de alta nuevo**. Después repetí el paso 2. Mientras tanto nadie puede entrar: la API sigue cerrada.

## Qué protege y qué no

- Protege la app y su API de cualquiera que llegue a la tailnet sin tu contraseña y tu celular.
- La sesión va en una cookie `HttpOnly` (el JavaScript no la lee) y `SameSite=Strict` (otra web no la usa); `Secure` cuando entrás por HTTPS (`tailscale serve`).
- En la base nunca hay secretos en claro: la contraseña como Argon2id, el secreto TOTP cifrado con `CFDS_AUTH_KEY` y los tokens y códigos como SHA-256.
- **No** protege el Mac mini en sí: quien tenga una terminal ahí puede resetear la cuenta. Por eso el alta y el reseteo solo se hacen desde el Mac.
- Ver el registro de auditoría (en el Mac): 

  ```sh
  docker exec cfdstrader-postgres-1 sh -c 'psql -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "SELECT at, kind, detail FROM member_auth_events ORDER BY at DESC LIMIT 30"'
  ```

## Para desarrollo

- `config/auth.toml` tiene todos los valores (largo de la contraseña, Argon2id, TOTP, bloqueo, límite por minuto, duración de la sesión, vencimiento del código de alta y cantidad de códigos).
- Las pruebas e2e de la UI (`ui/e2e`) simulan el gateway: no necesitan cuenta ni clave.
- Los tests del motor usan una tienda en memoria; el de PostgreSQL (`engine/crates/auth/tests/pg.rs`) corre en el CI con `-- --ignored`.
