# Contratos entre capas

Todo mensaje o tabla que cruza entre **Rust (engine)**, **Python (intelligence)** y **TypeScript (ui)** se define acá como **JSON Schema**, antes de implementarlo.

- Un archivo por mensaje: `<nombre>.v<versión>.schema.json` (por ejemplo `candle.v1.schema.json`).
- Cambio compatible (agregar un campo opcional): se edita la misma versión.
- Cambio incompatible: se crea `v2` y se mantiene `v1` hasta migrar a todos los consumidores (requiere ADR).
- Precios y montos van como **string decimal** (por ejemplo `"26747.80"`), nunca como número flotante.
- Timestamps en **ISO 8601 UTC**.

## Índice de contratos

Lista de todos los contratos, generada desde `contracts/*.schema.json` (`title` y `description`). Al agregar o cambiar un contrato, regenerala con `python3 tools/docs_index.py` (el CI falla si no está al día). Dónde viaja cada uno y sus reglas se explican en las secciones de abajo.

<!-- indice-de-contratos:inicio (generado por `python3 tools/docs_index.py`; no editar a mano) -->
| Contrato | Título | Qué es (primera oración de `description`) |
|---|---|---|
| [`absorption.v1`](absorption.v1.schema.json) | Absorption v1 | Absorción aproximada desde velas (#916, lección 11.4 de la Academia) |
| [`academy_candle_spread.v1`](academy_candle_spread.v1.schema.json) | Academy candle spread v1 | Respuesta de POST /api/v1/academy/widgets/candle_spread (#925, interactivo de la lección 2.1) |
| [`academy_catalog.v1`](academy_catalog.v1.schema.json) | Academy catalog v1 | El catálogo de la Academia (docs/design/2026-11-academia.md §4 y §5.5, #717) |
| [`academy_event.v1`](academy_event.v1.schema.json) | Academy event v1 | Un evento de progreso de la Academia (docs/design/2026-11-academia.md §4.2, #717), tal como se guarda en academy_events (solo agregar |
| [`academy_lesson_doc.v1`](academy_lesson_doc.v1.schema.json) | Academy lesson doc v1 | El texto de una lección de la Academia (docs/design/2026-11-academia.md §2, #798) |
| [`academy_news_fill.v1`](academy_news_fill.v1.schema.json) | Academy news fill v1 | Respuesta de POST /api/v1/academy/widgets/news_fill (#925, interactivo de la lección 2.3) |
| [`academy_position_pnl.v1`](academy_position_pnl.v1.schema.json) | Academy position P/L v1 | Respuesta de POST /api/v1/academy/widgets/position_pnl (#925, interactivo de la lección 1.2) |
| [`academy_progress.v1`](academy_progress.v1.schema.json) | Academy progress v1 | El estado de la Academia de una persona, calculado por el motor leyendo sus eventos (academy_event.v1) contra el catálogo vigente (docs/design/2026-11-academia… |
| [`academy_session_flow.v1`](academy_session_flow.v1.schema.json) | Academy session flow v1 | Respuesta de POST /api/v1/academy/widgets/session_flow (#967, lecciones 11.5 a 11.7) |
| [`academy_tool_alpha_budget.v1`](academy_tool_alpha_budget.v1.schema.json) | Academy tool alpha budget v1 | El presupuesto global de alfa para la plantilla de pre-registro de la lección 10.2 de la Academia (#925) |
| [`academy_tool_atr.v1`](academy_tool_atr.v1.schema.json) | Academy tool ATR v1 | El ATR con período elegido de la lección 6.1 de la Academia (#925) |
| [`academy_tool_daily_vol.v1`](academy_tool_daily_vol.v1.schema.json) | Academy tool daily volatility v1 | La tabla de volatilidad diaria de la lección 6.3 de la Academia (#925) |
| [`academy_tool_edge_filter.v1`](academy_tool_edge_filter.v1.schema.json) | Academy tool edge filter v1 | El filtro de borde bruto de la lección 10.2 de la Academia (#925) |
| [`academy_tool_fvg_placebo.v1`](academy_tool_fvg_placebo.v1.schema.json) | Academy tool FVG placebo v1 | El caso real del FVG frente al placebo para la lección 5.4 de la Academia (#925) |
| [`academy_tool_r.v1`](academy_tool_r.v1.schema.json) | Academy tool R v1 | El conversor puntos ↔ dinero ↔ R de la lección 7.1 de la Academia (#925) |
| [`academy_tool_streak.v1`](academy_tool_streak.v1.schema.json) | Academy tool streak v1 | El simulador de una mala racha de la lección 7.4 de la Academia (#925) |
| [`academy_tool_trend.v1`](academy_tool_trend.v1.schema.json) | Academy tool trend v1 | La prueba R016 para la lección 10.5 de la Academia (#925) |
| [`ais_position.v1`](ais_position.v1.schema.json) | AIS position v1 | Una posición de un buque de carga o tanque (tipos AIS entre ship_type_min y ship_type_max de config/chokepoints.toml) dentro del radio de un paso estrecho o de… |
| [`ais_vessel_static.v1`](ais_vessel_static.v1.schema.json) | AIS vessel static v1 | Los datos estáticos declarados de un buque (ShipStaticData de AISStream.io) y la categoría que le da Python (cfds_intel.chokepoints.classify, umbrales de [ais.… |
| [`analog_report.v1`](analog_report.v1.schema.json) | Analog report v1 | Análogos históricos de la última ventana de un índice (spec §13, #148, #294) |
| [`auth_enroll.v1`](auth_enroll.v1.schema.json) | Auth enroll v1 | El alta de la cuenta del dueño desde la UI (#960), en dos pedidos con el código de un solo uso que imprime auth_enroll en el Mac mini |
| [`auth_error.v1`](auth_error.v1.schema.json) | Auth error v1 | El cuerpo JSON de un rechazo del ingreso (#960) |
| [`auth_event.v1`](auth_event.v1.schema.json) | Auth event v1 | Un evento del registro de auditoría del ingreso (#960, ADR 0014 §1), tal como se guarda en member_auth_events (migración 0060, solo agregar |
| [`auth_login.v1`](auth_login.v1.schema.json) | Auth login v1 | Body de POST /api/v1/auth/login (#960) |
| [`auth_status.v1`](auth_status.v1.schema.json) | Auth status v1 | El estado del ingreso para la pantalla de la UI (#960, ADR 0014 §1) |
| [`backtest_replay.v1`](backtest_replay.v1.schema.json) | Backtest replay v1 | El backtest visual de una estrategia (#965) |
| [`backtest_run.v1`](backtest_run.v1.schema.json) | Backtest run v1 | Una corrida de backtest del diario (spec §15b, #200) |
| [`backtest_run_curve.v1`](backtest_run_curve.v1.schema.json) | Backtest run curve v1 | La curva de una corrida de backtest (#299) |
| [`backtest_run_detail.v1`](backtest_run_detail.v1.schema.json) | Backtest run detail v1 | El detalle de una corrida de backtest que devuelve el gateway en GET /api/v1/backtest_runs/{run_id} (#299) |
| [`backtest_sweep.v1`](backtest_sweep.v1.schema.json) | Backtest sweep v1 | Barrido de variantes (#1028) |
| [`bruni_lens.v1`](bruni_lens.v1.schema.json) | Bruni lens v1 | La «Lente Bruni» (#968) |
| [`calendar_estimate.v1`](calendar_estimate.v1.schema.json) | Calendar estimate v1 | Una instantánea del pronóstico ('forecast') y del dato anterior ('previous') de un evento del calendario, tal como se veían en la fuente (ADR 0018 §1) |
| [`candle.v1`](candle.v1.schema.json) | Candle v1 | Una vela OHLC |
| [`candle_spread.v1`](candle_spread.v1.schema.json) | Candle spread v1 | Spread (ask − bid) al cierre de una vela, tal como lo dio la fuente (#95) |
| [`change_proposal.v1`](change_proposal.v1.schema.json) | Change proposal v1 | Una propuesta de cambio de un informe de aprendizaje (learning_report.v1, fase 8b, #327), guardada como nació |
| [`change_vote.v1`](change_vote.v1.schema.json) | Change vote v1 | El voto de un miembro sobre una propuesta de cambio (change_proposal.v1, fase 8b, #327) |
| [`change_vote_status.v1`](change_vote_status.v1.schema.json) | Change vote status v1 | Estado de una propuesta de cambio (change_proposal.v1) en un momento, contando sus votos (change_vote.v1) con las reglas de config/votes.toml (spec §1.2) |
| [`chart_export.v1`](chart_export.v1.schema.json) | Chart export v1 | Lo que el motor exporta para la verificación visual y la comparación con una referencia (ROADMAP 3b, #81) |
| [`chokepoint_ais_status.v1`](chokepoint_ais_status.v1.schema.json) | Chokepoint AIS status v1 | El estado de un paso estrecho según el AIS en vivo, calculado por Python (cfds_intel.chokepoints.status, [ais.status] de config/chokepoints.toml, #1032) |
| [`chokepoint_conflict_count.v1`](chokepoint_conflict_count.v1.schema.json) | Chokepoint conflict count v1 | Cuántos eventos de conflicto de GDELT (tabla gdelt_events, ADR 0020) hubo cerca de un paso estrecho en una ventana de días, calculado por Python (ADR 0022 §1,… |
| [`chokepoint_presence_day.v1`](chokepoint_presence_day.v1.schema.json) | Chokepoint presence day v1 | Presencia de buques en una celda de 0,1° durante un día UTC, dentro de la caja de un paso estrecho o de una ruta clave, según el conjunto «AIS vessel presence»… |
| [`chokepoint_transit_day.v1`](chokepoint_transit_day.v1.schema.json) | Chokepoint transit day v1 | Un día de tránsitos por un paso estrecho según IMF PortWatch (Daily_Chokepoints_Data), tal como lo leyó la ingesta (ADR 0022 §3 y §4, #995) |
| [`cloud_sync_run.v1`](cloud_sync_run.v1.schema.json) | Cloud sync run v1 | Una fila de auditoría de la sincronización de un solo sentido Mac mini → Supabase (ADR 0019 fase 3b, #962) |
| [`composite_alert_event.v1`](composite_alert_event.v1.schema.json) | Composite alert event v1 | Un aviso de una alerta compuesta (#1121) |
| [`copilot_event.v1`](copilot_event.v1.schema.json) | Copilot event v1 | Un evento de la respuesta del copiloto local (#1124, #1125) |
| [`copilot_request.v1`](copilot_request.v1.schema.json) | Copilot request v1 | Una pregunta al copiloto local (#1124, #1125, épica #1031) |
| [`crisis_exam_catalog.v1`](crisis_exam_catalog.v1.schema.json) | Crisis exam catalog v1 | Los exámenes de crisis de la Academia (#1040) |
| [`crisis_exam_result.v1`](crisis_exam_result.v1.schema.json) | Crisis exam result v1 | La nota del motor de un examen de crisis (#1040) |
| [`crisis_exam_view.v1`](crisis_exam_view.v1.schema.json) | Crisis exam view v1 | Lo que ve el alumno en un examen de crisis (#1040) en el punto de control actual |
| [`daily_brief.v1`](daily_brief.v1.schema.json) | Daily brief v1 | El brief diario (#1122, épica #1031) |
| [`daily_candle.v1`](daily_candle.v1.schema.json) | Daily candle v1 | Vela diaria de un instrumento (#103), para los análogos v1 y las medidas propias de sentimiento (ADR 0004 y 0005) |
| [`daily_drawdown.v1`](daily_drawdown.v1.schema.json) | Daily drawdown v1 | Caída desde el máximo de una vela diaria cerrada de un instrumento (#213, spec §9.1) |
| [`daily_indicator.v1`](daily_indicator.v1.schema.json) | Daily indicator v1 | Indicadores de una vela diaria cerrada de un instrumento (#148, spec §13) |
| [`daily_vol_tercile.v1`](daily_vol_tercile.v1.schema.json) | Daily volatility tercile v1 | Tercio de la volatilidad realizada de una vela diaria cerrada frente a su propia historia (spec §13 y spec ML §3) |
| [`degree_day.v1`](degree_day.v1.schema.json) | Degree day v1 | Grados-día de un día y una región de EE |
| [`economic_event.v1`](economic_event.v1.schema.json) | Economic event v1 | Un evento del calendario económico (#91) |
| [`eia_release.v1`](eia_release.v1.schema.json) | EIA release v1 | Una publicación de un informe semanal de la EIA (ADR 0021 §3.1 y §5) |
| [`eia_weekly_value.v1`](eia_weekly_value.v1.schema.json) | EIA weekly value v1 | Un valor semanal de una serie de la EIA leído por su API v2 (ADR 0021 §3 y §5) |
| [`emotional_state.v1`](emotional_state.v1.schema.json) | Emotional state v1 | Estados emocionales de la spec §9.1 (#220) de un instrumento en un momento |
| [`exam_result.v1`](exam_result.v1.schema.json) | Exam result v1 | La calificación del motor de una sesión de replay de la Academia (docs/design/2026-11-academia.md §5.4, #720) |
| [`fomc_statement_novelty.v1`](fomc_statement_novelty.v1.schema.json) | FOMC statement novelty v1 | Cuánto cambió el texto de un comunicado del FOMC respecto del comunicado anterior (#668), con un método |
| [`fund_movement.v1`](fund_movement.v1.schema.json) | Fund movement v1 | Un aporte o retiro del fondo del grupo ya liquidado (spec §14, #179) |
| [`fund_summary.v1`](fund_summary.v1.schema.json) | Fund summary v1 | Resumen del fondo del grupo (spec §14, #312) |
| [`futures_bar.v1`](futures_bar.v1.schema.json) | Futures bar v1 | Una barra de 1 minuto de un futuro, tal como la publica la fuente (ADR 0011, #247; hoy Databento, esquema ohlcv-1m) |
| [`futures_bar_1d.v1`](futures_bar_1d.v1.schema.json) | Futures daily bar v1 | Una vela diaria de un futuro tal como la publica la fuente (#522; hoy Databento, esquema ohlcv-1d) |
| [`fvg_event.v1`](fvg_event.v1.schema.json) | FVG event v1 | Un fair value gap (definición de la spec §5.4) con su creación, toque, mitad, llenado, vencimiento y reacción, evaluado con velas cerradas hasta as_of (spec §5… |
| [`fx_rate.v1`](fx_rate.v1.schema.json) | FX rate v1 | Un tipo de cambio diario de referencia, tal como lo publicó la fuente (ADR 0013 §4 |
| [`gateway_ais_status.v1`](gateway_ais_status.v1.schema.json) | Gateway AIS status v1 | Respuesta de GET /api/v1/ais/status del gateway (#1033) |
| [`gateway_ais_track.v1`](gateway_ais_track.v1.schema.json) | Gateway AIS track v1 | Respuesta de GET /api/v1/ais/track?mmsi=… del gateway (#1033) |
| [`gateway_ais_vessels.v1`](gateway_ais_vessels.v1.schema.json) | Gateway AIS vessels v1 | Respuesta de GET /api/v1/ais/vessels del gateway (#1033) |
| [`gateway_calendar.v1`](gateway_calendar.v1.schema.json) | Gateway calendar v1 | Respuesta de GET /api/v1/calendar[?from=<UTC>][&to=<UTC>] del gateway (#600) |
| [`gateway_chart_events.v1`](gateway_chart_events.v1.schema.json) | Gateway chart events v1 | Respuesta de GET /api/v1/chart/events?instrument=<id>&timeframe=<15m\|1h\|1d>[&source=<ig\|futures\|ibkr>][&from=<UTC>][&to=<UTC>] del gateway (#1034, épica #1031) |
| [`gateway_chokepoint_presence.v1`](gateway_chokepoint_presence.v1.schema.json) | Gateway chokepoint presence v1 | Respuesta de GET /api/v1/chokepoints/presence del gateway (ADR 0025 §1, #1107) |
| [`gateway_chokepoint_tension.v1`](gateway_chokepoint_tension.v1.schema.json) | Gateway chokepoint tension v1 | Respuesta de GET /api/v1/chokepoints/tension del gateway (#1119) |
| [`gateway_chokepoints.v1`](gateway_chokepoints.v1.schema.json) | Gateway chokepoints v1 | Respuesta de GET /api/v1/chokepoints del gateway (ADR 0022, #998) |
| [`gateway_composite_alerts.v1`](gateway_composite_alerts.v1.schema.json) | Gateway composite alerts v1 | Respuesta de GET /api/v1/alerts/composite del gateway (#1121) |
| [`gateway_correlation.v1`](gateway_correlation.v1.schema.json) | Gateway correlation v1 | Respuesta de GET /api/v1/analytics/correlation del gateway (#1039, épica #1031) |
| [`gateway_dark_fleet.v1`](gateway_dark_fleet.v1.schema.json) | Gateway dark fleet v1 | Respuesta de GET /api/v1/ais/dark-fleet del gateway (#1120) |
| [`gateway_degree_days.v1`](gateway_degree_days.v1.schema.json) | Gateway degree days v1 | Respuesta de GET /api/v1/degree-days del gateway (ADR 0027, #1130) |
| [`gateway_energy.v1`](gateway_energy.v1.schema.json) | Gateway energy v1 | Respuesta de GET /api/v1/energy del gateway (#882) |
| [`gateway_event_study.v1`](gateway_event_study.v1.schema.json) | Gateway event study v1 | Respuesta de GET /api/v1/analytics/event-study del gateway (#1038, épica #1031) |
| [`gateway_gex.v1`](gateway_gex.v1.schema.json) | Gateway GEX v1 | Respuesta de GET /api/v1/gex (#1086) |
| [`gateway_ibkr_bars.v1`](gateway_ibkr_bars.v1.schema.json) | Gateway IBKR bars v1 | Respuesta de GET /api/v1/ibkr/bars?instrument=<id>&timeframe=<tf>[&limit=<n>][&before=<UTC>] del gateway (#551) |
| [`gateway_ibkr_watchlist.v1`](gateway_ibkr_watchlist.v1.schema.json) | Gateway IBKR watchlist v1 | Respuesta de GET /api/v1/ibkr/watchlist del gateway (#551) |
| [`gateway_instruments.v1`](gateway_instruments.v1.schema.json) | Gateway instruments v1 | Respuesta de GET /api/v1/instruments del gateway (#231) |
| [`gateway_journal.v1`](gateway_journal.v1.schema.json) | Gateway journal v1 | El diario de paper que devuelve el gateway en GET /api/v1/journal (#615) para la vista Diario de la UI |
| [`gateway_journal_notes.v1`](gateway_journal_notes.v1.schema.json) | Gateway journal notes v1 | Respuesta de GET /api/v1/journal/notes[?limit=<n>] del gateway (#923) |
| [`gateway_news.v1`](gateway_news.v1.schema.json) | Gateway news v1 | Respuesta de GET /api/v1/news[?limit=<n>][&before=<UTC>][&feed=<feed>] del gateway (#600) |
| [`gateway_prediction_markets.v1`](gateway_prediction_markets.v1.schema.json) | Gateway prediction markets v1 | Respuesta de GET /api/v1/prediction-markets del gateway (ADR 0028, #1130) |
| [`gateway_seasonality.v1`](gateway_seasonality.v1.schema.json) | Gateway seasonality v1 | Respuesta de GET /api/v1/analytics/seasonality del gateway (#1037, épica #1031) |
| [`gateway_tankers.v1`](gateway_tankers.v1.schema.json) | Gateway tankers v1 | Respuesta de GET /api/v1/tankers (#1049) |
| [`gateway_vessels.v1`](gateway_vessels.v1.schema.json) | Gateway vessels v1 | Respuesta de GET /api/v1/vessels del gateway (ADR 0022 fase 2, #1016) |
| [`gdelt_article.v1`](gdelt_article.v1.schema.json) | GDELT article v1 | Una nota del GKG 2.1 de GDELT filtrada por los temas de config/gdelt.toml (ADR 0020 §2.1, #876) |
| [`gdelt_batch.v1`](gdelt_batch.v1.schema.json) | GDELT batch v1 | Un intento de leer un archivo de un lote de 15 minutos de GDELT 2.0 (ADR 0020 §3 y §6, #876), haya salido bien o no |
| [`gdelt_event.v1`](gdelt_event.v1.schema.json) | GDELT event v1 | Un evento de GDELT 2.0 (tabla Events) de geopolítica (ADR 0020 §2.2, #876) |
| [`gex_snapshot.v1`](gex_snapshot.v1.schema.json) | GEX snapshot v1 | Una foto de la exposición gamma (GEX) del SPX calculada por Python (cfds_intel.gex, config/gex.toml, ADR 0026 en propuesta; #1085) |
| [`ibkr_bar.v1`](ibkr_bar.v1.schema.json) | IBKR bar v1 | Una vela CERRADA tal como la da IBKR como fuente de datos (#536) |
| [`ibkr_live_bar.v1`](ibkr_live_bar.v1.schema.json) | IBKR live bar v1 | Cada mensaje (campo data de un evento SSE) de GET /api/v1/ibkr/live?instrument=<id>&timeframe=<tf> del gateway (#558) |
| [`imbalance.v1`](imbalance.v1.schema.json) | Imbalance v1 | Desequilibrio aproximado desde el precio al cierre de una vela (spec §5.4.1, #231) |
| [`instrument.v1`](instrument.v1.schema.json) | Instrument v1 | Un instrumento operable o de contexto |
| [`journal_note.v1`](journal_note.v1.schema.json) | Journal note v1 | Una nota del Diario (herramienta tool.journal_notes, lección 3.4, #923) |
| [`kill_switch_request.v1`](kill_switch_request.v1.schema.json) | Kill switch request v1 | El pedido manual para activar el kill switch del broker simulado (#869) |
| [`lab_job_event.v1`](lab_job_event.v1.schema.json) | Lab job event v1 | Un paso de un trabajo del laboratorio de estrategias (docs/design/2026-11-laboratorio.md §5, #710, #774) |
| [`lab_job_request.v1`](lab_job_request.v1.schema.json) | Lab job request v1 | El pedido de una corrida del laboratorio de estrategias (docs/design/2026-11-laboratorio.md §5, #710, #774) |
| [`lab_report.v1`](lab_report.v1.schema.json) | Lab report v1 | Informe de una corrida del laboratorio de estrategias (docs/design/2026-11-laboratorio.md §3, #710) |
| [`lab_trial.v1`](lab_trial.v1.schema.json) | Lab trial v1 | Una variante probada en el laboratorio de estrategias (docs/design/2026-11-laboratorio.md §2.2, #710) |
| [`learning_report.v1`](learning_report.v1.schema.json) | Learning report v1 | Informe de aprendizaje continuo (fase 8b, spec §15b, #327), armado solo con el diario (proposal.v1 + outcome.v1) de un período |
| [`liquidity_level.v1`](liquidity_level.v1.schema.json) | Liquidity level v1 | Un nivel del mapa de liquidez (spec §5.4.1, #231) |
| [`liquidity_stats.v1`](liquidity_stats.v1.schema.json) | Liquidity stats v1 | Agregados de FVG (fvg_event.v1) o de gaps de apertura (opening_gap.v1) de un grupo |
| [`liquidity_view.v1`](liquidity_view.v1.schema.json) | Liquidity view v1 | Respuesta de GET /api/v1/liquidity?instrument=<id>[&timeframe=15m\|1h\|1d][&source=ig\|futures\|ibkr\|auto][&before=<UTC>] del gateway (#231) |
| [`ml_experiment.v1`](ml_experiment.v1.schema.json) | ML experiment v1 | Un entrenamiento y evaluación walk-forward del modelo de ML v1 (docs/spec/ml-v1.md §7, ADR 0003 §D) |
| [`ml_experiment_entry.v1`](ml_experiment_entry.v1.schema.json) | ML experiment entry v1 | Respuesta del gateway en GET /api/v1/ml/experiments (#426) |
| [`ml_features.v1`](ml_features.v1.schema.json) | ML features v1 | Variables de una propuesta para el modelo de ML v1 que no viajan en proposal.v1 (docs/spec/ml-v1.md §3, #158) |
| [`ml_label.v1`](ml_label.v1.schema.json) | ML label v1 | Etiqueta de una propuesta para el modelo de ML v1, sin P/L (docs/spec/ml-v1.md §1, #399, opción C del dueño) |
| [`ml_label_run.v1`](ml_label_run.v1.schema.json) | ML label run v1 | Una corrida de etiquetas sin P/L (#399) |
| [`news_interpretation.v1`](news_interpretation.v1.schema.json) | News interpretation v1 | Interpretación automática de una noticia de news_item.v1 (spec §9, #122) |
| [`news_item.v1`](news_item.v1.schema.json) | News item v1 | Una noticia de una fuente aprobada (ADR 0006), tal como la publicó la fuente (#109) |
| [`official_release.v1`](official_release.v1.schema.json) | Official release v1 | Una publicación oficial programada o no programada (ADR 0016) |
| [`opening_gap.v1`](opening_gap.v1.schema.json) | Opening gap v1 | Un gap de apertura diario (spec §5.4.1, #231) |
| [`ops_event.v1`](ops_event.v1.schema.json) | Ops event v1 | Un evento de la operación (#314) |
| [`ops_status.v1`](ops_status.v1.schema.json) | Ops status v1 | Estado de la operación y del riesgo del broker simulado (fase 9, #314), para la UI |
| [`option_chain_quote.v1`](option_chain_quote.v1.schema.json) | Option chain quote v1 | Un contrato de la cadena de opciones diferida del SPX tal como se leyó (ADR 0026, propuesta; #1085) |
| [`order.v1`](order.v1.schema.json) | Order v1 | Una orden de mercado para el broker (fase 7, #278) |
| [`order_report.v1`](order_report.v1.schema.json) | Order report v1 | Qué pasó con una orden (order.v1) en el broker simulado (fase 7, #278) |
| [`outcome.v1`](outcome.v1.schema.json) | Outcome v1 | El resultado de una propuesta del diario (spec §15b) |
| [`paper_account.v1`](paper_account.v1.schema.json) | Paper account v1 | Estado de la cuenta del broker simulado (fase 7, #278) al cierre de la última vela (as_of) |
| [`paper_comparison.v1`](paper_comparison.v1.schema.json) | Paper comparison v1 | Comparación de paper trading (registro del broker simulado) contra el backtest del mismo período, sobre las mismas velas cerradas y la misma config (fase 8, #3… |
| [`pine_export.v1`](pine_export.v1.schema.json) | Pine export v1 | Respuesta de GET /api/v1/pine del gateway (#944) |
| [`position.v1`](position.v1.schema.json) | Position v1 | Una posición abierta del broker simulado (fase 7, #278), valuada al cierre de la última vela (as_of) |
| [`prediction_market_quote.v1`](prediction_market_quote.v1.schema.json) | Prediction market quote v1 | Foto de un mercado binario (Sí/No) de Kalshi o Polymarket tal como lo publica su API pública, a la hora de nuestra lectura (ADR 0028, #1129) |
| [`prop_rules.v1`](prop_rules.v1.schema.json) | Prop firm rules v1 | Reglas de una cuenta fondeada (docs/design/2026-11-academia.md §6.1, #802) |
| [`prop_sim_request.v1`](prop_sim_request.v1.schema.json) | Prop firm simulation request v1 | Pedido del simulador de cuentas fondeadas (docs/design/2026-11-academia.md §6.2, #802 y #803) |
| [`prop_sim_result.v1`](prop_sim_result.v1.schema.json) | Prop firm simulation result v1 | Resultado del simulador de cuentas fondeadas (docs/design/2026-11-academia.md §6.2, #802 y #803) |
| [`proposal.v1`](proposal.v1.schema.json) | Proposal v1 | Una propuesta de operación del diario (spec §15b) |
| [`quiz_answer.v1`](quiz_answer.v1.schema.json) | Quiz answer v1 | Las respuestas de un examen de preguntas de la Academia (docs/design/2026-11-academia.md §5.5, #717) |
| [`quiz_result.v1`](quiz_result.v1.schema.json) | Quiz result v1 | La corrección del motor de un examen de preguntas de la Academia (docs/design/2026-11-academia.md §5.5, #717) |
| [`reference_rate.v1`](reference_rate.v1.schema.json) | Reference rate v1 | Un valor diario de un tipo de referencia de la financiación nocturna (#79), tal como lo publicó la fuente |
| [`release_actual.v1`](release_actual.v1.schema.json) | Release actual v1 | El dato real de una serie oficial para un mes de referencia, tal como lo daba la fuente oficial al leerlo (ADR 0018 §2) |
| [`replay_flow_answer.v1`](replay_flow_answer.v1.schema.json) | Replay flow answer v1 | La respuesta del estudiante en un toque de un examen de flujo de la Academia (#981, lección 11.7) |
| [`replay_judgement.v1`](replay_judgement.v1.schema.json) | Replay judgement v1 | Un juicio del alumno en la práctica de las reglas de Bruni (#968) |
| [`replay_mark.v1`](replay_mark.v1.schema.json) | Replay mark v1 | Un nivel o un pivote que marca el estudiante en el replay de la Academia (#720), con el cursor del momento |
| [`replay_order.v1`](replay_order.v1.schema.json) | Replay order v1 | Una entrada que marca el estudiante en el replay de la Academia (#720), con el cursor del momento |
| [`replay_session.v1`](replay_session.v1.schema.json) | Replay session v1 | Una sesión de replay de la Academia (docs/design/2026-11-academia.md §5, #720) |
| [`replay_step.v1`](replay_step.v1.schema.json) | Replay step v1 | Las velas nuevas de un paso del replay de la Academia (#720) |
| [`replay_vwap_answer.v1`](replay_vwap_answer.v1.schema.json) | Replay VWAP answer v1 | La marca del estudiante en un examen VWAP de la Academia (#1089, lección 11.8) |
| [`risk_preview.v1`](risk_preview.v1.schema.json) | Risk preview v1 | Vista previa de riesgo del laboratorio (docs/design/2026-11-laboratorio.md §4.1, #777) |
| [`sanctioned_vessel.v1`](sanctioned_vessel.v1.schema.json) | Sanctioned vessel v1 | Un buque de la lista SDN de OFAC (ADR 0024, propuesta; apagado por config/tankers.toml hasta su aprobación) |
| [`sentiment.v1`](sentiment.v1.schema.json) | Sentiment index v1 | Índice de sentimiento v1 de un instrumento (spec §9.1, #213) |
| [`sentiment_observation.v1`](sentiment_observation.v1.schema.json) | Sentiment observation v1 | Un dato crudo de una fuente de sentimiento (#25, #27), tal como lo publicó la fuente |
| [`session_vwap.v1`](session_vwap.v1.schema.json) | Session VWAP v1 | VWAP de sesión con bandas de desviación estándar de las velas de una vista (#1087), un valor por vela |
| [`spec_validation.v1`](spec_validation.v1.schema.json) | Spec validation v1 | Resultado de validar un strategy_spec.v1 contra el catálogo del motor (strategy_catalog.v1), config/risk.toml y la separación de datos (docs/design/2026-11-lab… |
| [`strategy_catalog.v1`](strategy_catalog.v1.schema.json) | Strategy catalog v1 | Lo que el laboratorio de estrategias sabe correr (docs/design/2026-11-laboratorio.md §1.1, #710) |
| [`strategy_spec.v1`](strategy_spec.v1.schema.json) | Strategy spec v1 | Una estrategia del laboratorio descrita con bloques (docs/design/2026-11-laboratorio.md §1.3, #710) |
| [`tanker_estimate.v1`](tanker_estimate.v1.schema.json) | Tanker estimate v1 | Una foto de un buque tanque, calculada por Python (cfds_intel.tankers snapshot, config/tankers.toml, #1048) con las tablas AIS del ADR 0022 |
| [`ticket_costs.v1`](ticket_costs.v1.schema.json) | Ticket costs v1 | Respuesta de GET /api/v1/paper/costs?instrument_id=…&side=…&size=…&nights=…[&price=…][&at=AAAA-MM-DD] (#922; at, #925) |
| [`ticket_verdict.v1`](ticket_verdict.v1.schema.json) | Ticket verdict v1 | Lo que respondería el módulo de riesgo a una orden (order.v1) **sin enviarla** (fase 7, #278) |
| [`tradingview_alert.v1`](tradingview_alert.v1.schema.json) | TradingView alert v1 | Una alerta de TradingView recibida por el webhook del gateway y guardada en tradingview_alerts (#944) |
| [`tradingview_webhook.v1`](tradingview_webhook.v1.schema.json) | TradingView webhook v1 | El cuerpo que TradingView manda por POST a /api/v1/tradingview/webhook (#944) |
| [`treasury_yield.v1`](treasury_yield.v1.schema.json) | Treasury yield v1 | Un rendimiento diario de la curva par del Tesoro de EE |
| [`variance_sim_report.v1`](variance_sim_report.v1.schema.json) | Variance simulation report v1 | Informe del simulador de varianza (docs/design/2026-11-laboratorio.md §4.2, #801) |
| [`variance_sim_request.v1`](variance_sim_request.v1.schema.json) | Variance simulation request v1 | Pedido del simulador de varianza (docs/design/2026-11-laboratorio.md §4.2, #801) |
| [`vessel_position.v1`](vessel_position.v1.schema.json) | Vessel position v1 | Congelado desde #1032 |
| [`vix_daily.v1`](vix_daily.v1.schema.json) | VIX daily v1 | Un día del Cboe Volatility Index (VIX) |
| [`walk_forward_report.v1`](walk_forward_report.v1.schema.json) | Walk-forward report v1 | Evaluación de la Fase 5 (ROADMAP, #298) de un instrumento |
| [`whatif_impact.v1`](whatif_impact.v1.schema.json) | What-if impact v1 | Qué les pasaría a las posiciones PAPER abiertas si se repitieran las reacciones históricas de un shock (#1041) |
| [`whatif_report.v1`](whatif_report.v1.schema.json) | What-if report v1 | Episodios históricos de cada shock de config/whatif.toml y cómo reaccionaron los objetivos (#1041, ¿Y si…?) |
<!-- indice-de-contratos:fin -->

## Dónde viajan los mensajes

### Redis Streams (tiempo real)

| Stream | Contenido | ID de la entrada |
|---|---|---|
| `candles.v1.<instrumento>.<timeframe>` (ej. `candles.v1.US100.15m`) | Campo `data` = JSON de `candle.v1`. **Solo velas cerradas.** | `<inicio de la vela en ms>-0`: ordena y evita duplicados |
| `lab_jobs.v1.<job_id>` (#775) | Campo `data` = JSON de `lab_job_event.v1`. Lo publica el `lab_worker`; el gateway lo pasa a SSE. Vence solo: la fuente de verdad es `lab_job_events` en PostgreSQL. | `<seq>-0` (el `seq` del evento): ordena y evita duplicados |

Lo publica `cfds-storage::CandlePublisher` (Rust). Los consumidores (Python, UI) leen con `XREAD`/`XRANGE`.

### PostgreSQL (histórico)

El esquema es el de `infra/migrations/` (fuente de verdad), aplicado con `cfds-storage::PgStore::migrate`.
La tabla `candles` tiene las mismas columnas que `candle.v1` (`start` se llama `start_at`; precios `NUMERIC` exactos).
Python puede **leerla**, pero solo el motor en Rust **escribe** velas.

### Diario (spec §15b)

| Contrato | Contenido |
|---|---|
| `proposal.v1` | Una propuesta: instrumento, dirección, hora, entrada de referencia, stop, TP1, tamaño, apalancamiento, puntaje con su desglose por señal y gatillos. Id propio e idempotente. Opcional `shown` (#333, cambio compatible): la probabilidad mostrada §13 tal como se mostró (`estimate` con su intervalo, o `insufficient`); la guardan las propuestas de paper (columna `shown`, migración 0036), las del backtest no. |
| `outcome.v1` | Su resultado, `simulated` o `real`: entrada, cada salida (hora, precio, fracción y motivo), costos, P/L bruto y neto (con signo), si tocó TP1 o el stop. |

Los escribe el motor (`cfds-journal`, tablas `proposals` y `outcomes` de `infra/migrations/0002_journal.sql`); los lee el aprendizaje en Python. Las columnas tienen los mismos nombres que los contratos; `breakdown`, `triggers` y `exits` son `JSONB` con la forma del contrato. Montos en la moneda del instrumento.

| Contrato | Tabla | Contenido |
|---|---|---|
| `backtest_run.v1` | `backtest_runs` | Una corrida de backtest (#200): `run_id`, instrumentos, timeframe de decisión, período `[from, to)`, `config_sha256` (SHA-256 de los archivos de `config/` que leyó, cada uno con su nombre), capital inicial, costos usados (slippage y costos de cada instrumento), noticias (intérprete, modelo, `published_from` del corte del ADR 0008 §5 y cantidad de interpretaciones, o `null`), resumen de métricas (decimales como texto, `null` si no están definidas) y `started_at`/`finished_at` en UTC. |
| `backtest_run_curve.v1` | `backtest_run_curves` | La curva de una corrida (#299): capital al cierre de cada día con el drawdown de ese día (lo calcula el motor; su máximo es `max_drawdown`) y comprar y mantener de cada instrumento con los mismos costos. Una por corrida, de solo agregar. |
| `backtest_run_detail.v1` | (respuesta del gateway) | `GET /api/v1/backtest_runs/{run_id}` (#299): la corrida (`backtest_run.v1`), su curva (o `null`) y sus operaciones (`proposal.v1` con su `outcome.v1` simulado o `null`). Solo junta contratos existentes. |
| `gateway_journal.v1` | (respuesta del gateway) | `GET /api/v1/journal[?limit=<n>]` (#615): el diario de paper para la vista Diario: las propuestas con `source = paper` (`proposal.v1`), de la señal más nueva a la más vieja, con su `outcome.v1` simulado o `null`, y el `limit` aplicado. Solo junta contratos existentes; solo lectura. |
| `journal_note.v1` | `journal_notes` | Notas del Diario (#923, herramienta `tool.journal_notes`): ¿seguí el plan? (`yes`, `partly`, `no`), ¿qué pasó? y ¿qué cambio?, con la hora UTC en que la guardó el motor. Texto libre de la persona; de solo agregar, idempotente por el `id` (UUID) que elige la UI. El pedido de la UI es `$defs/draft`. |
| `gateway_journal_notes.v1` | (respuesta del gateway) | `GET /api/v1/journal/notes[?limit=<n>]` (#923): las notas (`journal_note.v1`), de la más nueva a la más vieja, y el `limit` aplicado. |
| `tradingview_alert.v1` | `tradingview_alerts` | Una alerta de TradingView recibida por el webhook del gateway (#944, migración 0059): hora de recepción en UTC, `ticker`, `exchange`, `interval`, `price` (decimal en texto) y `alert_time` tal como los mandó TradingView, y el `message`. **Solo informativa**: nada del motor la lee para decidir. De solo agregar. `GET /api/v1/tradingview/alerts[?limit=<n>]` devuelve un array, la más nueva primero; la muestran la Terminal y el Diario. |
| `tradingview_webhook.v1` | (pedido al gateway) | El cuerpo que TradingView manda a `POST /api/v1/tradingview/webhook` (#944): `secret` (comparado en tiempo constante con `[tradingview] secret_env`; nunca se guarda) y `message`, más `ticker`, `exchange`, `interval`, `price` y `time` opcionales. Ver `docs/guides/tradingview-alertas.md`. |

- Las operaciones de una corrida son las filas de `proposals` con el mismo `run_id`: `proposal.v1` no cambia.
- `metrics.kill_switch_events` y `metrics.kill_switch_reset_business_days` (opcionales, #277): cada activación (`activated`) y cada reactivación del backtest (`reset`), con su hora y el capital, y cuántos días hábiles espera el backtest para reactivar (solo backtest; en vivo no existe).
- `metrics.kill_switch_at` (opcional, #273): cuándo se activó el kill switch por drawdown (`config/risk.toml` `max_drawdown_pct`). Desde ahí el recorrido no abre nada más; ausente si no se activó.
- `costs.spread_source` (opcional, #267): `measured` en las corridas con velas de IG (el filtro de spread §7.3 usa el spread medido) y `config` en las corridas con velas de futuros (`backtest_run --fuente futuros`): sin spread medido del CFD para esas fechas, los costos usan el spread típico de config y el filtro §7.3 no se aplica. Esas corridas guardan todo bajo el instrumento derivado (por ejemplo `US500.FUT`).
- Tabla de **solo agregar** (`infra/migrations/0012_backtest_runs.sql`, trigger). `from` y `to` se llaman `from_at` y `to_at`. `costs`, `news` y `metrics` son `JSONB` con la forma del contrato, y `news` es `NULL` sin noticias.
- **Idempotente por `run_id`:** guardar otra vez la misma corrida (todo igual salvo `started_at` y `finished_at`) no guarda nada y conserva la primera. Con otro contenido es un error: un `run_id` no se reusa.
- La escribe el motor al terminar `backtest_run` con `run_id` (`cfds_journal::pg::PgJournal::record_run`). La lee el aprendizaje en Python.

### Ingreso con contraseña y TOTP (#960, ADR 0014 §1)

Entre el gateway (`cfds_gateway::auth`, con la lógica en `cfds-auth`) y la UI. Una sola cuenta, la del dueño. Nada de esto lleva secretos en claro: la contraseña viaja solo en el pedido de ingreso o alta, y la sesión va en una cookie `HttpOnly` que el JavaScript no lee. Guía: `docs/guides/login-2fa.md`.

| Contrato | Tabla | Contenido |
|---|---|---|
| `auth_status.v1` | (respuesta del gateway) | `GET /api/v1/auth/status`, sin sesión: si hay cuenta (`enrolled`), si la API pide sesión (`required`), si la cookie de este pedido vale y hasta cuándo, y si el ingreso está disponible (falta `CFDS_AUTH_KEY`). |
| `auth_login.v1` | (pedido al gateway) | `POST /api/v1/auth/login`: email, contraseña y **un** segundo factor (`code` TOTP de 6 dígitos o `recovery_code`). La respuesta 200 es `$defs/reply` más la cookie de sesión; también la de `logout` y `logout_all`. |
| `auth_enroll.v1` | (pedidos al gateway) | El alta en dos pasos con el código de `auth_enroll`: `enroll/start` devuelve la URI `otpauth://` (el QR lo dibuja la UI) y el secreto en base32; `enroll/finish` (email, contraseña y el primer código) devuelve los códigos de recuperación, una sola vez, y la cookie. |
| `auth_error.v1` | (respuesta del gateway) | El rechazo: `error` (`no_session`, `invalid`, `locked` con `locked_until`, `rate_limited`, `not_enrolled`, `already_enrolled`, `invalid_enroll_code`, `bad_input`, `unavailable`) y un `message` para mostrar. Toda ruta protegida de `/api` sin sesión responde 401 con `no_session`. |
| `auth_event.v1` | `member_auth_events` | Registro de auditoría del ingreso (migración 0060): alta, ingreso bueno o fallido, bloqueo, código de recuperación usado, cierre de sesiones y reseteo, con hora UTC y un `detail` sin secretos. De solo agregar. |

### Modelo de ML v1 (#158, `docs/spec/ml-v1.md`)

| Contrato | Tabla | Contenido |
|---|---|---|
| `ml_features.v1` | `ml_features` | Variables de una propuesta que no viajan en `proposal.v1` (spec ML §3): `proposal_id`, `as_of` (= `signal_at`), `atr14_m15` (string decimal, > 0), `realized_vol_tercile` (`low`/`mid`/`high`) y `session_band` (`open`/`mid`/`close`). |

- Una fila por propuesta, de **solo agregar** (`infra/migrations/0013_ml_features.sql`, trigger): una variable ya armada no cambia (sin repintado). La escribe el motor (`cfds_journal::ml_features`, desde `backtest_run` con `run_id`). Si a una propuesta le falta alguna variable (calentamiento), no hay fila: no se rellena.
- La arma el motor en Rust, solo con información al cierre de la vela de la señal. La escriben `backtest_run` con `run_id` y el ejemplo `ml_dataset` (#399).
- La lee Python (`cfds_intel.models.dataset`), junto con `proposals` y `outcomes` de una corrida de `backtest_runs`, o con `ml_labels` (abajo).

| Contrato | Tabla | Contenido |
|---|---|---|
| `ml_label_run.v1` | `ml_label_runs` | Una corrida de etiquetas sin P/L (#399): `run_id`, `instrument_id` (por ejemplo `US500.FUT`), `candle_source` (`futures` o `ig`), período de los datos `[from, to)` (inicio de la primera vela de 15m y fin de la última), `method` y `config_sha256`. Idempotente por `run_id`: otro contenido con el mismo `run_id` es un error. |
| `ml_label.v1` | `ml_labels` | Etiqueta de una propuesta sin P/L (spec ML §1, #399): `proposal_id`, `signal_at`, `y` (0 o 1), `exit_reason` (`tp1`, `stop`, `time` o `forced`), `resolved_at` (fin de la vela en la que se conoce el resultado, para la purga) y `method` (`mid_no_costs`: precio medio, sin costos ni financiación). |

- Las dos tablas son de **solo agregar** (`infra/migrations/0037_ml_labels.sql`, trigger). Una etiqueta por propuesta **resuelta**. Si los datos terminan antes del resultado, no hay fila.
- La escribe el motor (`cfds_journal::ml_label`, ejemplo `ml_dataset` de `cfds-backtest`) junto con las `proposals` (`source = 'backtest'`, con su `run_id`) y las `ml_features` de la misma corrida. No hay fila en `backtest_runs` ni en `outcomes`: esas corridas no tienen P/L (las tasas de financiación no cubren 2011–2019).
- La lee Python (#400): el período de `ml_label_runs` y las `proposals` del `run_id` con `ml_labels` y `ml_features`.

| Contrato | Tabla | Contenido |
|---|---|---|
| `ml_experiment.v1` | `ml_experiments` | Un entrenamiento y evaluación walk-forward (spec ML §7): id propio (SHA-256 de código, corrida, configuración y datos), versión del código (commit de git), corrida de `backtest_runs` o, con `label_source = ml_label_runs` (opcional, #409), de `ml_label_runs`, variables, hiperparámetros, cada ventana (con su motivo si no entrenó), métricas de B0, B1 y M1 (números: no son dinero) y el resultado: `suspended`, `m1_improves` o `b1_stays`. |

- Se registran **todos**, también los que no funcionan o quedan en suspenso. Sirve para el Sharpe deflactado y el PBO de la fase 5.
- Tabla de **solo agregar** (`infra/migrations/0015_ml_experiments.sql`): las columnas de arriba más `document`, el `JSONB` con el documento entero. El mismo experimento no se repite.
- Lo escribe Python (`python -m cfds_intel.models.experiment <run_id>`).
- `calibration` (opcional, #433, cambio compatible): la calibración por grupos de la predicción (spec ML §6) sobre todas las validaciones juntas, la misma que muestra el informe. Lleva `bins` (de `config/ml.toml`), `interval` (`wilson_95`) y, por modelo en `pooled`, cada grupo con `p_min` y `p_max` (desde/hasta), `n`, `mean_predicted`, `observed` y el intervalo `low`/`high`. Falta en los experimentos guardados antes de #433 y en los que quedaron en suspenso; quien lo lea (la UI) lo muestra tal cual, sin calcular nada.

| Contrato | Tabla | Contenido |
|---|---|---|
| `ml_experiment_entry.v1` | (respuesta del gateway) | `GET /api/v1/ml/experiments[?instrument=<id>]` (#426): cada `ml_experiment.v1` tal como está guardado, con el instrumento de su corrida (`instrument_id` de `ml_label_runs` o cada uno de `instruments` de `backtest_runs`) y su `label_source`. Sin `instrument`, el último experimento de cada instrumento; con `instrument`, los de ese instrumento, del más nuevo al más viejo (hasta 50). Solo lectura; lo muestra Performance como «Modelo (informativo)». |

### Sentimiento (#25, #27)

| Contrato | Tabla | Contenido |
|---|---|---|
| `sentiment_observation.v1` | `sentiment_observations` | Dato **crudo** de una fuente de sentimiento, tal como se publicó: `source`, `series`, `instrument_id` (o `null` si es de todo el mercado), `observed_for`, `published_at` y `value` (string decimal). |

- Tabla de **solo agregar**: un trigger impide `UPDATE` y `DELETE`. Una corrección de la fuente es otra fila con otra `published_at`.
- `published_at >= observed_for`: nada puede usar el dato antes de que estuviera disponible (CLAUDE.md §5b).
- Hoy la escribe Rust (`cfds-ig`, `source = 'ig_client'`, `series = 'long_pct'`). Python la **lee** para interpretarla en la fase 4b.

| Contrato | Tabla | Contenido |
|---|---|---|
| `sentiment.v1` | `sentiment_index` | Índice de sentimiento v1 de un instrumento (spec §9.1): `instrument_id`, `as_of`, `published_at` (la del dato más reciente que usa), `value` ∈ [−1, 1], `warmup_complete`, `min_components` y cada componente con su estado (`valid`, `warming_up`, `expired`, `missing` o `pending_data`), su último dato crudo, su percentil y su componente. |

- Lo calcula **Python** (`cfds_intel.sentiment.index`, `config/sentiment.toml`) con los valores crudos del COT (`sentiment_observations`) y las medidas de precio de Rust (`daily_indicators` y `daily_drawdowns`). Nadie lo recalcula.
- Solo se emite con al menos `min_components` componentes válidos. Un valor emitido no cambia nunca.
- Tabla de **solo agregar** (trigger), clave `(instrument_id, published_at)`. Los componentes van tal cual el contrato en `components` (JSONB). La escribe `python -m cfds_intel.sentiment.compute_index`: lo idéntico cuenta como "ya estaba", y otro valor para la misma clave es repintado y frena sin guardar.

### Estados emocionales (spec §9.1, #220)

| Contrato | Tabla | Contenido |
|---|---|---|
| `emotional_state.v1` | `emotional_states` | Los estados emocionales activos de un instrumento en un momento, cada uno con los valores de su regla como texto: `instrument_id`, `source` (`price` o `sentiment`), `basis` (`15m`, `1h` o `sentiment_index`), `as_of` (desde cuándo se conoce) y `states` (vacío si no hay ninguno). |

- **Precio (Rust):** FOMO de precio y clímax de venta en 1h (`cfds_regime`), rechazo en 15m y 1h (`cfds_liquidity`), juntados por `cfds_strategy::price_emotional_states`. Un registro por cada vela **cerrada**, con `as_of` = su cierre. Lo guarda `cargo run -p cfds-ingest --example emotional_states` (`[-- --fuente futuros]`), sin IG ni cupo.
- **Índice (Python):** miedo extremo, euforia extrema y complacencia (`cfds_intel.sentiment.states`, `config/sentiment.toml` [states]), en cada valor del índice y en cada momento sin índice (donde solo puede haber complacencia), con `as_of` = `published_at`. Lo guarda `python -m cfds_intel.sentiment.compute_index`.
- **Distribución:** no se calcula todavía (pendiente de volumen real, spec §9.1).
- Tabla de **solo agregar** (trigger), clave `(instrument_id, source, basis, as_of)` (`infra/migrations/0033_emotional_states.sql`). Guardar lo mismo otra vez no hace nada; el mismo momento con otros estados es un error (sería repintado).
- **Sin mirar el futuro:** se lee lo conocido hasta un momento (`as_of <= t`). El gateway lo sirve en `GET /api/v1/emotions` (el último de cada instrumento, fuente y base) y la UI lo muestra al lado del índice de sentimiento. Lo puede leer el arnés de hipótesis (H1–H7, otro Issue).
- **Informativo:** ningún estado suma al puntaje hasta validarse en la fase 5 y votarse. No es un pronóstico.

### Tipos de referencia (#79)

| Contrato | Tabla | Contenido |
|---|---|---|
| `reference_rate.v1` | `reference_rates` | Valor diario de un tipo de referencia de la financiación nocturna, tal como lo publicó la fuente: `series` (mismo nombre que `[funding_benchmarks]`, hoy `ESTR`), `ref_date`, `published_at` y `rate_pct` (string decimal, puede ser negativo). |

- Tabla de **solo agregar**: un trigger impide `UPDATE` y `DELETE`. Una corrección de la fuente es otra fila con otra `published_at`.
- `published_at` nunca es anterior al fin de `ref_date`: un valor solo se usa desde que se publicó (CLAUDE.md §5b).
- La escribe Python (`cfds_intel.rates`). La lee el motor para el costo de financiación de cada noche.

### Tipos de cambio (ADR 0013 §4, #418)

| Contrato | Tabla | Contenido |
|---|---|---|
| `fx_rate.v1` | `fx_rates` | Tipo de cambio diario de referencia, tal como lo publicó la fuente: `pair` (BASE+COTIZADA, hoy `EURUSD`: dólares por 1 euro, BCE), `ref_date`, `published_at` y `rate` (string decimal positivo). |

- Tabla de **solo agregar** (trigger). Una corrección es otra fila, publicada cuando se leyó. `rate > 0` y `published_at` no anterior al día (`CHECK`).
- `published_at`: el mismo día a las 17:00 de Fráncfort (`config/fx_rates.toml`; el BCE publica «alrededor de las 16:00 CET», se deja una hora de margen). Nunca antes.
- La escribe Python (`python -m cfds_intel.rates.fx`). La lee el motor (`PgStore::fx_rates`, `cfds_backtest::FxRates`) para convertir montos de un contrato en USD a la cuenta en EUR con el tipo vigente en cada momento.

### Curva del Tesoro de EE. UU. (ADR 0012, #260)

| Contrato | Tabla | Contenido |
|---|---|---|
| `treasury_yield.v1` | `treasury_yields` | Rendimiento par diario de un plazo (`tenor`: `1M`, `1_5M`, `2M`, `3M`, `4M`, `6M`, `1Y`, `2Y`, `3Y`, `5Y`, `7Y`, `10Y`, `20Y` o `30Y`), con `ref_date`, `published_at` y `yield_pct` (string decimal). |

- Contrato aparte de `reference_rate.v1`, que es solo para la financiación nocturna (ADR 0012 §1.2).
- Tabla de **solo agregar** (trigger). Una corrección del Tesoro es otra fila, publicada cuando se leyó.
- `published_at`: en el histórico, el día hábil siguiente de la serie a las 09:30 ET (el Tesoro publica "usually … by 6:00 PM ET" y puede atrasarse); el último valor, la hora de lectura. Un `CHECK` impide que sea anterior a las 15:30 ET de `ref_date`, cuando se toman los precios.
- La escribe Python (`cfds_intel.treasury`). Es contexto: no suma al puntaje.

### VIX diario (ADR 0012 §2, #260)

| Contrato | Tabla | Contenido |
|---|---|---|
| `vix_daily.v1` | `vix_daily` | Un día del VIX de Cboe: `ref_date`, `published_at`, `open`, `high`, `low` y `close` (strings decimales). |

- Contrato propio: el VIX es el nivel de un índice con apertura, máximo, mínimo y cierre, no un rendimiento por plazo (no encaja en `treasury_yield.v1`).
- Se usa **por decisión del dueño**, contra los términos de Cboe (ADR 0012 §2). Los datos viven solo en la base del Mac: nunca en el repo, ni en tests ni en ejemplos.
- Tabla de **solo agregar** (trigger), con un `CHECK` de coherencia entre apertura, máximo, mínimo y cierre, y otro que impide `published_at` antes del cierre (16:15 ET de `ref_date`).
- `published_at`: igual que el Tesoro. En el histórico, el día hábil siguiente a las 09:30 ET; el último valor, la hora de lectura.

### Noticias (#109, #111, #122)

| Contrato | Dónde | Contenido |
|---|---|---|
| `news_item.v1` | tabla `news_items` | Una noticia de una fuente aprobada (ADR 0006): fuente, feed, id, título, enlace, `published_at` y `retrieved_at`. Solo agregar. La escribe Python (`cfds_intel.news`). |
| `news_interpretation.v1` | tabla `news_interpretations` y stream `news_interpretations.v1` (#186) | Interpretación automática de una noticia (spec §9): resumen en español y, por instrumento, `sentiment` ∈ [−1, 1] y `relevance` ∈ [0, 1] como string decimal, con el intérprete registrado (nombre, versión, modelo y SHA-256 del prompt). Id propio e idempotente. |
| `gateway_news.v1` | (respuesta del gateway) | `GET /api/v1/news[?limit=<n>][&before=<UTC>][&feed=<feed>]` (#600): noticias de `news_items` (`news_item.v1`) de la más nueva a la más vieja, cada una con sus interpretaciones (`news_interpretation.v1`) ya existentes, y `next_before` para la página siguiente. Solo junta contratos existentes; nada aparece antes de su `published_at` / `interpreted_at`. |
| `gateway_calendar.v1` | (respuesta del gateway) | `GET /api/v1/calendar[?from=<UTC>][&to=<UTC>]` (#600): eventos de `economic_events` (`economic_event.v1`) y publicaciones de `official_releases` (`official_release.v1`) con hora en `[from, to]`, publicados a más tardar ahora. Solo lectura. |
| `gateway_energy.v1` | (respuesta del gateway) | `GET /api/v1/energy` (#882): las últimas `[energy] weeks` semanas de cada serie de `config/eia.toml` (`eia_weekly_values`, ADR 0021), con la última lectura de cada semana hecha hasta ahora (`retrieved_at ≤ as_of`). `change` (valor menos el de la semana anterior) es **cálculo nuestro**, del gateway en Rust; la UI no calcula. Solo lectura. |

- Una interpretación existe desde `interpreted_at`, que nunca es anterior a `published_at` de la noticia (CLAUDE.md §5b).
- El **ajuste de −2 a +2** del puntaje (spec §6 y §9) **no** viaja en el evento: lo calcula el motor en Rust a partir de `sentiment` y `relevance`, porque el puntaje vive en un solo lugar.
- La interpreta Python (`cfds_intel.news.interpret`, con un intérprete reemplazable; hoy Ollama local, ADR 0008) y la guarda y publica con `python -m cfds_intel.news.interpret_new` (#186), que toma las noticias de `news_items` sin interpretación del intérprete fijado.
- **Tabla `news_interpretations`** (`infra/migrations/0011_news_interpretations.sql`): de **solo agregar** (trigger), clave `interpretation_id`. Mismas columnas que el contrato, con `interpreter` aplanado en `interpreter_name`, `interpreter_version`, `interpreter_model` e `interpreter_prompt_sha256`, e `impacts` como `JSONB` con la forma del contrato. `CHECK interpreted_at >= published_at` y clave foránea a `news_items`. Una noticia tiene una sola interpretación por intérprete (nombre y versión): guardarla otra vez no guarda nada y se conserva la primera; la misma versión con otro modelo o prompt es un error.
- **Stream de Redis `news_interpretations.v1`** (uno solo para todas las fuentes): una entrada por interpretación **nueva**, con ID automático de Redis (`*`) y dos campos: `data` = JSON de `news_interpretation.v1` e `interpretation_id`. Se publica dentro de la transacción del guardado, antes del commit: si Redis falla no se guarda nada. Entrega **al menos una vez**: el consumidor deduplica por `interpretation_id`, y la tabla es la fuente de verdad.
- **Lo lee el motor** con `cfds_storage::NewsInterpretationConsumer` (#197): consumer group de Redis (`XREADGROUP` + `XACK`), así una entrada entregada y no confirmada se vuelve a entregar después de un reinicio. Deduplica por `interpretation_id` con el set `<stream>.seen.<grupo>`, que se actualiza junto con el `XACK` en una transacción. Una entrada que no cumple el contrato se informa, se confirma y no vuelve. Todavía no está conectado a la estrategia en vivo.
- La lee Rust con `cfds_core::NewsInterpretation`, que acepta lo mismo que el contrato y además exige `interpreted_at >= published_at`. El ajuste del puntaje (`cfds_strategy::news_adjustment`, #130) usa solo las interpretaciones con `interpreted_at` ≤ el cierre de la vela.
- **Look-ahead del modelo en el backtest (ADR 0008 §5, #129):** un modelo entrenado después de una noticia puede "saber" qué pasó. En vivo, cada interpretación vale desde `interpreted_at`. En el backtest y en la validación de la fase 5 solo entran las noticias publicadas desde la fecha de corte del modelo (`training_cutoff` de `config/news_interpreter.toml`; si el fabricante no la publica, la fecha de publicación del modelo). Lo aplica el motor (`InterpreterCutoff::backtest_published_from` y `cfds_backtest::run_with_news`), y `backtest_run.v1` registra ese corte en `published_from`. Las noticias anteriores se pueden interpretar para mostrarlas, pero no entran.

### Calendario económico (#91, #239, ADR 0006 y ADR 0010)

| Contrato | Tabla | Contenido |
|---|---|---|
| `economic_event.v1` | `economic_events` | Un evento del calendario: `source`, `event`, `country` (ISO 3166-1 alfa-2, `EU` = zona euro) o `instrument_id`, `impact` (`low`/`medium`/`high`), `scheduled_at` y `published_at`, en UTC. |

- Hoy la fuente es el feed JSON oficial de Forex Factory (`source = 'forex_factory'`, ADR 0010). Lo lee y guarda Python con `python -m cfds_intel.calendar`. La moneda del feed pasa a país con `config/calendar.toml`, y los feriados (`Holiday`) no se guardan.
- **`published_at` es la primera vez que se vio el evento** (anti look-ahead, ADR 0006 §3). No hay histórico: el calendario se acumula desde que empieza la ingesta.
- Tabla de **solo agregar** (`infra/migrations/0022_economic_events.sql`, trigger), con clave natural `(source, event, country, instrument_id, impact, scheduled_at)` y `NULLS NOT DISTINCT`. Leer otra vez el mismo evento no lo repite y conserva su primer `published_at`. Si la fuente cambia la hora o el impacto, es **otra fila** con su propio `published_at`; la anterior queda.
- Para leerla sin mirar el futuro: `published_at <= as_of` (`cfds_intel.calendar.store.events_known_at`). La lee el motor (`PgStore::economic_events` y `PgStore::economic_event_sightings`, #243) para el filtro §7.2 de `backtest_run` y `chart_export` (`cfds_market_data::NewsFilter`): un evento cuenta en una vela solo si `published_at ≤` su cierre, y una vela sin una lectura de la ingesta en los `calendar_stale_after_days` anteriores (`config/news_filter.toml`) se informa como "sin calendario".

### Calendario histórico oficial (#520, ADR 0016)

| Contrato | Tabla | Contenido |
|---|---|---|
| `official_release.v1` | `official_releases` | Una publicación oficial: `source` (`fed_fomc` o `bls`), `series` (`fomc_statement`, `cpi`, `employment_situation`), `reference_period` (día de la reunión del FOMC `AAAA-MM-DD` o mes de referencia del BLS `AAAA-MM`), `status` (`scheduled`, `rescheduled`, `cancelled`, `unscheduled`), `scheduled_at` (null solo si se canceló) y `published_at` en UTC, `time_rule` (`release_page` o la regla de `config/official_calendar.toml`), `with_press_conference` (solo FOMC) y `source_url`. |

- Aparte de `economic_event.v1` a propósito (ADR 0016 §5): otra fuente, otro uso (estudio de la familia E) y campos que ese contrato no tiene. Dice **cuándo** hubo un anuncio, no **qué** dijo.
- Hoy la escribe Python con `python -m cfds_intel.calendar.official`: los comunicados del FOMC 2011–2025 de federalreserve.gov, con la hora de su página o, si no la trae, la regla de `config/official_calendar.toml` (2:15 p.m. hasta marzo de 2011; desde abril de 2011, ~12:30 con conferencia y 2:15 sin; 2:00 p.m. desde marzo de 2013). La hora del Este pasa a UTC con `America/New_York`. Con `--source bls` escribe el CPI y el empleo del BLS 2011–2026 (#608), leídos **solo** de las páginas que el dueño guardó a mano (sin robot, ADR 0016 §1.3): 08:30 ET a UTC, `published_at` = el informe anterior de la serie, reprogramaciones (`rescheduled`, la fila original queda) y cancelaciones (`cancelled`, sin hora) de los cortes de 2013, 2025 y 2026; `time_rule` `bls_calendar_0830_et` o `bls_notice_last_modified`.
- **`published_at` (anti look-ahead, ADR 0016 §4):** una reunión programada, desde el comunicado del calendario tentativo que la anunció con sus fechas exactas (sin hora en la página, el final de ese día ET); una no programada (`unscheduled`, por ejemplo las de marzo de 2020), desde su propio comunicado (`published_at = scheduled_at`). Una reunión que no se puede documentar queda fuera. `CHECK published_at <= scheduled_at`.
- Tabla de **solo agregar** (`infra/migrations/0046_official_releases.sql`, trigger), clave natural `(source, series, reference_period, status, scheduled_at)` con `NULLS NOT DISTINCT`. Una segunda carga no agrega nada; una fila guardada con otros datos es un error (no se pisa).
- Para leerla sin mirar el futuro: `published_at <= as_of` (`cfds_intel.calendar.official.store.releases_known_at`).

### Pronóstico y dato real del calendario (ADR 0018, #695)

| Contrato | Tabla | Contenido |
|---|---|---|
| `calendar_estimate.v1` | `calendar_estimates` | Una instantánea del `forecast` y el `previous` de un evento de Forex Factory: el evento (`source`, `event`, `country`, `scheduled_at`, como en `economic_event.v1`), el texto tal cual (`forecast_raw`, `previous_raw`), el número como string decimal solo si se interpreta sin ambigüedad (`forecast_value`, `previous_value`), su `unit` común y `seen_at` en UTC. |
| `release_actual.v1` | `release_actuals` | El dato real oficial de una serie para un mes: `source` (`bls`), `series_id` (ID oficial), `reference_period` (`AAAA-MM`), `value` (string decimal exacto), `unit`, `vintage` (`first` o `revised`), `released_at` (hora de embargo, de `official_releases`), `retrieved_at` (cuándo lo leímos) y `source_url`. |

- Aparte de `economic_event.v1` a propósito (ADR 0018 §3): ese contrato y el filtro §7.2 no cambian. Los escribe Python: las instantáneas en la misma lectura del feed de Forex Factory, sin pedidos extra (#696); el dato real, de la API pública v1 del BLS (#697). Cita del dato real: U.S. Bureau of Labor Statistics, con la fecha de `retrieved_at`.
- **El `forecast` es el que mostraba Forex Factory**, no el consenso de una encuesta (ADR 0018 §1.5). Un estudio que lo use lo dice.
- **Instantáneas:** hay fila nueva solo cuando el par (`forecast_raw`, `previous_raw`) cambia respecto de la última instantánea del mismo evento; `seen_at` es la primera lectura con ese valor. La clave es `(source, event, country, scheduled_at, seen_at)` y no el par de valores, para que un valor que va de A a B y vuelve a A quede como tres filas.
- **Anti look-ahead:** para la sorpresa vale la **última instantánea con `seen_at` estrictamente anterior a `scheduled_at`**. Las vistas después se guardan (sirven para ver revisiones del `previous`) pero no cuentan. El dato real existe desde `released_at` para un estudio que simula operar en tiempo real y desde `retrieved_at` para una decisión en vivo (`CHECK retrieved_at >= released_at`).
- **`first` y `revised`:** la API del BLS da el valor vigente. Es `first` solo si se leyó antes de la publicación siguiente de la misma serie; si no, `revised`, y no entra en la sorpresa. Un solo `first` por serie y mes (índice único parcial).
- **La sorpresa no se guarda:** la calcula Rust (`cfds_market_data::surprise`, #698) al leer las dos tablas. Rust las lee con `cfds_core::CalendarEstimate` y `cfds_core::ReleaseActual`, que aceptan lo mismo que los contratos (y `ReleaseActual` exige además `retrieved_at >= released_at`, como la tabla).
- Tablas de **solo agregar** (`infra/migrations/0051_calendar_surprise.sql`, triggers). Clave natural de `release_actuals`: `(source, series_id, reference_period, vintage, value)`.

### Energía semanal de la EIA (ADR 0021, #877)

| Contrato | Tabla | Contenido |
|---|---|---|
| `eia_release.v1` | `eia_releases` | Una publicación del WPSR (petróleo) o del WNGSR (gas): `report`, `period_end` (el viernes de fin de la semana), `status` (`scheduled`, `rescheduled`, `out_of_cycle`), `scheduled_at` y `published_at` en UTC, `time_rule` (`schedule_standard`, `schedule_page`, `release_page`, `archive_date_standard`, `archive_date_end_of_day`) y `source_url`. |
| `eia_weekly_value.v1` | `eia_weekly_values` | Un valor semanal de una serie: `series_id` (forma v1, de `config/eia.toml`), `period_end`, `value` (string decimal exacto), `unit`, `vintage` (`first` o `revised`), `released_at` (null si no se puede documentar), `retrieved_at` y `source_url` **sin** la clave. |

- Dos contratos nuevos y no un `v2` de `official_release.v1` / `release_actual.v1` (ADR 0021 §5, elegido por el dueño): esos tienen listas cerradas y períodos mensuales.
- Los escribe Python (`python -m cfds_intel.energy`, solo con `CFDS_DATA_MACHINE=1`), de la API v2 de la EIA con la clave `EIA_API_KEY` del `.env` del Mac mini. La clave nunca se guarda, ni en `source_url` ni en los logs (`[REDACTED]`).
- **Anti look-ahead:** un backtest usa un valor en la vela `t` solo si `released_at` no es null y `released_at ≤` cierre de `t`; en vivo, desde `retrieved_at` (`CHECK retrieved_at >= released_at`). Las horas del Este pasan a UTC con `America/New_York`.
- **`released_at` null** = sin hora documentada (WPSR antes de agosto de 2011; WNGSR antes de la primera lectura del calendario): se muestra, no entra a ningún backtest.
- Tablas de **solo agregar** (`infra/migrations/0056_eia.sql`, triggers). Claves naturales: `eia_releases (report, period_end, status, scheduled_at)` y `eia_weekly_values (series_id, period_end, vintage, value)`. Un solo `first` por serie y semana.
- Cita: "Fuente: U.S. Energy Information Administration (<fecha de publicación>)", sin el logo. Lo que se calcule con estos valores es cálculo nuestro, no dato de la EIA.

### Grados-día de NOAA CPC (ADR 0027 en propuesta, #1128)

| Contrato | Tabla | Contenido |
|---|---|---|
| `degree_day.v1` | `degree_days` | Grados-día de un día y una región (`CONUS` o división del censo 1 a 9): `kind` (`hdd`/`cdd`), `weights` (`population`), `date`, `value` y `normal` (strings decimales), `normals_period` y `available_at`. |

- Los escribe Python (`python -m cfds_intel.degree_days`, solo con `CFDS_DATA_MACHINE=1`). **Apagado** (`config/degree_days.toml`, `enabled = false`) hasta que el dueño apruebe el ADR 0027.
- **Anti look-ahead:** `available_at` = hora de nuestra lectura (NOAA no documenta la de publicación). Un `CHECK` impide que sea anterior a las 08:00 UTC del día siguiente a `date`.
- Tabla de **solo agregar** (`infra/migrations/0070_degree_days.sql`, trigger): si NOAA cambia un día (datos preliminares), va otra fila con otra `available_at`.

### Mercados de predicción (ADR 0028 en propuesta, #1129)

| Contrato | Tabla | Contenido |
|---|---|---|
| `prediction_market_quote.v1` | `prediction_market_quotes` | Foto de un mercado binario de Kalshi o Polymarket: `venue`, `market_id`, `event_id`, `event_title`, `question`, `label`, `tag`, regla de strike (Kalshi), `close_time`, `yes_bid`, `yes_ask`, `last_price` (strings decimales de 0 a 1), `volume`, `open_interest`, `source_updated_at` y `retrieved_at`. |

- Los escribe Python (`python -m cfds_intel.prediction_markets`, solo con `CFDS_DATA_MACHINE=1`). **Apagado** (`config/prediction_markets.toml`) hasta que el dueño apruebe el ADR 0028. Solo datos públicos, nunca se opera.
- **Anti look-ahead:** la foto vale desde `retrieved_at` (hora de nuestra lectura); nunca se rellena el pasado.
- Tabla de **solo agregar** (`infra/migrations/0071_prediction_markets.sql`, trigger); solo la retención (`SET LOCAL cfds.pm_retention = 'on'`, filas de más de 30 días) borra.
- La probabilidad implícita la calcula el gateway. Informativo, no asesoramiento.

### Pasos estrechos de energía (ADR 0022, #995)

| Contrato | Tabla o ruta | Contenido |
|---|---|---|
| `chokepoint_transit_day.v1` | `chokepoint_transit_days` | Un día de IMF PortWatch por paso: `chokepoint_id` (`portid`), `portname`, `date`, `n_tanker`, `n_total`, `capacity_tanker` (toneladas métricas), `available_at` (primera vez que nuestra descarga vio esa versión) y `source_url`. |
| `chokepoint_conflict_count.v1` | `chokepoint_conflict_counts` | Eventos de conflicto de GDELT en los países ribereños de un paso en los últimos `window_days`: `computed_at`, `countries` (FIPS), `quad_classes` y `n_events`. |
| `gateway_chokepoints.v1` | `GET /api/v1/chokepoints` | Los pasos de `config/chokepoints.toml` con sus últimos días de PortWatch y su último conteo de GDELT, para el globo de la pestaña Energía. |
| `ais_position.v1` | `ais_positions` | Una posición de un buque de carga o tanque en el radio de un paso o en una ruta clave (#1032): `mmsi`, `ship_type`, `zone_id`, `chokepoint_id`, `lat`, `lon`, `sog`, `cog`, `heading`, `nav_status`, `available_at`. Retención y submuestreo de `config/chokepoints.toml`. |
| `ais_vessel_static.v1` | `ais_vessel_statics` | Datos estáticos declarados (nombre, IMO, eslora, manga, calado, destino, ETA con año inferido) y la categoría estimada con su confianza y su base (#1032). Una fila nueva solo cuando algo cambia. |
| `chokepoint_ais_status.v1` | `chokepoint_ais_status` | Estado de cada paso según el AIS en vivo frente a su propia línea base: `normal`, `reducido`, `casi_cerrado` o `sin_datos`, con la incertidumbre (`share_as_low`) y la frescura de la fuente (#1032). |
| `vessel_position.v1` | `vessel_positions` | **Congelado desde #1032** (sus filas pasaron a `ais_positions`). Una posición de un buque tanque (tipo AIS 80 a 89) dentro del radio de un paso, de AISStream (fase 2): `mmsi`, `imo`, `name`, `ship_type`, `chokepoint_id`, `lat`, `lon`, `sog`, `cog`, `draught`, `destination` y `available_at` (hora de recepción). Se guarda desde el permiso de AISStream (ADR 0022), con retención y tope de disco de `config/chokepoints.toml`. |
| `gateway_ais_vessels.v1` | `GET /api/v1/ais/vessels` | La última posición de cada buque AIS (todas las categorías) con sus datos estáticos y su categoría estimada (#1033). |
| `gateway_ais_track.v1` | `GET /api/v1/ais/track?mmsi=` | Trayecto guardado, último puerto **inferido**, destino declarado y ruta **estimada** por carriles hechos a mano (#1033). |
| `gateway_ais_status.v1` | `GET /api/v1/ais/status` | Estado de cada paso según el AIS, frescura de la fuente y puertos de `config/ports.toml` con su fuente (#1033). |
| `gateway_vessels.v1` | `GET /api/v1/vessels` | La última posición de cada buque tanque en los últimos minutos, para el globo. |
| `gateway_tankers.v1` | `GET /api/v1/tankers` | La foto más nueva de buques tanque con carga estimada, posible almacenamiento flotante y coincidencias con OFAC SDN (#1049). |
| `gateway_gex.v1` | `GET /api/v1/gex` | La foto de GEX del SPX más nueva (ADR 0026, propuesta) y sus niveles llevados a US500/ES con la base estimada; solo desde `retrieved_at` (#1086). |
| `gateway_degree_days.v1` | `GET /api/v1/degree-days` | Grados-día de NOAA CPC de `[degree_days] region` por semana de sábado a viernes y por día, contra la normal; solo valores con `available_at ≤ as_of` (ADR 0027 en propuesta, #1130). |
| `gateway_prediction_markets.v1` | `GET /api/v1/prediction-markets` | Probabilidades implícitas (punto medio o último precio) de la foto más nueva de Kalshi y Polymarket, la próxima reunión de la Fed con rangos si es monótona, y la curva del Tesoro publicada hasta `as_of`. Informativo, no asesoramiento (ADR 0028 en propuesta, #1130). |

- Los escribe Python (`cfds_intel.chokepoints`); el gateway solo lee. La UI no calcula nada.
- **Anti look-ahead:** un día de PortWatch vale desde `available_at`, nunca desde `date` (se publica los martes con atraso). Una revisión es una fila nueva; la vieja no se toca.
- **"Cerca" en GDELT es por país**, no por radio: `gdelt_events` no guarda coordenadas (ADR 0020). Se dice así en la UI.
- Citas: "International Monetary Fund, PortWatch, Daily Chokepoint Transit Calls and Trade Volume Estimates" y "The GDELT Project".

### Histórico de futuros (#247, ADR 0011 en propuesta)

| Contrato | Tabla | Contenido |
|---|---|---|
| `futures_bar.v1` | `futures_bars_1m` | Una barra de 1 minuto de un futuro, tal como la publica la fuente: `source` (`databento`), `dataset`, `symbol` (contrato continuo, por ejemplo `ES.c.0`), `instrument_id` (nuestro CFD: US500, US100, US30, DE40), `contract_id` (el contrato real: si cambia, hubo vencimiento), `start` (inicio en UTC, justo en un minuto), OHLC como string decimal y `volume`. |
| `futures_bar_1d.v1` | `futures_bars_1d` | Una vela **diaria** de un futuro tal como la publica la fuente (#522; Databento `ohlcv-1d`): mismos campos que `futures_bar.v1`, pero `start` es la **medianoche UTC** del día que cubre. No es la vela de la hora de liquidación de la bolsa ni la diaria de IG. Hoy son datos de investigación: `instrument_id` es la raíz del futuro (por ejemplo `NKD`) y no está en `config/instruments.toml`. |

- La escribe Python (`python -m cfds_intel.databento --run`, solo con `CFDS_DATA_MACHINE=1`). La lee Rust con `cfds_core::FuturesBar` (`PgStore::futures_bars`), que acepta lo mismo que el contrato, y la agrupa y verifica `cfds_market_data::futures` (#248).
- `futures_bar_1d.v1` la escribe Python (`python -m cfds_intel.databento --daily --run`, config `config/databento_daily.toml`, tope de USD 1 por corrida). Tabla de solo agregar (`infra/migrations/0047_futures_bars_1d.sql`). `futures_bar_loads` lleva desde #522 la columna `schema` (`ohlcv-1m` u `ohlcv-1d`) en su clave.
- Tabla de **solo agregar** (`infra/migrations/0023_futures_bars.sql`, trigger), con clave `(source, dataset, symbol, start_at)`. La misma barra otra vez no cambia nada, y otra con la misma clave es un conflicto: no se guarda nada del tramo. `futures_bar_loads` registra cada tramo bajado y su costo estimado, para no volver a pagarlo.
- Solo barras del **libro central**: en Eurex, OHLCV trae un registro aparte por publisher cuando en el minuto hubo operaciones fuera de libro (`XEUR.EOBI.XOFF`). Esas se descartan y se cuentan (`publisher` en `config/databento.toml`, #254).
- Precios **sin ajustar** por vencimientos.
- El motor arma con estas barras velas de 15m y 1h con la forma de `candle.v1` y las guarda en `futures_candles` (`infra/migrations/0024_futures_candles.sql`, #259), una tabla **aparte** de `candles`: así nada que lea las velas de IG puede mezclarlas con las del futuro. Es de solo agregar, con clave `(source, instrument_id, timeframe, start_at)` y el contrato de cada vela. Solo la lee Rust.
- **Diarias de los futuros** (#282): el motor arma con las velas de 15m de `futures_candles` diarias con la forma de `daily_candle.v1` y la misma ventana que las de IG (medianoche a medianoche en `config/candle_sources.toml` `daily_timezone`, igual a `config/ig.toml` `prices_timezone`), solo los días con sesión del CFD (`config/sessions.toml` y feriados) y, el día del vencimiento (calendario de #270), solo con las velas del contrato nuevo. Se guardan en `daily_candles` bajo el instrumento derivado (por ejemplo `US500.FUT`): nunca pisan las de IG, y `daily_indicators`, `daily_drawdowns`, `daily_vol_terciles`, `sentiment_index` y los análogos las usan con `--fuente futuros` sin cambiar ningún contrato. Limitación: el retorno diario del día del vencimiento incluye el salto de base entre contratos.
- **Liquidez con los futuros** (#259): `liquidity_levels` y `liquidity_stats` con `--fuente futuros` calculan lo mismo con estas velas, y lo guardan bajo un **instrumento derivado** (`<instrumento><id_suffix>`, por ejemplo `US500.FUT`, `config/candle_sources.toml`). Así las tablas de niveles, FVG, gaps, desequilibrio y agregados (y sus contratos) no cambian y nunca mezclan las dos fuentes. Desde #630, igual con las barras de IBKR (`--fuente ibkr`, `ibkr_bars`) de los CFD con mapeo en `[ibkr.instruments]` (US100 → MNQ, US500 → MES), bajo `<instrumento>.IBKR`, con `id` `ibkr`. El gateway lo sirve con `?source=futures`, y `liquidity_view.v1` y `gateway_instruments.v1` traen el campo opcional `source` / `sources` (`id` `ig` o `futures` y su etiqueta) para que la UI muestre de dónde son los precios. No se mezcla con `candles` (IG): el spread y los costos siguen siendo los de IG.
- Los datos viven solo en la base local de la máquina de datos, **nunca en el repo**.

| Contrato | Tabla | Contenido |
|---|---|---|
| `ibkr_bar.v1` | `ibkr_bars` | Una vela **cerrada** de IBKR como fuente de datos (#536): `source` (`ibkr`), `instrument_id` (el id de `config/ibkr.toml`: MNQ, MES, QQQ, EURUSD), `kind` (`future`, `stock` o `forex`), `contract` (como lo nombra IBKR: MNQZ6, QQQ, EUR.USD), `bar_size` (`1m`, `15m` o `1h`), `what_to_show` (`TRADES` o `MIDPOINT`), `start` (inicio en UTC, alineado), OHLC como string decimal y `volume` (null si IBKR no lo da). |

- La escribe Rust (`cargo run -p cfds-ibkr --example ibkr_load`, solo en la máquina con IB Gateway paper) con `PgStore::insert_ibkr_bars`. Tabla de **solo agregar** (`infra/migrations/0048_ibkr_bars.sql`, trigger), clave `(source, instrument_id, contract, bar_size, what_to_show, start_at)`: la misma vela otra vez no cambia nada y con otros valores es un conflicto (sería repintado) y no se guarda nada del lote.
- Precios **sin ajustar**. El futuro continuo de IBKR (CONTFUT) **no entra**: está ajustado por vencimiento y repinta. Tampoco las diarias (IBKR las fecha por sesión, sin hora). Ver `docs/analysis/2026-11-ibkr-medicion-historia.md`.
- Tabla aparte de `candles` (IG), `futures_bars_1m` y `futures_candles` (Databento): ninguna lectura las mezcla sin querer.

#### Vela en formación de IBKR (#558, solo visual)

| Contrato | Canal | Contenido |
|---|---|---|
| `ibkr_live_bar.v1` | SSE `GET /api/v1/ibkr/live?instrument=<id>&timeframe=1m\|5m\|15m\|1h` del gateway (no se guarda) | La vela **en formación** de un instrumento y timeframe, armada por el motor (`cfds_ibkr::live`) con los precios por streaming de IBKR, y el estado: `status` (`disabled`, `connecting`, `disconnected`, `stopped`, `rejected`, `waiting`, `streaming`) con `reason`, `data_type` (`live`, `delayed`, `frozen`, `delayed_frozen`) tal como lo informa IBKR, `delay_seconds` medido, `contract`, `forming` y `bar` (`start`, `end`, OHLC como string decimal, `partial` si empezó a mitad de su período, `ticks`). Como mucho un mensaje por segundo por conexión; la vela cerrada llega una vez con `forming = false`. |

- **Solo visual**: ningún indicador, patrón, señal ni estrategia la usa (un test de `cfds-ibkr` revisa que ningún crate que decide dependa de ella). La vela que vale es la histórica de `ibkr_bars`.
- IBKR manda muestras del último precio (medido en demorados: una cada ~5 s), no cada operado: al cerrar, la apertura, el máximo y el mínimo pueden quedar adentro del rango de la histórica (ver `docs/analysis/2026-11-ibkr-medicion-historia.md`, #558).

### Indicadores diarios (#148, #213, #218)

| Contrato | Tabla | Contenido |
|---|---|---|
| `daily_indicator.v1` | `daily_indicators` | Indicadores de una vela diaria cerrada: `instrument_id`, `day`, `published_at` (fin de la vela), `atr_period` y `atr`, `realized_vol_window` y `realized_vol` (los dos valores son `null` durante el calentamiento). |
| `daily_drawdown.v1` | `daily_drawdowns` | Caída desde el máximo de una vela diaria cerrada (#213, spec §9.1): `instrument_id`, `day`, `published_at` (fin de la vela), `drawdown_window` y `drawdown` (fracción ≤ 0, `null` durante el calentamiento). La usa el índice de sentimiento. |
| `daily_vol_tercile.v1` | `daily_vol_terciles` | Tercio de la volatilidad realizada de una vela diaria frente a su propia historia (spec §13, spec ML §3, #218): `instrument_id`, `day`, `published_at` (fin de la vela), `realized_vol_window`, `history_years` y `tercile` (`low`/`mid`/`high`, `null` sin volatilidad o sin años completos de historia). Lo leen el contexto de los análogos (Python) y las variables de ML (`ml_features`, Rust). |

- Los calcula y escribe **Rust** (`cfds-indicators` + `cargo run -p cfds-ingest --example daily_indicators`). Python los **lee** para los análogos (spec §13) y el índice de sentimiento, y no los recalcula (CLAUDE.md §1). El tercio de la volatilidad se calcula solo en Rust (`cfds_indicators::vol_terciles`).
- Solo días con sesión de la bolsa del instrumento.
- Tabla de **solo agregar**. Recalcular y obtener otro valor es un error (sería repintado), y no se guarda nada.

### Mapa de liquidez (#231, spec §5.4.1)

| Contrato | Dónde | Contenido |
|---|---|---|
| `liquidity_level.v1` | tablas `liquidity_levels` y `liquidity_level_events` | Un nivel del mapa de liquidez: `instrument_id`, `kind` (`eqh`, `eql`, `pdh`, `pdl`, `pwh`, `pwl`, `session_high`, `session_low` y, desde #497, `round_high` y `round_low`: el número redondo más cercano por encima o por debajo del cierre; se guardan desde #504, migración `0045`), `session` (`asia`, `london` o `ny` en los de sesión; `null` en los demás), `price` (string decimal), `exists_from` (UTC), `state` (`intact`, `swept` o `broken`) y `state_changed_at` (cierre de la vela que lo barrió o rompió; `null` si está intacto) y, opcional, `expired_at` (cierre de la vela número `max_age_bars` si llegó intacto hasta ahí: desde ese momento ya no está activo). |

- **Solo informativo** en v1: no suma al puntaje de §6.
- Lo calcula **Rust** (`cfds_liquidity::liquidity_levels`) con velas cerradas de 15m, los pivotes de `config/patterns.toml`, el calendario de `config/sessions.toml` y los parámetros de `config/liquidity.toml`. Nadie lo recalcula; la UI solo lo muestra.
- Un nivel no existe antes de `exists_from`. Su estado cambia a lo sumo una vez y nunca se reescribe (sin repintado). Rust exige además `state_changed_at > exists_from`.
- `expired_at` se agregó a v1 como campo **opcional** (cambio compatible): un documento sin él sigue siendo válido. Hace falta porque saber si un nivel intacto venció exige contar velas, y ese cálculo vive solo en Rust.
- **Tablas** (`infra/migrations/0020_liquidity_levels.sql`; `0045` amplía el CHECK de `kind` con `round_high` y `round_low`), las dos de **solo agregar** (trigger):
  - `liquidity_levels`: el nivel, con las columnas del contrato (sin el estado) y un `id`. Clave natural `(instrument_id, kind, session, price, exists_from)`, con `NULLS NOT DISTINCT`: el mismo nivel no se repite.
  - `liquidity_level_events`: a lo sumo **un evento por nivel** (`level_id` es la clave): `swept` o `broken` (`state` y `state_changed_at`) o `expired` (`expired_at`), con su hora `at`, siempre posterior a `exists_from`. Un nivel sin evento está intacto y activo. El estado nunca se reescribe: no hay `UPDATE`.
- Lo escribe el motor con `cargo run -p cfds-ingest --example liquidity_levels` (`PgStore::insert_liquidity_levels`): idempotente, y si un nivel ya guardado diera otro estado es repintado, error y no se guarda nada de ese instrumento.
- Se lee con `PgStore::liquidity_levels(instrumento, desde, as_of)`: los niveles **tal como se conocían en `as_of`** (un evento posterior no se ve), para no mirar el futuro. Python y la UI leen las mismas tablas con el mismo criterio (`at <= as_of`).

### Estadísticas de FVG y gaps de apertura (#231, spec §5.4.1)

| Contrato | Contenido |
|---|---|
| `fvg_event.v1` | Un FVG (definición de §5.4) en 15m, 1h o 1d: creación, dirección, zona, ATR y tamaño en ATR; primera vela que toca, que llega a la mitad, que lo llena y en la que vence, cada una con las velas desde la creación; reacción a `reaction_bars` velas del primer toque (en ATR, con signo a favor del FVG); estado (`open`, `filled` o `expired`) y `as_of`. |
| `opening_gap.v1` | Un gap de apertura diario: sesión, dirección, cierre anterior, apertura, ATR diario de la sesión anterior y tamaño en ATR; sesión en la que se llenó (y si fue en la misma), sesión en la que venció, estado y `as_of`. |
| `liquidity_stats.v1` | Agregados de un grupo (instrumento, `fvg` u `opening_gap`, timeframe, dirección y tercil de tamaño, o `all`): tasas con IC 95 % de Wilson y su `n`, medianas, cuartiles y rango intercuartílico. Con menos de `min_cases` casos, `insufficient = true` y los valores en `null` ("datos insuficientes"). |

- **Solo informativos** en v1: no suman al puntaje de §6 hasta validarse en la fase 5.
- Los calcula **solo Rust** (`cfds_liquidity::stats`, `config/liquidity.toml` `[fvg_stats]`, `[gaps]` y `[stats]`) con velas cerradas. La UI y Python los leen y no los recalculan.
- Sin repintado: un evento ya registrado (toque, mitad, llenado, vencimiento o una reacción no nula) no cambia con velas nuevas. Un caso abierto cuenta para "tocado", pero no para "llenado" ni "vencido".
- Los gaps son un contrato aparte de los FVG porque se miden en sesiones y se llenan al **tocar** el cierre anterior, no al cerrar más allá del borde.
- **Guardado** (`infra/migrations/0021_liquidity_stats.sql`, todas de solo agregar con trigger): `fvg_zones` + `fvg_zone_events` (cada toque, mitad, llenado, vencimiento y reacción, una vez y con su hora), `opening_gaps` + `opening_gap_events` y `liquidity_stats` (una fila por grupo y corrida, `computed_at`, con el documento entero en `document` JSONB; una corrida igual a la última no se guarda otra vez). Lo escribe el motor con `cargo run -p cfds-ingest --example liquidity_stats` y se lee tal como se conocía en `as_of` (`cfds_storage::PgStore`). Otro valor para algo ya guardado es repintado: error y no se guarda nada del lote.
- Campo opcional `at` (agregado para el guardado, compatible): la hora desde la que se conoce cada reacción (`fvg_event.v1`) y cada llenado o vencimiento de un gap (`opening_gap.v1`). El motor siempre lo llena.

### Desequilibrio aproximado desde el precio (#231, spec §5.4.1)

| Contrato | Contenido |
|---|---|
| `imbalance.v1` | Al cierre de cada vela (15m, 1h o 1d): si es de desplazamiento y en qué dirección, las sumas de cuerpos de desplazamiento alcistas y bajistas y de rangos de la ventana de `window_bars` velas, el índice de −1 a +1 (0 si los rangos suman 0) y el rótulo fijo `"aproximación desde el precio"`. |

- **No es flujo de órdenes** (IG no da volumen ni libro de órdenes): el rótulo viaja en el contrato para que la UI lo muestre siempre.
- Contrato **aparte** de `liquidity_stats.v1`: es una serie, un valor por vela cerrada para el gráfico, y no un agregado de casos.
- Lo calcula **solo Rust** (`cfds_liquidity::imbalance`, `[imbalance]` de `config/liquidity.toml`). Un valor emitido no cambia. Solo informativo.
- Se guarda en `imbalances` (migración 0021, solo agregar, clave instrumento + timeframe + vela + ventana) con el mismo comando `liquidity_stats`. Todavía no se publica en Redis.

### Vista de liquidez del gateway (#231)

| Contrato | Contenido |
|---|---|
| `liquidity_view.v1` | Respuesta de `GET /api/v1/liquidity?instrument=<id>[&timeframe=15m\|1h\|1d]` del gateway: `instrument_id`, `timeframe` (opcional, agregado sin romper v1; ausente = 15m), `generated_at`, `as_of` (cierre de la última vela cerrada guardada de ese timeframe, o `null` si no hay velas) y las listas `candles` (`candle.v1` en 15m y 1h, `daily_candle.v1` en 1d), `levels` (`liquidity_level.v1`), `fvgs` (`fvg_event.v1`), `imbalance` (`imbalance.v1`) y `stats` (`liquidity_stats.v1`), cada elemento con su contrato sin cambios (`$ref`). Opcional `analysis` (#501, sin romper v1): el mismo bloque `analysis` de `chart_export.v1` (`$ref`), armado sobre las velas de la vista, solo en 15m con `source` `ig`. Dentro, opcional `layers` (#921, sin romper v1): las capas de la Academia (ATR de Wilder por vela, pivotes confirmados con su `confirmed_index`, soportes y resistencias vigentes como lista de cambios gatillos de doble techo/suelo, sweeps de los pivotes de 1h y rupturas BOS/CHoCH), de `cfds_backtest::chart_layers` con `config/patterns.toml`. Opcional `fallback` (#628, sin romper v1): con `?source=auto`, si la vista no sale de IG por falta de velas, `from` (`ig`) y `note` (el motivo, de `[view.auto.notes]` de `config/gateway.toml`); `source` es la fuente que se usó. |

| `gateway_instruments.v1` | Respuesta de `GET /api/v1/instruments`: los instrumentos del catálogo (`instrument.v1`), los timeframes que acepta la vista y lo que abre primero (`[view]` de `config/gateway.toml`). Opcional `sources` (#259): las fuentes de velas con su etiqueta; desde #628 la primera es `auto` (IG, o la primera de reemplazo con velas), la que la UI abre por omisión. |
| `bruni_lens.v1` | La «Lente Bruni» (#968): respuesta de la ruta de la lente del gateway (gráfico en vivo, 15 m) y del replay de la Academia (velas sin fecha). Por vela cerrada, cada condición de la estrategia A literal (H4.1) y de la estrategia C (H4.3) del programa 4 con los valores congelados de `config/research.toml` (`met`, `not_met`, `no_data`, `not_applicable`), si se armó el setup completo, la estructura y el perfil de la sesión anterior y en desarrollo. La calcula `cfds_backtest::research::bruni_lens`, que reusa las funciones del programa 4. Educativa: no es una señal de operar; sus reglas no pasaron (R029, R030, R033). Sin volumen (CFD de IG) la condición de volumen y las del perfil salen `no_data`. |
| `absorption.v1` | Respuesta de `GET /api/v1/absorption?instrument=<id>[&source=futures\|ibkr\|ig]` (#916, lección 11.4): las velas cerradas de 15 m con volumen relativo alto, poco rango en ATR y un toque a un nivel que ya existía (mapa de liquidez, niveles de sesión de `cfds_liquidity::session_flow` y soportes y resistencias de pivotes confirmados), con el giro de las K velas siguientes como contexto (`confirmed`, `failed`, `expired`, `pending`, y `resolved_at`). La calcula `cfds_liquidity::absorption` con `[absorption]` de `config/liquidity.toml` (`params`). **Provisoria y educativa** (`provisional = true`): umbrales sin aprobar por el dueño ni probar como ventaja; no es una señal. Con el CFD de IG, `volume = false` y sin eventos («sin datos»). |
| `pine_export.v1` | Respuesta de `GET /api/v1/pine` (#944): la vista de liquidez (mismos parámetros que `/api/v1/liquidity`) escrita como indicador de Pine v6 para TradingView, con los valores del motor adentro (niveles vigentes, soportes y resistencias, pivotes confirmados y señales) y la fecha de generación en UTC. Una foto: no se actualiza. Topes en `[pine]` de `config/gateway.toml`. Solo informativo. |

- Es un **sobre**: no agrega cálculos. El gateway (`engine/crates/gateway`) lo arma con las lecturas de `cfds_storage::PgStore`, todas tal como se conocían en `as_of`, y la ventana de cada timeframe de `config/gateway.toml`. Los FVG, el desequilibrio y los agregados son los del timeframe pedido (en 1d, también los agregados de los gaps de apertura); los niveles son los del mapa de liquidez (15m), tal como se conocían en `as_of`.
- Sin velas guardadas, `as_of` es `null` y las listas van vacías: la UI muestra "sin datos todavía".
- Los errores HTTP (400, 404, 405, 500) van como texto plano, sin datos.
- El gateway abre la sesión de PostgreSQL en **solo lectura** (`default_transaction_read_only`).

### Broker simulado (fase 7, #278)

| Contrato | Contenido |
|---|---|
| `order.v1` | Una orden de mercado: `order_id` propio e idempotente, `mode` (solo `paper`), instrumento, dirección, **stop obligatorio**, `tp1`, `proposal_id` y `created_at`. **Sin tamaño:** lo calcula solo el riesgo (spec §8). |
| `order_report.v1` | Qué pasó con la orden: `rejected` (con el motivo) o `filled` (posición, tamaño, precio con spread y slippage, comisión), y cuándo. `pending` (#471) solo en la respuesta del envío: el riesgo la aceptaría pero la vela del fill todavía no llegó (una orden manual de ahora); se decide con esa vela y recién ahí entra al registro. |
| `ticket_verdict.v1` | La respuesta del riesgo a una orden **sin enviarla**: acepta o rechaza, con tamaño, riesgo, % de riesgo, apalancamiento y margen. La UI la muestra. |
| `ticket_costs.v1` | `GET /api/v1/paper/costs?instrument_id=…&side=…&size=…&nights=…[&price=…][&at=AAAA-MM-DD]` (#922; `at`, #925): costos previstos de entrar y salir al mismo precio medio (spread, slippage de las dos ejecuciones, comisión y financiación de `nights` noches, con signo), con el último cierre del broker o el `price` pedido. Mismo cálculo que el backtest (`round_trip_estimate`). Solo lectura, sin token; noches hasta `[paper] costs_max_nights`. Con `at` (solo con `price`, un día que ya terminó), el tipo de referencia vigente al final de ese día: lo usa el deslizador de noches de la lección 2.2. Sin cierre: 409; sin tipo de referencia: 409; instrumento que el broker no opera: 404. La usan la columna de costos del ticket y la calculadora de costos. |
| `position.v1` | Una posición abierta valuada al cierre de `as_of`: entrada, stop, `tp1`, último precio, P/L no realizado (en moneda y en R) y margen. |
| `paper_account.v1` | La cuenta simulada al cierre de `as_of`: capital, P/L, margen, apalancamiento, pérdida diaria usada, posiciones y kill switch. |
| `kill_switch_request.v1` | (UI → motor, `POST /api/v1/paper/kill-switch`, #869) El pedido manual para **activar** el kill switch: `confirm: true` obligatorio (la UI lo manda solo después de la advertencia) y un motivo de 1 a 200 caracteres, que se guarda como «Manual: …». No hay forma de desactivarlo por acá (spec §1.2). Si ya estaba activo: 409. Responde `paper_account.v1`. |
| `ops_status.v1` | `GET /api/v1/ops/status` (#314): compuerta del broker (`starting`, `ready`, `stopping` o `unavailable`), si acepta órdenes, la cuenta (kill switch con el motivo ya redactado, pérdida diaria usada y su límite de `config/risk.toml`, apalancamiento y posiciones; `null` sin broker) y la última reconciliación (al arrancar o periódica). Solo lectura; los números son los de `paper_account.v1`. |
| `ops_event.v1` | `GET /api/v1/ops/events` (#314): una línea del log de `cfds-obs` ya redactada (`ts`, `level`, `target`, `event` y el resto en `fields`). Entran los eventos del broker, las alertas y lo `warn` o `error`; en memoria, los últimos `[ops] feed_size`, y guardados en la tabla `ops_events` (#337, ver abajo). Desde #576 los eventos iguales (mismo `level`, `target`, `event` y `fields`) van **agrupados** en una fila con `count` y `last_seen` (opcionales: si faltan, 1 y `ts`; `ts` es la primera vez); la ruta devuelve `[ops] events_limit` grupos por defecto y `?limit=` hasta `[ops] feed_size`. Que un cliente cierre la conexión (recarga, cambio de vista, fin de un SSE) no es un evento: el gateway lo registra como `info` `client_closed`, fuera del feed y de la base. |

- **`ops_events`** (`infra/migrations/0035_ops_events.sql`, #337): los eventos de `ops_event.v1` **ya redactados** por el `Logger` de `cfds-obs`. Los guarda el gateway en segundo plano (`cfds_gateway::ops_store`): el broker nunca espera a la base; si la base no responde, el feed sigue en memoria, se reintenta cada `[ops] retry_secs` y salta la alerta de desconexión. `GET /api/v1/ops/events` lee de la base y, si falla, de memoria. **Solo agregar** con trigger: nunca se modifica, y solo borra el job de retención (`cargo run -p cfds-gateway --example ops_events_retention`, `[ops] retention_days`), que lo pide con `SET LOCAL cfds.ops_events_retention = 'on'`.
- **Solo modo paper:** ninguno de estos mensajes puede describir una orden real (CLAUDE.md §5, fase 11).
- **Una sola lista de motivos de rechazo**, compartida por `order_report.v1` y `ticket_verdict.v1`: los del módulo de riesgo más `no_price`, `unknown_instrument`, `stop_wrong_side` y `no_recent_candles` (#361: no alcanzan las velas cerradas recientes para el ATR, por ejemplo porque `ig_live` está en pausa sin cupo; antes salía como `invalid_input`) y `missing_fx_rate` (ADR 0013, #418: contrato en otra moneda que la cuenta sin tipo de cambio publicado a la hora de la señal; nunca se inventa uno). `group_risk_limit` (#670) es del riesgo: un grupo correlacionado del instrumento (`[correlation]` de `config/risk.toml`) ya llegó a su tope de riesgo abierto; apagado mientras no haya grupos. Un test comprueba que las dos listas sean iguales.
- **Sin ejecuciones parciales** en la simulación: la spec §12 las prevé solo para el registro real.
- Los escribe el motor (`cfds-broker`) y los lee la UI (terminal, #275), que hoy los tiene como mocks con `TODO(#275)`.
- **Guardado** (`infra/migrations/0028_paper_orders.sql`, solo agregar con trigger): `paper_orders` (cada `order.v1`, una vez por `order_id`, en orden de llegada, solo `mode = paper`) y `paper_order_reports` (su `order_report.v1`, uno por orden). Otro contenido para un `order_id` ya guardado es repintado: error. Con este registro el broker se reconstruye al arrancar y se reconcilia cada `[reconcile] every_minutes`. Las órdenes pendientes de su vela del fill (#479, `infra/migrations/0044_paper_pending_orders.sql`, solo agregar) se guardan como `order.v1` en `paper_pending_orders`, con su final en `paper_pending_outcomes` (`settled` al entrar al registro, en la misma transacción, o `dropped` con el motivo); las lee y escribe solo Rust, así que no hay contrato nuevo: la UI sigue viendo solo `pending` en `order_report.v1`.

### Análogos históricos (#148, #294)

| Contrato | Tabla | Contenido |
|---|---|---|
| `analog_report.v1` | `analog_reports` | El informe de análogos de la última ventana de un índice: fuente (`ig` o `futures`), día y cierre de la ventana, contexto (volatilidad y tasas), vecinos (índice, día y distancia) y, para "todos" y "mismo contexto", cuántos son, si son insuficientes, los percentiles del retorno por horizonte (fracciones), el % positivo y los toques de +R/−R. |

- **Solo informativo:** es la distribución de lo que pasó después de situaciones parecidas, **nunca un pronóstico ni una recomendación**. Con menos de `min_neighbors` vecinos, `insufficient = true` y se muestra "datos insuficientes".
- Lo calcula y lo escribe **solo Python** (`python -m cfds_intel.analogs --guardar`, migración 0029, solo agregar). Un informe igual al último del mismo día no se repite. Rust (gateway) y la UI lo leen sin recalcular.

### Evaluación de la Fase 5 (#298)

| Contrato | Tabla | Contenido |
|---|---|---|
| `walk_forward_report.v1` | `walk_forward_reports` | La evaluación de un instrumento: cada ventana walk-forward de `config/data_split.toml` (entrenamiento y prueba con los parámetros de config, cada tramo con sus métricas y comprar y mantener con costos y financiación), el resumen de las pruebas, la sensibilidad de los parámetros de `config/evaluation.toml` (solo con el entrenamiento) y su estabilidad, y el tramo **fuera de muestra aparte**. Fuente de las velas (`ig` o `futures`, con el instrumento derivado) y `config_sha256`. |

- **No elige nada:** la sensibilidad solo mide cómo cambian las métricas alrededor de los valores de config. Cambiar la estrategia es del dueño.
- El fuera de muestra se evalúa una sola vez, con los parámetros de config: la investigación (entrenamiento, prueba y sensibilidad) nunca lo toca (`research_period`).
- Decimales como texto y `null` cuando algo no está definido (un tramo sin velas no tiene métricas). Retornos y métricas en la moneda de la cuenta; los montos de comprar y mantener, en la del instrumento.
- **UI** (#316): el gateway lo sirve con `GET /api/v1/walk_forward?instrument=<id>` (el último, o `null`) y `GET /api/v1/walk_forward/{report_id}`. El bloque "Walk-forward / fuera de muestra" del detalle de una corrida (#304, `data-walk-forward`) muestra el último reporte del mismo `instrument_id` y `candle_source` (índice `(instrument_id, computed_at)`) tal cual llega: cada tramo trae sus métricas y comprar y mantener, sin nada que calcular en la UI.
- Lo escribe **solo Rust** (`PgJournal::record_walk_forward`, migración 0031, solo agregar con trigger). El mismo reporte (salvo `computed_at`) no guarda nada; con otro contenido es un error.

### Comparación paper vs backtest (fase 8, #315)

| Contrato | Contenido |
|---|---|
| `paper_comparison.v1` | Paper trading (registro del broker simulado) contra el backtest del mismo período, sobre las mismas velas cerradas y la misma config. Las operaciones se emparejan por la vela de la decisión. Trae las emparejadas (entrada, salida, tamaño, comisión, swap y P/L de cada lado, y su diferencia), las que faltan en paper, las que sobran, los rechazos de paper sin operación del backtest, y la diferencia total repartida por causa. |

- **Causas:** precio de ejecución, tamaño, comisión, swap, cierre de fin de semana (el broker simulado no lo hace, #278), rechazo del riesgo, y lo que falta o sobra en paper sin un rechazo que lo explique. **La suma de las causas es exactamente la diferencia**: montos redondeados a 8 decimales, en la moneda del instrumento.
- Es el criterio de aprobación de la fase 8 ("la diferencia está explicada"). Lo calcula solo Rust (`cfds_runner::compare`).
- **Guardado** (`infra/migrations/0032_paper_comparisons.sql`, solo agregar con trigger): `paper_comparisons`, con el documento entero y las columnas de búsqueda (instrumento y período). Lo escribe solo Rust (`PgJournal::record_paper_comparison`); la misma comparación otra vez no guarda nada y con otro contenido es un error. Se corre con el ejemplo `paper_vs_backtest` de `cfds-gateway` (`--guardar`).

### Aprendizaje continuo (fase 8b, #327)

| Contrato | Contenido |
|---|---|
| `learning_report.v1` | El informe periódico de la spec §15b, armado solo con el diario (`proposal.v1` + `outcome.v1`) de un período. Trae la **calibración** (tabla de confiabilidad por rango de probabilidad mostrada §13: casos, aciertos, promedio mostrado, frecuencia real e intervalo de Wilson, y "datos insuficientes" con menos de `min_cases`), una **muestra** por rango para verificarla a mano, el **aporte de cada señal** (R medio y % de TP1 con la señal y sin ella, con las muestras chicas marcadas) y las **propuestas de cambio** en texto, cada una con su evidencia. |
| `change_proposal.v1` | Una propuesta de cambio de un informe, guardada como nació (`pendiente_de_voto`), con su evidencia. |
| `change_vote.v1` | El voto de un miembro sobre una propuesta: a favor o en contra, y cuándo. Uno por miembro y propuesta. |

- **El sistema nunca se cambia solo:** cada propuesta nace `pendiente_de_voto` (spec §1.2: cambios de reglas o parámetros, 4 de 6 en 48 h). El informe solo lee el diario; nada aplica un cambio.
- **Votos** (spec §1.2, `config/votes.toml`): cambios de reglas o parámetros, 4 de 6 a favor dentro de 48 h; si no se llega en el plazo, o ya no se puede llegar, queda rechazada. El estado se calcula con los votos (`cfds_journal::votes::tally`); **contar votos no aplica nada**: el cambio se hace a mano en `config/` con el voto registrado.
- **Guardado** (`infra/migrations/0034_learning_votes.sql`, solo agregar con triggers): `learning_reports`, `change_proposals` (siempre `pendiente_de_voto`, lo impone un CHECK) y `change_votes` (único por miembro y propuesta). Lo escribe Rust (`PgJournal::record_learning_report` y `record_vote`). Se arma con el ejemplo `learning_report` de `cfds-journal`.
- La probabilidad mostrada es la guardada en la propuesta (`proposal.v1` `shown`, #333) cuando existe; si no (backtest), se recalcula con la tabla de entrenamiento (`cfds_journal::probability`). Umbrales en `config/learning.toml` y `config/probability.toml`.
- **UI (#331):** el gateway sirve la última `paper_comparison.v1` de cada instrumento (`GET /api/v1/paper_comparisons`), una por id (`/api/v1/paper_comparisons/{id}`), el último `learning_report.v1` guardado (`GET /api/v1/learning_report`, `PgJournal::latest_learning_report`; `null` si no hay ninguno) y el estado de cada una de sus propuestas (`GET /api/v1/learning_report/votes`, `change_vote_status.v1[]`). Performance los muestra tal cual. Votar no se hace desde la UI (cuentas y 2FA, decisión aparte).

| Contrato | Contenido |
|---|---|
| `change_vote_status.v1` | (respuesta del gateway) El estado de una propuesta de cambio en un momento: `change_id`, `status` (`pendiente_de_voto`, `aprobada` o `rechazada`) y los votos válidos `in_favor` y `against`. Lo cuenta el motor (`cfds_journal::votes::tally` con `config/votes.toml`, vía `PgJournal::change_statuses`). Solo lectura: contar votos nunca aplica un cambio. |

### Fondo del grupo (#179)

| Contrato | Tabla | Contenido |
|---|---|---|
| `fund_movement.v1` | `fund_movements` | Un aporte o retiro ya liquidado (spec §14): `id` (`fund:<fecha>:<orden>`), `settled_at`, `member_id`, `kind` (`contribution` o `withdrawal`), `amount` (en céntimos), `units`, `nav` y `currency`, con los decimales como string. |
| `fund_summary.v1` | (respuesta del gateway) | `GET /api/v1/fund` (#312): `currency`, `basis` (`last_settlement`: valuado al cerrar la última liquidación), `valued_at` (o `null`), `nav`, `total_value`, `total_units` y por miembro `units`, `value`, `net_contributions` y `pnl` (estos dos con signo). Lo calcula `cfds_fund::summary` desde el historial; la suma de `value` es `total_value`. |

- Tabla de **solo agregar**: un trigger impide `UPDATE` y `DELETE`. Guardar el mismo movimiento otra vez no duplica nada, y otro contenido con el mismo id es un error.
- El estado de cada miembro (unidades, aportes y retiros) **no se guarda aparte**: se reconstruye sumando el historial (`cfds_fund::Fund::replay`).
- Lo escribe el motor (`cfds-fund`, `PgFund`). Lo leen la UI (vista Fondo) y el aprendizaje.

### Academia (#709, #717)

Diseño en `docs/design/2026-11-academia.md` (§4 y §5.5). Todo lo calcula el motor (crate `cfds-academy`, que llega con #718); la UI solo muestra. Las claves de las respuestas **no** viajan a la UI.

| Contrato | Dónde | Qué es |
|---|---|---|
| `academy_catalog.v1` | `GET /api/v1/academy/catalog` | Niveles, lecciones, exámenes (preguntas con sus opciones, **sin** la respuesta correcta) y la herramienta que desbloquea cada lección (id estable `tool.<nombre>`), armado desde `config/academy.toml`. `catalog_version` es el SHA-256 del texto de esa config. Los umbrales (`quiz_pass_pct`, `locked_tools_visible`) son educativos, no de trading, y van con `provisional = true` hasta que el dueño los apruebe. Un examen sin preguntas todavía sale `ready = false` y no se puede rendir. Un examen de replay (#759) no tiene preguntas, sale listo y dice su tipo de sesión en `exam.replay_kind` (`levels`, `pivots` o `trades`). |
| `quiz_answer.v1` | body de `POST /api/v1/academy/quiz/{lesson_id}` | Las respuestas: una opción (`choice`) o un número como string decimal (`value`) por pregunta, con la `catalog_version` que se mostró (si ya no es la actual, el motor no corrige). |
| `quiz_result.v1` | respuesta de esa ruta, y detalle del intento guardado | Qué pregunta estuvo bien o mal (nunca la respuesta correcta), `score_pct` = correctas / total × 100 redondeado hacia abajo a 2 decimales, `pass_pct` vigente y `passed`. Una pregunta sin responder cuenta como incorrecta. |
| `academy_event.v1` | tabla `academy_events` (#718); el pedido de `POST /api/v1/academy/events` es `$defs/request` | Un evento de progreso: `exam_attempt` (con su `quiz_result.v1` en `quiz`, o su `exam_result.v1` en `replay` si es un examen de replay, #759; nunca los dos), `lesson_completed` (solo lecciones sin examen) o `tool_override` (`unlock` / `relock` de una herramienta o de todas con `*`), con quién (`member_id`) y cuándo. |
| `academy_progress.v1` | `GET /api/v1/academy/progress` | Estado calculado por el motor leyendo los eventos en orden: por lección, si se aprobó (y cuándo, la primera vez), intentos y mejor nota; por herramienta, si está abierta y si es por su lección o solo a mano. |
| `academy_lesson_doc.v1` | `GET /api/v1/academy/lessons/{lesson_id}/doc` (#798) | El texto de la lección en Markdown, tal como está en el repo (`docs/academia/`, el `doc` del catálogo). El motor lo lee al arrancar **solo dentro de esa carpeta** (la ruta sale del catálogo, nunca del pedido; un enlace simbólico que sale de la carpeta se rechaza) y lo valida con el formato de las lecciones. La UI lo muestra sin inyectar HTML. |
| `academy_tool_r.v1` | `GET /api/v1/academy/tools/r?size=&stop=&points=` (o `&money=`) (#925) | Conversor de la lección 7.1: 1 R, el resultado en puntos, en dinero y en R. Lo calcula `cfds_risk::drill::r_measures` (sin colchón por gaps, como el examen de replay). |
| `academy_tool_streak.v1` | `GET /api/v1/academy/tools/streak?equity=` (#925) | Mala racha de la lección 7.4: pérdidas de 1 R seguidas con la reducción gradual por caída de `config/risk.toml`, hasta el kill switch. Lo calcula `cfds_risk::drill::losing_streak`. |
| `academy_tool_daily_vol.v1` | `GET /api/v1/academy/tools/daily_vol?instrument=&days=` (#925) | Tabla de la lección 6.3: los últimos días guardados de `daily_indicator.v1` y `daily_vol_tercile.v1` de un instrumento, sin recalcular. |
| `academy_tool_alpha_budget.v1` | `GET /api/v1/academy/tools/alpha_budget` (#925) | Lección 10.2: `[alpha_budget]` de `config/research.toml`, el libro del presupuesto global y la apuesta máxima de hoy con lo que dejaría. |
| `academy_tool_edge_filter.v1` | `GET /api/v1/academy/tools/edge_filter?sigma=&cost=[&ic=]` (#925) | Lección 10.2: filtro de borde bruto `IC × σ_h ≥ k × C`. |
| `academy_tool_atr.v1` | `GET /api/v1/academy/tools/atr?instrument=&period=` (#925) | Lección 6.1: las últimas 96 velas cerradas de 15 m de IG y su ATR de Wilder con el período elegido (2 a 100), calculado por el motor. |
| `academy_tool_trend.v1` | `GET /api/v1/academy/tools/trend_r016` (#925) | Lección 10.5: R016 mes a mes (tendencia de 12 meses frente a comprar y mantener, EUR) desde el CSV de la ronda 2, con la cartera de igual peso y el crecimiento acumulado. |
| `academy_tool_fvg_placebo.v1` | `GET /api/v1/academy/tools/fvg_placebo` (#925) | Lección 5.4: H5.1 mes a mes (real − placebo, en ATR) desde la serie exportada del programa 5, con promedio, banda de ± 2 errores estándar simples y promedio por año. |

- **Solo agregar:** `academy_events` nunca se edita; cada intento queda guardado. El estado no se guarda aparte: se reconstruye.
- **Desbloqueo a mano:** `unlock` abre la herramienta aunque no se haya aprobado su lección; `relock` quita ese desbloqueo (vuelve a lo que digan las lecciones: lo aprobado sigue abierto). El último evento que alcanza a una herramienta (el suyo o uno de `*`) decide. Desbloquear no cambia nada del motor, del riesgo ni del paper.
- Una herramienta que no está en el catálogo no tiene candado. Los intentos guardados con otra `catalog_version` siguen contando para su lección.

#### Interactivos de las lecciones (#925)

Cálculos de ejemplo para los interactivos de las lecciones, en `cfds_academy::widgets`. Son `POST` sin efectos (no guardan nada ni tocan el riesgo, el paper ni las órdenes); el `POST` es solo para mandar el pedido en JSON, con el mismo token anti-CSRF que el resto de la Academia. La UI muestra la respuesta y no hace la cuenta.

| Contrato | Dónde | Qué es |
|---|---|---|
| `academy_position_pnl.v1` | `POST /api/v1/academy/widgets/position_pnl` (pedido en `$defs/request`) | Lección 1.2: el resultado de una posición de ejemplo (largo o corto) cerrada a un precio, antes de costos: puntos a favor y `points × size`. |
| `academy_candle_spread.v1` | `POST /api/v1/academy/widgets/candle_spread` (pedido en `$defs/request`) | Lección 2.1: una vela real de 15 minutos sorteada con una semilla **solo dentro del período de investigación** (las velas de los futuros, como el replay) con el spread típico del catálogo, el spread como % del rango de la vela y, con un stop, el spread en R. |
| `academy_news_fill.v1` | `POST /api/v1/academy/widgets/news_fill` (pedido en `$defs/request`) | Lección 2.3: las velas de 15 minutos alrededor de una publicación oficial (FOMC, CPI o empleo, `official_release.v1`) sorteada **solo del período de investigación**, y para cada vela `t` la ejecución en la apertura de `t+1` con medio spread y slippage (`fill_price`), y cuánto se movió el precio entre el cierre de `t` y esa apertura. |
| `academy_session_flow.v1` | `POST /api/v1/academy/widgets/session_flow` (pedido en `$defs/request`) | Lecciones 11.5 a 11.7 (#967): un día real de sesión de los futuros sorteado **solo del período de investigación**, con sus niveles de sesión (ORB, initial balance, overnight, día anterior y su área de valor) y, por vela, el delta **estimado** desde la vela (no es delta real), el acumulado de la sesión, los niveles tocados, el agotamiento y la divergencia con pivotes confirmados. |

#### Replay de exámenes (#720)

Una sesión de replay de la Academia (§5 del diseño): velas reales guardadas, instrumento, timeframe y fecha al azar con una semilla, **solo del período de investigación** (nunca los meses fuera de muestra de `config/data_split.toml`). La sesión vive en el motor (en memoria del gateway). El resultado de una sesión **de una lección** queda como evento de solo agregar (`academy_event.v1` con `replay`, #759), guardado antes de responder; una práctica no se guarda.

| Contrato | Dónde | Qué es |
|---|---|---|
| `replay_session.v1` | `POST /api/v1/academy/replay` (pedido: `$defs/request`) | La sesión: `session_id`, `kind` (`practice`, `levels`, `trades`, `pivots` desde #800, `bruni` desde #968, `flow` desde #981), semilla (u64 como string: la misma semilla con los mismos datos da la misma sesión), instrumento, timeframe, fuente, calentamiento, velas del examen, cursor, las velas visibles y las reglas con las que se califica. **Sin la fecha real**: cada vela (`$defs/bar`) lleva su número, el día de la sesión (1, 2, ...) y la hora UTC. |
| `replay_step.v1` | `POST /api/v1/academy/replay/{session_id}/step` (pedido: `$defs/request`, cuántas velas) | Solo las velas nuevas hasta el cursor nuevo. El motor nunca manda una vela posterior al cursor. En un examen de flujo (#981) el cursor se para en el próximo toque del motor y trae `flow` (niveles formados, flujo estimado de las velas nuevas y el toque pendiente). |
| `replay_flow_answer.v1` | `POST /api/v1/academy/replay/{session_id}/flow` (pedido: `$defs/request`) | Examen de flujo (#981, lección 11.7): en la vela del cursor que el motor marca como toque, el nivel tocado (uno que ya existía al empezar la vela), el agotamiento (`sellers`, `buyers`, `none`) y la divergencia (`bearish`, `bullish`, `none`). Una vez por toque; hasta contestar no se puede avanzar. No dice si acertó. |
| `replay_mark.v1` | `POST /api/v1/academy/replay/{session_id}/marks` (pedido: `$defs/request`) | Un nivel (`level`, con precio) o un pivote (`pivot_high` / `pivot_low`, en una vela ya visible), con el cursor que pone el motor. |
| `replay_order.v1` | `POST /api/v1/academy/replay/{session_id}/orders` (pedido: `$defs/request`) | Una entrada decidida al cierre de la vela del cursor `t` y ejecutada a mercado en la apertura de `t+1`: lado, stop (puede faltar: reprueba), objetivo, riesgo en % y el plan escrito antes. Es simulación de estudio, no una orden del broker. |
| `replay_judgement.v1` | `POST /api/v1/academy/replay/{session_id}/judgements` (pedido: `$defs/request`, #968) | En una sesión de Bruni (`kind = bruni`, siempre US100 en 15 m) o una práctica: lo que el alumno cree de cada condición de la estrategia C (estructura, área de valor desplazada, vuelta al área, cierre más allá de la vela anterior y del VAH/VAL + m, volumen eficiente y setup completo) en la vela del cursor, para un lado. Una vez por vela y lado. Lo corrige el motor al terminar contra la «Lente Bruni». `POST /api/v1/academy/replay/{session_id}/lens` devuelve `bruni_lens.v1` con las velas hasta el cursor y sin fechas. |
| `exam_result.v1` | `POST /api/v1/academy/replay/{session_id}/finish` | La calificación: primero el **proceso** regla por regla (`stop_present`, `stop_side`, `stop_in_range`, `risk_within_limit`, `plan_written`, `one_position`, `enough_trades`, `level_precision`, `enough_pivots`, `pivot_precision`, en un examen de Bruni `enough_judgements` y `judgement_accuracy`, #968, y en uno de flujo `enough_touches` y `flow_score`, #981), después la precisión y cobertura de niveles contra los del motor (con tolerancia en ATR, calculados hasta el cursor) y de pivotes contra los pivotes **confirmados** del motor (`pivots`, #800: misma vela y tipo, marcada después de la confirmación; antes es «adelantada»), los toques de un examen de flujo contra las marcas del motor (`flow`, #981) y al final el **resultado en R** (bruto, costos y neto), que se muestra y **no** aprueba ni reprueba. Opcional `bruni` (#968): cada juicio contra la lente del motor (cuenta solo lo que el motor puede decir). Recién acá se revela la fecha real (`revealed`). |

- **Sin mirar el futuro:** la ruta de pasos nunca devuelve una vela después del cursor; marcas y órdenes llevan el cursor del momento, que pone el motor. Una operación se califica con lo que se sabía al decidir (ATR, posición abierta) y su resultado se calcula al terminar.
- **Costos:** los del CFD del catálogo (`InstrumentCosts::from_spec`, mismas funciones que el backtest): medio spread y slippage en cada ejecución y financiación por noche. Con velas de futuros, la financiación neta es la del CFD menos lo que la base ya descontó (ADR 0015, #467).
- Los umbrales (operaciones por examen, tolerancia de niveles, calentamiento) son educativos y **provisorios** (`rules.provisional`).

#### Simulador de cuentas fondeadas (#802, #803)

§6 del diseño de la Academia. Lo calcula el motor (crate `cfds-propsim`); la UI solo muestra. Educativo: pagar una evaluación real es dinero real y queda fuera de la app.

| Contrato | Dónde | Qué es |
|---|---|---|
| `prop_rules.v1` | plantillas de `config/propsim.toml` (`GET /api/v1/lab/propsim/templates`, lista de `prop_rules.v1`) y dentro del pedido | Las reglas de una cuenta fondeada: fases de evaluación (objetivo, días mínimos y máximos, consistencia), corte del día de la firma (zona IANA y hora), pérdida diaria (% del tamaño o del saldo al inicio del día), caída máxima (`static`, `trailing_eod` o `trailing_intraday`, con o sin traba en el saldo inicial), etapa fondeada hasta el primer cobro (días, ganancia mínima, reparto) y cuotas. En una plantilla los valores pueden ir en `null` (en blanco); para simular, el motor exige los obligatorios y en los opcionales `null` = la regla no existe. |
| `prop_sim_request.v1` | body de `POST /api/v1/lab/propsim` | Reglas + riesgo por operación (% fijo del tamaño de la cuenta: 1 R = el mismo dinero siempre) + fuente: lista `trades` (cierre UTC y R), `report` (los R netos de un informe guardado, `lab_report.v1#/trade_list`) o `model` (el del simulador de varianza, con operaciones por día). Lo opcional de `monte_carlo` toma `[monte_carlo]` de `config/propsim.toml`. |
| `prop_sim_result.v1` | respuesta de esa ruta | `observed`: el recorrido determinista de la lista real (pasó, cobró, falló con qué regla y qué día de la firma, se acabó el tiempo o sin terminar). `monte_carlo`: probabilidades por intento con Wilson, por fase, cuotas y valor esperado en dinero, y la comparación con operaciones de esperanza 0 (`beats_zero_edge`). `unsimulable` y `upper_bound` cuando una regla no se pudo simular. |

- **No se inventan reglas:** la única plantilla es la genérica en blanco. Una plantilla con algún valor es de una firma real y necesita `source` (firma, enlace `https` a su reglamento publicado y fecha de lectura); sin eso el motor no arranca.
- **Saldo al cierre de cada operación:** sin capital vela por vela, la caída que sigue al máximo **intradía** no se simula (no se aproxima): queda en `unsimulable` y pasar es, como mucho, lo que se muestra. Tocar un límite es fallar.
- Montos en dinero como texto decimal (`Decimal`); probabilidades como texto decimal.

### Laboratorio de estrategias (#710, #725)

Diseño: `docs/design/2026-11-laboratorio.md`. El ejemplo `laboratorio` los lee y escribe como archivos JSON; los trabajos, sus eventos, los informes y las variantes probadas se guardan además en tablas de solo agregar (`lab_jobs`, `lab_job_events`, `lab_reports` y `lab_trials`, migración 0053, `cfds_journal::lab`, #774).

| Contrato | Contenido |
|---|---|
| `strategy_catalog.v1` | (motor → UI, `GET /api/v1/lab/catalog`) Qué bloques existen (`slot`: `entry`, `filter`, `stop` o `exit`), sus parámetros (`kind`: `integer`, `decimal`, `time`, `enum` o `boolean`, con rango inclusivo, `required` y `default`), los mercados, los modos que el motor corre y los topes (`limits`). Lo arma el motor desde `config/lab.toml` y `config/risk.toml`; la UI dibuja el formulario desde acá. |
| `strategy_spec.v1` | (UI o archivo → motor) La estrategia declarativa: `market`, `direction`, `entry` (condiciones unidas con "y"), `filters`, `stop`, `exit`, `risk_pct`, `cost_multiplier`, `period` y `mode`. Cada bloque es `{type, params}` con los nombres del catálogo. |
| `spec_validation.v1` | (motor → UI, `POST /api/v1/lab/validate`) `valid`, la versión del catálogo, el hash de la spec y el de su familia (o `null`) y la lista completa de errores con `code`, `path` (JSON Pointer) y `message`. |
| `lab_report.v1` | (motor → archivo, después UI) El informe de una corrida (§3 del diseño): operaciones y salidas, esperanza en R con IC, win rate con Wilson, profit factor, histograma de R, curva mensual con caída y comprar y mantener, Sharpe, Sortino y Sharpe deflactado con su N, PBO, Monte Carlo y riesgo de ruina, walk-forward, mitades, costos × 1,5, test de suerte, MAE/MFE, borde bruto contra costos, cortes y avisos. `votes` y `label` dicen si vota (en exploratorio, nunca). `report_id` = SHA-256 de lo que lo reproduce (spec, config, código, última vela, semilla). `trade_list` (opcional, #804): cierre UTC y R neto de cada operación, para los simuladores. |
| `lab_trial.v1` | (motor → archivo o tabla `lab_trials`, de solo agregar) Una variante probada: hash de la spec y de la familia, instrumento, timeframe, modo, versión del catálogo, informe y hora. Las variantes distintas de una familia suman al N del Sharpe deflactado del laboratorio; una spec repetida no suma de nuevo. |
| `lab_job_request.v1` | (UI → motor, `POST /api/v1/lab/jobs`) El pedido de una corrida: de 1 a `max_variants_per_run` specs de **una misma familia y un mismo período** (variantes para el PBO) y el capital hipotético inicial. El motor valida cada spec antes de encolar. Se guarda normalizado en `lab_jobs`. |
| `lab_job_event.v1` | (motor → UI, `GET /api/v1/lab/jobs/{job_id}` y el SSE `…/events`) Un paso del trabajo: `queued`, `running` (con `stage` y `percent`), `done` (con un `report_id` por spec, en el orden del pedido), `failed` (con `error`) o `cancelled`. Se guarda en `lab_job_events` (`seq` da el orden y es el id del evento SSE); un trabajo tiene un solo final. |
| `risk_preview.v1` | (motor → UI, `POST /api/v1/lab/risk_preview`, pedido en `$defs/request`) Vista previa de riesgo con un capital hipotético (#777): tamaño, nocional, apalancamiento, margen, pérdida si salta el stop (con el colchón por gaps), costo de ida y vuelta y qué límite recorta o rechaza (los códigos de `ticket_verdict.v1`). El mismo `cfds_risk::check` del broker simulado, sin estado de cuenta; el riesgo pedido se recorta al de `config/risk.toml`. Referencia: cierre de la última vela cerrada de futuros guardada. |
| `variance_sim_request.v1` | (UI → motor, `POST /api/v1/lab/variance`) Pedido del simulador de varianza (#801): fuente de los R (`model` con win rate, R medio ganador y perdedor y, opcional, `observed_trades` para la incertidumbre del win rate; `r_values`; o `report` con el `report_id` de un informe guardado), riesgo % por operación, operaciones, caminos, semilla y umbral de ruina. Lo que falta toma `[variance]` de `config/lab.toml`. |
| `variance_sim_report.v1` | (motor → UI) Bandas del capital p5/p25/p50/p75/p95, capital final, caída máxima con histograma, racha perdedora más larga y P(k pérdidas seguidas), riesgo de ruina con Wilson y, con incertidumbre, el win rate sorteado y la comparación con el win rate fijo. Educativo, sin efectos. |

- **El catálogo manda:** un bloque, un parámetro o un valor que el catálogo no tiene se rechaza (`spec_validation.v1`), aunque el schema de la spec lo acepte por su forma.
- **Un parámetro opcional ausente queda apagado:** el motor nunca rellena con `default` (es solo lo que la UI propone), así la spec dice exactamente lo que se corre.
- **Hash canónico:** SHA-256 de la spec con las claves ordenadas, los decimales normalizados como texto (`"2.0"` = `"2"`) y sin espacios. La **familia** (mismo instrumento y mismos tipos de bloque) agrupa las variantes para el N del Sharpe deflactado y el PBO; su definición es un punto PENDIENTE del dueño (§9 punto 2 del diseño).
- **Costos y riesgo:** `cost_multiplier` nunca menos que 1 y `risk_pct` nunca más que el de `config/risk.toml`.
- **Fuera de muestra:** un `period` que llega al fuera de muestra se rechaza (guardia `research_period`).
- **Modo confirmatorio:** existe en el contrato para el flujo de pre-registro (L13); hasta entonces el catálogo no lo lista y el motor lo rechaza (`mode_unavailable`).
- **Exploratorio, no vota:** en un `lab_report.v1` exploratorio `votes` es `false` y ninguna cifra cuenta para el N del proyecto (regla #660 §4.1; el punto 1 de §9 del diseño sigue PENDIENTE). Los números son texto decimal; `null` cuando no están definidos.
- **Trabajos idempotentes:** el id del trabajo es el SHA-256 del pedido normalizado (hashes de las specs y capital) y su intento: el mismo pedido devuelve el mismo trabajo mientras no haya fallado ni se haya cancelado; después, el intento siguiente.
- **Solo agregar:** `lab_jobs`, `lab_job_events`, `lab_reports` y `lab_trials` no se modifican ni se borran (trigger). El estado de un trabajo es su último evento. Los informes, las variantes y el `done` se guardan en una sola transacción: un trabajo cancelado antes no deja nada.
- Las reglas de cuentas fondeadas (`prop_rules.v1`) y su simulación son de la Academia (`docs/design/2026-11-academia.md`), no del laboratorio.

### Nube: sincronización a Supabase (ADR 0019 fase 3b, #962)

| Contrato | Tabla | Contenido |
|---|---|---|
| `cloud_sync_run.v1` | `cloud_sync_log` (en la nube) | Una fila por tabla y corrida de `cfds-cloud-sync`: `owner_id`, `run_id`, `table_name`, `rows_read`, `rows_pruned`, `started_at`, `finished_at` y `origin` (`mac-mini`). |

- El esquema de la nube está en `infra/supabase/schema.sql` y se aplica a mano (`docs/guides/supabase-sync.md`). No es una migración local.
- Las tablas sincronizadas tienen las columnas de sus propios contratos (`academy_event.v1`, `journal_note.v1`, `backtest_run.v1`, `news_item.v1`, `eia_release.v1`, `eia_weekly_value.v1`, `gdelt_article.v1` y `gdelt_event.v1`), con estas diferencias: se agregan `owner_id` (el usuario de Supabase Auth del dueño) y `synced_at`; `academy_events` no tiene `replay` (trae niveles con precios), sino `replay_passed`; y `backtest_runs` no tiene `news`.
- **Un solo sentido:** la nube no escribe nada que baje al Mac mini. RLS en cada tabla: solo el dueño lee sus filas (`owner_id = auth.uid()`).

### Estudios descriptivos (#1031)

| Contrato | Dónde | Contenido |
|---|---|---|
| `gateway_seasonality.v1` | (respuesta del gateway) | `GET /api/v1/analytics/seasonality` (#1037): el año en curso de cada serie de `config/eia.toml` contra la banda (mínimo, máximo y promedio por semana ISO) de los `[seasonality] band_years` años anteriores, y los retornos mensuales de los instrumentos de `config/analytics.toml` con velas diarias cerradas. Lo calcula `cfds-analytics`; la UI no calcula. |
| `gateway_event_study.v1` | (respuesta del gateway) | `GET /api/v1/analytics/event-study` (#1038): por tipo de publicación con sorpresa del motor (EIA contra su estacionalidad, calendario BLS/Forex Factory con `cfds_market_data::surprise`, novedad del FOMC contra un umbral fijo) y por instrumento, el camino promedio en % y la banda de percentiles en las `hours` horas siguientes a la **hora de publicación**, por lado de la sorpresa, con `n`. Solo eventos con el camino entero antes de `[event_study] oos_from` y velas de 1h cerradas antes de ese corte. |
| `gateway_correlation.v1` | (respuesta del gateway) | `GET /api/v1/analytics/correlation` (#1039): Pearson móvil de los cambios diarios (retorno; diferencia para rendimientos) entre cada par de series de `[correlation]` (`daily_candles`, `futures_bars_1d`, `vix_daily`, `treasury_yields`) en 20/60/250 días comunes, con quiebres de régimen (`|ρ corta − ρ larga| ≥ break_threshold`). Solo barras cerradas o publicadas hasta `as_of`; sin repintado. Una serie sin datos sale con `last_date: null`. |

- Son **descriptivos, no pronósticos**: no son pruebas de hipótesis, no votan y no van al presupuesto de error ni al registro de resultados.
- Nada leído o cerrado después de `as_of` entra (`retrieved_at ≤ as_of` en la EIA, `end ≤ as_of` en las velas). Un mes entra al mapa solo cuando terminó.
