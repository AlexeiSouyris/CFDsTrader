# Código de terceros

Partes del repo adaptadas de proyectos con licencia permisiva. Cada una conserva su aviso de copyright y su licencia.

## Tanker Tracker

- Origen: https://github.com/lmillan1216/tanker-tracker (leído el 01-12-2026).
- Qué se adaptó (#1048): la estimación de carga por calado y medidas (`server/cargo.ts`), el criterio de posible almacenamiento flotante (`server/hubs.ts`) y la lectura y el cruce de la lista SDN de OFAC (`server/sanctions.ts`), reescritos en Python en `intelligence/src/cfds_intel/tankers/`, con los valores en `config/tankers.toml`.
- Licencia:

```text
MIT License

Copyright (c) 2026 lmillan1216

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Global Fishing Watch (datos)

- Origen: API 4Wings de Global Fishing Watch, conjunto «AIS vessel presence» (`public-global-presence:latest`), https://globalfishingwatch.org/our-apis/ (términos leídos el 01-12-2026).
- Qué se usa (#1106, ADR 0025): horas de presencia y buques distintos por celda de 0,1° y por día en la caja de cada paso estrecho (`python -m cfds_intel.chokepoints gfw`, tabla `chokepoint_presence_days`). No se copia código.
- Licencia de los datos: [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/), **solo uso no comercial**, según los términos de uso de las APIs de GFW (sección 1.C). La clave es personal y no puede ir en una web pública (sección 2.G).
- Atribución obligatoria (sección 3, A.1): la UI muestra «Powered by Global Fishing Watch.» con enlace a https://globalfishingwatch.org en toda vista que use estos datos.

## Natural Earth (vía world-atlas)

- Origen: https://www.naturalearthdata.com (tierra 1:10m y 1:50m), empaquetada en TopoJSON por `world-atlas@2.0.2` (https://github.com/topojson/world-atlas), dependencia fija de `ui/`.
- Qué se usa (#1035, #1077): la UI dibuja la tierra del globo AIS con `land-50m.json` y `land-10m.json`; `tools/land_mask.py` genera desde `land-10m.json` la máscara de tierra `config/geo/land_mask.bin` con la que el gateway calcula las rutas estimadas por agua.
- Licencia de los datos: Natural Earth es de dominio público («Natural Earth. Free vector and raster map data @ naturalearthdata.com»).
- Licencia del paquete `world-atlas`:

```text
Copyright 2013-2019 Michael Bostock

Permission to use, copy, modify, and/or distribute this software for any purpose
with or without fee is hereby granted, provided that the above copyright notice
and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH
REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND
FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT,
INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS
OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER
TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF
THIS SOFTWARE.
```
