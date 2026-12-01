---
modulo: copilot
ruta: `intelligence/cfds_intel/copilot`
lenguaje: Python
estado: en curso (#1124)
resumen: Copiloto local de solo lectura: responde sobre lo que muestran los paneles con el modelo local, leyendo rutas GET del gateway y citando la fuente.
---

# copilot

## Responsabilidad (única)

- `python -m cfds_intel.copilot serve` (LaunchAgent `com.cfdstrader.copilot`, sin `.env`): servicio HTTP en `127.0.0.1` (`[copilot] bind` de `config/llm.toml`). `POST /chat` (`copilot_request.v1`) → líneas `copilot_event.v1` en streaming. Lo llama solo el gateway (#1125).
- **Herramientas:** solo `GET` a rutas de `[[copilot.tool]]` del gateway local, con parámetros validados por expresión regular, sin proxies ni redirecciones, con la cookie de sesión que reenvía el gateway (el servicio no tiene credenciales propias). Lo que devuelven se recorta y va al modelo como datos.
- **§5, tres capas:** (1) preguntas que piden órdenes o consejo personal (`refuse_orders`, `refuse_advice`) se rechazan sin llamar al modelo; (2) prompt de sistema; (3) filtro de salida por oración con `[safety] banned`: si aparece una frase prohibida, la respuesta se corta.
- **Fuentes:** cada oración cita `[herramienta]` o `[pantalla]`. Una oración sin fuente válida, o con un número que no está en lo que se leyó, sale con `cited = false` («sin verificar» en la UI).
- Una respuesta por vez (429 si está ocupado). No escribe nada, no envía órdenes, no sale de localhost.

## Estado

- Servicio, herramientas, filtros y tests con Ollama y gateway falsos (#1124). Ruta `POST /api/v1/copilot/chat` del gateway (streaming, límite por minuto) y panel «Copiloto» flotante en la UI (fuera de la Sala), con fuentes enlazadas y oraciones «sin verificar» marcadas (#1125).
