/**
 * Gráfico de TradingView al lado de los nuestros (#943). Los símbolos, el script y los intervalos
 * salen de `config/tradingview.toml` (nada hardcodeado); acá solo se leen, se validan al cargar y
 * se arma la configuración del widget. No calcula nada de trading: es un gráfico ajeno para mirar.
 */
import source from '../../../config/tradingview.toml?raw'

export type TradingViewConfig = {
  scriptUrl: string
  locale: string
  timezone: string
  /** nuestro timeframe → intervalo del widget */
  intervals: Record<string, string>
  /** nuestro instrumento → símbolo de TradingView */
  symbols: Record<string, string>
  /** instrumentos sin gráfico de TradingView, con el motivo */
  excluded: Record<string, string>
}

type Tables = Record<string, Record<string, string>>

/**
 * Lee el subconjunto de TOML que usa el archivo: tablas `[nombre]` y pares `clave = "texto"`
 * (clave suelta o entre comillas), con comentarios `#`. Cualquier otra línea es un error.
 */
export function parseTables(text: string): Tables {
  const out: Tables = {}
  let table: Record<string, string> | null = null
  text.split('\n').forEach((raw, i) => {
    const line = raw.replace(/^\s+|\s+$/g, '')
    if (line === '' || line.startsWith('#')) return
    const head = /^\[([A-Za-z0-9_]+)\]\s*(#.*)?$/.exec(line)
    if (head) {
      table = out[head[1]] ??= {}
      return
    }
    const pair = /^(?:"([^"]+)"|([A-Za-z0-9_.-]+))\s*=\s*"([^"]*)"\s*(#.*)?$/.exec(line)
    if (!pair || !table) throw new Error(`config/tradingview.toml, línea ${i + 1}: no se entiende`)
    table[pair[1] ?? pair[2]] = pair[3]
  })
  return out
}

/** Solo scripts de TradingView, por https. */
export function isOfficialScript(url: string): boolean {
  try {
    const u = new URL(url)
    return (
      u.protocol === 'https:' &&
      (u.hostname === 'tradingview.com' || u.hostname.endsWith('.tradingview.com'))
    )
  } catch {
    return false
  }
}

export function parseConfig(text: string): TradingViewConfig {
  const t = parseTables(text)
  const widget = t.widget ?? {}
  const need = (k: string) => {
    const v = widget[k]
    if (!v) throw new Error(`config/tradingview.toml: falta [widget] ${k}`)
    return v
  }
  const scriptUrl = need('script_url')
  if (!isOfficialScript(scriptUrl))
    throw new Error('config/tradingview.toml: script_url tiene que ser https de tradingview.com')
  const symbols = t.symbols ?? {}
  for (const [id, s] of Object.entries(symbols))
    if (!/^[A-Z0-9_]+:[A-Z0-9._!]+$/.test(s))
      throw new Error(`config/tradingview.toml: símbolo inválido para ${id}: "${s}"`)
  if (!t.intervals || Object.keys(t.intervals).length === 0)
    throw new Error('config/tradingview.toml: falta [intervals]')
  const excluded = t.excluded ?? {}
  for (const id of Object.keys(excluded))
    if (id in symbols)
      throw new Error(`config/tradingview.toml: ${id} tiene símbolo y está excluido`)
  return {
    scriptUrl,
    locale: need('locale'),
    timezone: need('timezone'),
    intervals: t.intervals,
    symbols,
    excluded,
  }
}

/** La configuración del repo, validada al cargar el módulo. */
export const TRADINGVIEW: TradingViewConfig = parseConfig(source)

export type Theme = 'dark' | 'light'

/**
 * El JSON que lee el script del widget. Con el instrumento fijo (sin cambiarlo desde el widget),
 * en UTC y con los colores de nuestro tema.
 */
export function widgetConfig(
  cfg: TradingViewConfig,
  symbol: string,
  timeframe: string,
  theme: Theme,
  colors: { background?: string; grid?: string } = {},
) {
  return {
    autosize: true,
    symbol,
    interval: cfg.intervals[timeframe] ?? 'D',
    timezone: cfg.timezone,
    theme,
    style: '1',
    locale: cfg.locale,
    allow_symbol_change: false,
    calendar: false,
    save_image: false,
    support_host: 'https://www.tradingview.com',
    ...(colors.background ? { backgroundColor: colors.background } : {}),
    ...(colors.grid ? { gridColor: colors.grid } : {}),
  }
}
