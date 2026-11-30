# Alertas de TradingView por webhook (#944)

El gateway puede recibir las alertas que dispara TradingView y guardarlas. La Terminal (pestaña **Alertas TV**) y el **Diario** las muestran con su hora en UTC.

> **Solo informativas.** Una alerta de TradingView **nunca** dispara, cambia ni frena una orden. El runner, el broker simulado y el riesgo no leen la tabla `tradingview_alerts`, y un test lo verifica (`alerts_never_reach_orders`).

Este PR **no abre nada a internet**. El gateway sigue escuchando solo en `[server] bind` (`127.0.0.1:8787`). Para que TradingView llegue hace falta una URL pública HTTPS, y **cómo exponerla lo decide el dueño** (ver [Opciones para exponer la ruta](#opciones-para-exponer-la-ruta)). Hasta entonces, el webhook solo se puede probar desde la propia máquina.

## Lo que pide TradingView

Verificado en la documentación oficial ([About webhooks](https://www.tradingview.com/support/solutions/43000529348-about-webhooks/), 30-11-2026):

- **Plan pago.** La tabla de [planes](https://www.tradingview.com/pricing/) tiene la fila *Webhook notifications*. Según guías de terceros, el plan gratis (Basic) no la incluye y los planes pagos desde Essential sí. La página de precios no se pudo leer entera de forma automática: **confirmalo en tradingview.com/pricing antes de pagar**.
- **Autenticación en dos pasos (2FA)** activada en la cuenta: sin ella, TradingView no permite webhooks.
- TradingView manda un **POST** con el mensaje de la alerta como cuerpo. Si el mensaje es JSON válido, llega con `Content-Type: application/json`; si no, con `text/plain`, y el gateway lo rechaza con 415.
- Solo a los puertos **80 y 443**, sin IPv6. Si el servidor tarda más de **3 segundos**, TradingView corta el pedido.
- TradingView manda desde estas IP (sirven para filtrar en un proxy, no en el gateway): `52.89.214.238`, `34.212.75.30`, `54.218.53.128`, `52.32.178.7`.
- No se pueden agregar cabeceras propias: por eso el secreto va **dentro del JSON**. TradingView aconseja no mandar credenciales en el cuerpo. Este secreto no es una contraseña de ninguna cuenta: sirve solo para este webhook y se cambia en un minuto si se filtra.

## Configurar el secreto

1. Generá un secreto propio, de **32 caracteres o más**: `openssl rand -hex 32`.
2. Ponelo en `.env` como `CFDS_TV_WEBHOOK_SECRET=…`. No lo commitees, y no reuses `CFDS_GATEWAY_TOKEN` ni ninguna contraseña. El valor de `.env.example` es falso y, a propósito, demasiado corto: copiado tal cual, el webhook sigue apagado.
3. Reiniciá el gateway (`launchctl kickstart -k gui/$(id -u)/com.cfdstrader.terminal`). Sin la variable, o con menos de `[tradingview] min_secret_chars`, el log dice `webhook de TradingView apagado` y la ruta responde 503.

La configuración está en `[tradingview]` de `config/gateway.toml`: variable del secreto, tope del cuerpo (`max_body_bytes`), pedidos por minuto (`rate_per_minute`, para todos, también para los que no saben el secreto), largo del mensaje y cuántas alertas devuelve la lista.

## El mensaje de la alerta en TradingView

En la alerta, en **Notifications → Webhook URL**, va la URL pública (cuando exista). En **Message** va este JSON (contrato `contracts/tradingview_webhook.v1`):

```json
{
  "secret": "PEGAR-ACÁ-EL-SECRETO",
  "message": "US100 cruzó la resistencia",
  "ticker": "{{ticker}}",
  "exchange": "{{exchange}}",
  "interval": "{{interval}}",
  "price": "{{close}}",
  "time": "{{timenow}}"
}
```

- `secret` y `message` son obligatorios; los demás son opcionales. Un campo que no está en el contrato (por ejemplo `"order"`) hace que se rechace la alerta (400).
- Los placeholders son los de la documentación de TradingView ([variables de las alertas](https://www.tradingview.com/support/solutions/43000531021-how-to-use-a-variable-value-in-alert/)): `{{ticker}}`, `{{exchange}}`, `{{interval}}`, `{{close}}` y `{{timenow}}`, que llega en UTC (`2019-08-27T09:56:00Z`).
- `price` va **entre comillas**: el gateway guarda un decimal exacto y rechaza números sueltos.
- `message` tiene hasta `[tradingview] max_message_chars` caracteres (500).

Respuestas del gateway: 200 con la alerta guardada (sin el secreto); 401 si el secreto no coincide (se compara en tiempo constante); 400 si falta algo o hay un campo inválido; 413 si el cuerpo es muy grande; 415 si no es JSON; 429 si llegaron demasiados pedidos en el último minuto; 503 si el webhook está apagado.

## Probarlo en la máquina, sin abrir nada

```sh
curl -sS -X POST http://127.0.0.1:8787/api/v1/tradingview/webhook \
  -H 'Content-Type: application/json' \
  --data "{\"secret\":\"$CFDS_TV_WEBHOOK_SECRET\",\"message\":\"prueba local\",\"price\":\"21000.25\"}"
curl -sS http://127.0.0.1:8787/api/v1/tradingview/alerts | jq .
```

La alerta queda guardada para siempre (`tradingview_alerts` es de solo agregar). Usá un mensaje que diga que es una prueba.

## Opciones para exponer la ruta

**Ninguna está implementada.** Cada una abre algo a internet: la decide el dueño, y se implementa en su propio Issue. En todas, lo que protege es el secreto, el tope por minuto y el tope del cuerpo. Las alertas no pueden mover dinero, pero un secreto filtrado deja llenar el Diario de alertas falsas.

| Opción | Qué abre | Ventajas | Riesgos |
|---|---|---|---|
| **A. Tailscale Funnel, solo esta ruta** | `https://<máquina>.<tailnet>.ts.net/api/v1/tradingview/webhook` | Ya se usa Tailscale; certificado automático; puerto 443 (TradingView lo acepta); se apaga con un comando | Es la primera vez que la Mac mini queda alcanzable desde internet; el gateway ve todo como `127.0.0.1` (no puede filtrar las IP de TradingView); si el comando se escribe mal se puede publicar más que una ruta |
| **B. Cloudflare Tunnel con regla por ruta** | Un nombre en un dominio propio, solo esa ruta | Se puede filtrar por las 4 IP de TradingView en Cloudflare antes de llegar a la Mac | Hace falta cuenta y dominio en Cloudflare; Cloudflare termina el TLS y ve el secreto; un servicio más que mantener |
| **C. Un relé chico afuera** (función serverless o VPS) que valida IP y secreto y reenvía por Tailscale | Solo el relé | La Mac mini sigue sin nada público | Más piezas y otro lugar con el secreto; posible costo |
| **D. Abrir el puerto 443 del router** | La Mac mini entera, sin TLS propio | — | **No recomendado:** expone todo el gateway, hace falta certificado e IP fija |
| **E. No exponer** | Nada | Cero riesgo | Sin webhooks: las alertas quedan en la app o el mail de TradingView |

Para la opción A, la [documentación de Funnel](https://tailscale.com/kb/1311/tailscale-funnel) (30-11-2026) dice que Funnel acepta solo los puertos 443, 8443 y 10000, que `--set-path` publica una sola ruta, que `--bg` lo deja corriendo (también después de reiniciar) y que se apaga repitiendo el comando con `off` (o `tailscale funnel reset`). El comando sería parecido a este. **No se corrió**: si se elige, se verifica con la documentación del momento, y que `curl` contra cualquier otra ruta pública dé 404:

```sh
# NO CORRER sin la decisión del dueño
tailscale funnel --bg --https=443 --set-path=/api/v1/tradingview/webhook http://127.0.0.1:8787/api/v1/tradingview/webhook
# apagarlo
tailscale funnel --bg --https=443 --set-path=/api/v1/tradingview/webhook off
```

Antes de abrir cualquier opción: secreto largo puesto y probado en local, `[tradingview] rate_per_minute` revisado, y avisar en #944 qué se abrió y cómo se apaga.
