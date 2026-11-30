# Sincronización a la nube (Supabase): pasos del dueño

ADR 0019, fase 3b (aprobada el 29-11-2026, #873). Issue #962.

La sincronización sube **de un solo sentido**, del Mac mini a Supabase, solo lo que eligió el dueño el 30-11-2026: «Progreso de la Academia», «Diario y notas», «Resultados de backtest» y «Noticias y energía». Las notas del diario suben **sin cifrar**, por decisión del dueño («por ahora no lo cifremos…»). Cifrarlas queda para otro Issue.

Está **apagada** hasta que completes estos pasos. Sin `SUPABASE_DB_URL` en `.env`, el job dice «sincronización a la nube apagada» y no hace nada.

> Ningún agente crea cuentas, proyectos ni claves, ni se conecta a Supabase. Todo lo de abajo lo hacés vos, en tu casa, en el Mac mini.

Los nombres de botones y menús salen de la documentación oficial de Supabase, leída el 30-11-2026. Cada paso tiene su enlace. Si la pantalla cambió, vale lo que diga ese enlace.

## Qué sube y qué no

| Sube (`config/cloud_sync.toml`) | Tabla en la nube | Tamaño estimado |
|---|---|---|
| Progreso de la Academia | `academy_events`, sin `replay` (trae niveles con precios). De un examen de replay sube solo `replay_passed` | KB |
| Diario y notas | `journal_notes` (las tres líneas de cada nota) | KB |
| Resultados de backtest | `backtest_runs` (métricas agregadas, costos y período) | KB |
| Noticias (Fed y BCE) | `news_items` | < 1 MB |
| Energía (EIA) | `eia_releases`, `eia_weekly_values` (todo el histórico) | unos 5 MB |
| Geopolítica (GDELT) | `gdelt_articles`, `gdelt_events`, **solo los últimos 7 días** (`window_days`); lo más viejo se borra de la nube en cada corrida | unos 45–60 MB con índices |

Medido en la base local el 30-11-2026: unos 72.000 artículos y 51.000 eventos de GDELT por semana. En total, unos **55–70 MB** de los 500 MB del plan gratis. El job no sube nada si la base de la nube pasa de `max_cloud_mb` (400 MB), y lo dice en el log.

**Nunca sube** (lista negra del crate, con tests): velas, spreads, sentimiento y todo lo de IG; barras de IBKR y de Databento y lo armado sobre ellas; el VIX; propuestas, resultados y curvas con precios; estados emocionales y liquidez; órdenes y broker simulado, kill switch y riesgo; `ops_events`; ninguna credencial.

## Pasos (una sola vez)

### 1. Segundo factor (MFA) en tu cuenta de Supabase

En **Account → Security → Multi-factor authentication** (<https://supabase.com/dashboard/account/security>), usá **Add MFA method** con una app de códigos (TOTP). Después, **Generate recovery codes** y guardalos fuera del Mac mini, por ejemplo en tu gestor de contraseñas. Al activarlo se cierran tus otras sesiones abiertas.
Doc: <https://supabase.com/docs/guides/platform/multi-factor-authentication>

### 2. El proyecto

Si todavía no lo creaste, creá **un** proyecto en el plan gratis, en una región de la UE (ADR 0019: vivís en España). Guardá la contraseña de la base en tu gestor de contraseñas. El job **no** la usa.

### 3. Apagar el registro abierto

En **Authentication → Sign In / Providers** (<https://supabase.com/dashboard/project/_/auth/providers>), apagá **Allow new users to sign up**. Así solo pueden entrar los usuarios que ya existen.
Doc: <https://supabase.com/docs/guides/auth/general-configuration>

### 4. Tu usuario de Auth y su UUID

En **Authentication**, sección de usuarios, creá tu usuario (tu email). Abrilo y copiá su **UUID** (el "User UID"). Ese valor va en `SUPABASE_OWNER_ID`: las filas de la nube son tuyas y la RLS solo te deja leer las tuyas.
*Nombre exacto del botón para agregar usuarios: no verificado en la documentación. Buscalo en esa sección.*

### 5. El esquema y el rol del sincronizador

1. Abrí el **SQL Editor** del proyecto.
2. Pegá **todo** `infra/supabase/schema.sql` y corrélo. Crea las tablas, activa la RLS en cada una, saca los permisos que Supabase da por defecto a `anon` y `authenticated`, y crea el rol `cfds_sync` sin login. Se puede volver a correr: no borra datos.
3. Generá una contraseña para el rol en el Mac mini, sin caracteres raros:
   ```sh
   openssl rand -hex 24
   ```
4. En el SQL Editor, dale login al rol con esa contraseña:
   ```sql
   ALTER ROLE cfds_sync WITH LOGIN PASSWORD 'pegá-acá-la-contraseña';
   ```
   `cfds_sync` solo puede leer e insertar en estas tablas, y borrar en GDELT. No puede actualizar ni tocar nada más. El job **se niega** a usar el usuario `postgres`.

Doc de roles: <https://supabase.com/docs/guides/database/postgres/roles>

### 6. SSL obligatorio

En **Database Settings** (<https://supabase.com/dashboard/project/_/database/settings>), sección **SSL Configuration**:
1. Activá **Enforce SSL on incoming connections**.
2. Con **Download Certificate** bajá el certificado del servidor y guardalo **fuera del repo**, por ejemplo en `~/.config/cfds/supabase-ca.crt`.

Doc: <https://supabase.com/docs/guides/platform/ssl-enforcement>

### 7. La cadena de conexión

1. Arriba de la página del proyecto, tocá **Connect** y elegí **Session pooler**. Es la opción que anda en una red solo IPv4; la conexión directa del plan gratis es solo IPv6.
2. Copiá el **host** que muestra (`aws-<n>-<región>.pooler.supabase.com`, puerto `5432`). La documentación dice que no se puede armar a mano desde la región.
3. Armá la URL con el rol `cfds_sync`. Por el pooler, el usuario es `cfds_sync.<ref-del-proyecto>`, donde la ref es la parte que sigue a `postgres.` en la URL que muestra Supabase:
   ```text
   postgresql://cfds_sync.<ref>:<contraseña-del-paso-5>@<host-del-pooler>:5432/postgres?sslmode=verify-full&sslrootcert=/Users/<tu-usuario>/.config/cfds/supabase-ca.crt
   ```
   Si la contraseña tuviera caracteres reservados (`@`, `:`, `/`…), van codificados. La del paso 5 es hexadecimal y no los tiene.

Doc: <https://supabase.com/docs/guides/database/connecting-to-postgres>

### 8. `.env` del Mac mini

Agregá las dos variables al `.env` (nunca al repo; ver `.env.example`):
```sh
SUPABASE_DB_URL=postgresql://cfds_sync.<ref>:<contraseña>@<host>:5432/postgres?sslmode=verify-full&sslrootcert=/Users/<tu-usuario>/.config/cfds/supabase-ca.crt
SUPABASE_OWNER_ID=<UUID-del-paso-4>
```

### 9. Primera sincronización

```sh
cd ~/CFDsTrader/engine && set -a && . ../.env && set +a && cargo run -q -p cfds-cloud-sync --example cloud_sync
```
Escribe una línea por tabla («nube: N filas leídas y mandadas, M borradas por la ventana — tabla») y el tamaño de la base de la nube. En Supabase, la tabla `cloud_sync_log` guarda una fila por tabla y corrida.

- Repetirla no duplica nada.
- `-- --full` ignora el checkpoint (`logs/cloud_sync_state.json`) y vuelve a mandar todo.
- Si falla, el log dice por qué, sin mostrar la URL ni la contraseña.

### 10. Cron (no está instalado)

Una vez por día alcanza. Además, mantiene activo el proyecto: el plan gratis se pausa después de un tiempo sin actividad. Qué cuenta como actividad, la documentación no lo dice: **a confirmar**. Línea propuesta, para agregar con `crontab -e` cuando la primera corrida haya salido bien:
```text
# Nube (ADR 0019 fase 3b, #962): sube lo propio y lo público a Supabase, una vez por día.
27 4 * * * cd "/Users/alexeisouyris/CFDsTrader/engine" && set -a && . ../.env && set +a && /usr/bin/lockf -t 0 ../logs/cloud_sync.lock cargo run -q -p cfds-cloud-sync --example cloud_sync >> ../logs/cloud_sync.log 2>&1
```

## Apagarla o borrar la nube

- **Apagar:** borrá (o comentá) `SUPABASE_DB_URL` en `.env`. El job vuelve a decir «apagada».
- **Cortar el acceso del sincronizador:** `ALTER ROLE cfds_sync NOLOGIN;` en el SQL Editor.
- **Borrar los datos de la nube:** borrá las tablas desde el SQL Editor. Lo local no cambia: el Mac mini sigue siendo la fuente de verdad (el plan gratis no tiene backups).

## Datos para la UI online (más adelante)

Las tablas están en `public` con RLS: `anon` no ve nada y `authenticated` solo lee sus filas (`owner_id = auth.uid()`). La UI online (Cloudflare Pages) va en otro Issue, con la clave pública del proyecto, nunca con la de `cfds_sync`.
