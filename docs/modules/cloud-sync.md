---
modulo: cloud-sync
ruta: `engine/crates/cloud-sync` (crate `cfds-cloud-sync`)
lenguaje: Rust
estado: en curso (#962)
resumen: Sincronización de un solo sentido Mac mini → Supabase de lo propio y lo público (ADR 0019 fase 3b); apagada sin SUPABASE_DB_URL.
---

# cloud-sync

## Responsabilidad (única)

- Sube a la nube (Supabase, plan gratis) **solo** las tablas de `config/cloud_sync.toml`: progreso de la Academia (`academy_events`, sin `replay`, con `replay_passed`), notas del diario (`journal_notes`, sin cifrar por decisión del dueño del 30-11-2026), resultados de backtest (`backtest_runs`, métricas agregadas) y noticias y energía (`news_items`, `eia_releases`, `eia_weekly_values`, `gdelt_articles` y `gdelt_events`, GDELT solo con una ventana reciente).
- **Un solo sentido:** lee la base local en solo lectura e inserta en la nube con `ON CONFLICT DO NOTHING` (idempotente). No baja nada, no actualiza filas. En la nube solo borra GDELT fuera de su ventana.
- **Incremental:** keyset por cursor de tiempo y clave, con un checkpoint local (`logs/cloud_sync_state.json`) y una vuelta atrás configurable para no perder filas que confirmaron tarde.
- **Nunca sube** datos licenciados (IG, IBKR, Databento, VIX), propios con precios adentro, credenciales, órdenes, broker ni riesgo: lista blanca y lista negra en el crate, validadas al arrancar y con tests.
- Exige SSL (`sslmode` `require`, `verify-ca` o `verify-full`) y el rol `cfds_sync`, nunca el usuario `postgres`. Tope de tamaño de la base de la nube (`max_cloud_mb`).
- Auditoría: una fila por tabla y corrida en `cloud_sync_log` (contrato `cloud_sync_run.v1`).
- No hace: la UI online, la autenticación del navegador ni el cifrado del diario (otros Issues de la fase 3b).

## Estado

- #962: crate, esquema de la nube (`infra/supabase/schema.sql`) y guía (`docs/guides/supabase-sync.md`). Apagado hasta que el dueño ponga `SUPABASE_DB_URL` y `SUPABASE_OWNER_ID`.
