---
modulo: chokepoints
ruta: `intelligence/cfds_intel/chokepoints`
lenguaje: Python
estado: en curso (#996)
resumen: Buques tanque por día en los pasos estrechos de energía (IMF PortWatch, ADR 0022), sin mirar el futuro.
---

# chokepoints

## Responsabilidad (única)

- Ingesta de `Daily_Chokepoints_Data` de IMF PortWatch para los pasos de `config/chokepoints.toml` (Ormuz, Bab el-Mandeb, Suez, Malaca, Panamá, Bósforo, Buena Esperanza y Dover). Guarda por paso y día `n_tanker`, `n_total` y `capacity_tanker` en `chokepoint_transit_days` (`chokepoint_transit_day.v1`), de solo agregar.
- Anti look-ahead: `available_at` = hora en que nuestra descarga vio esa versión por primera vez, nunca la fecha del dato. Una revisión de PortWatch es una fila nueva; la vieja no se toca.
- Si PortWatch responde un error o una fila rara (paso o nombre que no coincide, cifra negativa o faltante), no guarda nada y sale con 1.
- **No** calcula promedios ni cambios. Es contexto: no suma al puntaje. Cita: "International Monetary Fund, PortWatch, Daily Chokepoint Transit Calls and Trade Volume Estimates".

## Estado

- Ingesta y cron diario (#996). Siguen: conteo de conflicto de GDELT por paso (#997), ruta del gateway (#998) y el globo con datos reales (#999).
