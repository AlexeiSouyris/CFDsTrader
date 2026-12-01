# 0024 – Lista OFAC SDN para marcar buques sancionados

- **Estado:** propuesta — pendiente de aprobación del dueño
- **Fecha:** 2026-12-01
- **Aprobada por:** (pendiente; mientras el dueño construya solo, la aprueba el dueño. Ver `CLAUDE.md`, modo de un solo constructor). **Nada de este ADR habilita dinero real ni órdenes reales.**
- **Issue:** #1047. Código: #1048 (ingesta), #1049 (gateway y panel). Épica de ideas: #1031.
- **Relacionados:** [ADR 0022](0022-buques-de-energia-ais.md) (AIS de AISStream, de donde salen IMO y MMSI), [ADR 0021](0021-eia-energia-semanal.md) (EIA).

## Contexto

Pedido del dueño del 01-12-2026, textual:

> «buscá estos proyectos y elegí el mejor para el nuestro y agregalo. No me hagas preguntas.»

Candidatos revisados el 01-12-2026 (código leído, nada instalado ni ejecutado):

| Proyecto | Qué trae que no tengamos | Fuentes | Licencia (archivo del repo) |
|---|---|---|---|
| **Tanker Tracker** (`lmillan1216/tanker-tracker`) | Carga estimada por calado y medidas (cargado / parcial / lastre), posible almacenamiento flotante, colas en puertos, cruce con la lista OFAC SDN, región de destino | AISStream (la misma que ya usamos), OFAC SDN, EIA, FRED | **MIT** (archivo `LICENSE`) |
| OILTRAC (`nixfred/oiltrac`) | Utilización de refinerías y stocks EIA (ya los tenemos: `PET.WPULEUS3.W` y otros en `config/eia.toml`), gas europeo AGSI, sanciones OFAC | AISHub, EIA, FRED, AGSI | El README dice MIT, pero **el repo no tiene archivo de licencia** |
| EuroOilWatch | Agregados AIS 24 h / 7 d / 28 d por mar; stocks de combustibles de la UE (Eurostat, Oil Bulletin) | Propias | Sitio web, sin código |
| Global Energy Map | Reservas probadas por país | Datos hasta 2020 | — |

Se elige **Tanker Tracker**: usa nuestra misma fuente AIS, sus cálculos son chicos, puros y explicados, dice sus límites (cobertura, «no es una medición») y su licencia permite adaptar el código con atribución (`THIRD_PARTY_NOTICES.md`). La carga estimada y el almacenamiento flotante salen de datos que ya guardamos con el ADR 0022, así que no necesitan fuente nueva. **El cruce con sanciones sí**: necesita la lista SDN de OFAC, que es una fuente nueva (`CLAUDE.md` §6). Este ADR es para esa fuente.

### Lo que se comprobó el 01-12-2026

| Punto | Dato |
|---|---|
| URL | `https://sanctionslistservice.ofac.treas.gov/api/PublicationPreview/exports/SDN.CSV` (Sanctions List Service de OFAC, Departamento del Tesoro de EE. UU.) |
| Prueba | Un pedido `HEAD`, sin descargar el archivo: `200 OK`, `Content-Disposition: attachment; filename="SDN.CSV"`, `Last-Modified: Mon, 23 Nov 2026 17:32:46 GMT`. Sin clave ni registro |
| Formato | CSV sin encabezado: `ent_num, SDN_Name, SDN_Type, Program, Title, Call_Sign, Vess_type, Tonnage, GRT, Vess_flag, Vess_owner, Remarks`; `-0-` es vacío. Los buques tienen `SDN_Type = vessel`, y el IMO o el MMSI aparecen en `Remarks` como `IMO 1234567` o `MMSI 123456789` (formato que usa Tanker Tracker; **se comprueba con el primer archivo real** y, si no coincide, la ingesta falla sin guardar) |
| Frecuencia | OFAC la cambia cuando publica una acción; no tiene horario fijo. Se lee una vez por día |
| Hora de publicación | Se usa `Last-Modified` de la respuesta como `available_at` (§5b: la marca vale desde que la lista estuvo publicada, no desde antes) |
| Términos | Es una publicación del gobierno federal de EE. UU. **Los términos legales los revisa el dueño**; acá no se da nada por aprobado |

## Decisión (propuesta)

1. Leer la lista SDN una vez por día desde la URL de arriba, solo en la máquina de datos, y guardar **solo las filas de buques** (nombre, programas, tipo, IMO, MMSI, `available_at`, `retrieved_at`). No se guarda el archivo entero.
2. Cruzar con los buques del AIS (ADR 0022): primero por **IMO**; por **MMSI** solo cuando ninguno de los dos lados tiene IMO que lo contradiga (los MMSI se reasignan; los IMO no).
3. Mostrar en la vista Energía la marca «en la lista SDN de OFAC» con el programa y la fecha de la lista. Texto fijo: **«coincidencia de identificador, no prueba de nada»**; un buque que apaga el AIS no aparece.
4. Interruptor `[sanctions] enabled = false` en `config/tankers.toml` hasta que el dueño apruebe este ADR. Con el interruptor apagado no se hace ningún pedido a OFAC.
5. Solo contexto descriptivo: no entra en ninguna señal ni estrategia sin pasar antes por el proceso de hipótesis (ADR 0003 §C).

## Alternativas consideradas

- **Listas de la UE (consolidated financial sanctions) y del Reino Unido (OFSI / UK Sanctions List):** también oficiales y gratuitas; quedan para un ADR posterior si el dueño las quiere. Empezar por una sola lista mantiene chico el primer paso.
- **Listas comerciales o de ONG (por ejemplo, listas de «flota en la sombra»):** no son oficiales; descartadas por la regla de fuentes oficiales.
- **No cruzar sanciones:** se pierde la parte más útil del proyecto elegido para mirar Rusia, Irán y Venezuela.

## Consecuencias

- Una tabla nueva (`sanctioned_vessels`, de solo agregar) y un pedido diario a OFAC cuando se encienda.
- Riesgo de falso positivo (MMSI reasignado) y de falso negativo (AIS apagado o IMO no declarado): se dice en la UI.
- Si OFAC cambia el formato, la ingesta falla y no guarda (no se inventa nada).

## Decisión del dueño

(pendiente)
