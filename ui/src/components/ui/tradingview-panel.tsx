/**
 * El gráfico de TradingView del mismo instrumento, debajo del nuestro (#943). Es el widget gratuito
 * "Advanced Chart", sin cuenta. Cerrado por defecto: el script de TradingView se pide recién al
 * abrirlo, así que la carga de la app no crece y nada sale a TradingView sin que se pida. Abierto o
 * cerrado se recuerda en el navegador.
 *
 * Solo para mirar: el símbolo sale de `config/tradingview.toml`, el widget no puede cambiarlo y no
 * se lee nada de él. Nuestras velas siguen siendo las del motor.
 */
import { ExternalLink } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'

import { TRADINGVIEW, widgetConfig, type Theme, type TradingViewConfig } from '@/lib/tradingview'

const OPEN_KEY = 'cfds.tradingview.open'

const readOpen = () => {
  try {
    return localStorage.getItem(OPEN_KEY) === '1'
  } catch {
    return false
  }
}
const writeOpen = (open: boolean) => {
  try {
    localStorage.setItem(OPEN_KEY, open ? '1' : '0')
  } catch {
    // sin almacenamiento (ventana privada): solo no se recuerda
  }
}

/** El tema que rige en el elemento: el `data-theme` más cercano (oscuro si no hay). */
const themeOf = (el: Element | null): Theme =>
  el?.closest('[data-theme]')?.getAttribute('data-theme') === 'light' ? 'light' : 'dark'

/** El fondo de la sección, si es un color hex (lo único que se le pasa al widget). */
const backgroundOf = (el: Element): string | undefined => {
  const v = getComputedStyle(el).getPropertyValue('--section-bg').trim()
  return /^#[0-9a-f]{6}$/i.test(v) ? v : undefined
}

export function TradingViewPanel({
  instrument,
  timeframe,
  height = 480,
  config = TRADINGVIEW,
}: {
  instrument: string
  timeframe: string
  height?: number
  config?: TradingViewConfig
}) {
  const [open, setOpen] = useState(readOpen)
  const symbol = config.symbols[instrument]
  const toggle = () =>
    setOpen((o) => {
      writeOpen(!o)
      return !o
    })
  return (
    <section
      data-tradingview
      aria-label="Gráfico de TradingView"
      className="rounded-section border border-border bg-section p-2"
    >
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          aria-expanded={open}
          onClick={toggle}
          className="inline-flex h-8 items-center gap-1.5 rounded-section border border-border px-2.5 text-[12px] font-bold text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring"
        >
          <ExternalLink className="size-3.5" aria-hidden />
          {open ? 'Ocultar TradingView' : 'Ver en TradingView'}
        </button>
        <span className="text-[11px] text-muted-foreground">
          {symbol
            ? `${symbol} · gráfico de TradingView, no el del motor`
            : `${instrument}: sin gráfico de TradingView (${config.excluded[instrument] ?? 'sin símbolo en config/tradingview.toml'})`}
        </span>
      </div>
      {open && symbol && (
        <TradingViewWidget config={config} symbol={symbol} timeframe={timeframe} height={height} />
      )}
      {open && symbol && (
        <p className="mt-1 px-1 text-[11px] leading-snug text-muted-foreground">
          {/* atribución que pide TradingView al embeber el widget */}
          <a
            href="https://www.tradingview.com/"
            target="_blank"
            rel="noopener nofollow noreferrer"
            className="underline-offset-2 hover:text-foreground hover:underline"
          >
            Gráfico de TradingView
          </a>
          . No es el precio del motor: viene de otro proveedor (los CFD de IG no cotizan en
          TradingView) y puede diferir. Solo para mirar.
        </p>
      )}
    </section>
  )
}

/** Monta el script oficial del widget en su contenedor; lo rearma si cambia algo. */
function TradingViewWidget({
  config,
  symbol,
  timeframe,
  height,
}: {
  config: TradingViewConfig
  symbol: string
  timeframe: string
  height: number
}) {
  const ref = useRef<HTMLDivElement>(null)
  const [theme, setTheme] = useState<Theme>('dark')

  // sigue al tema de la app (el `data-theme` del contenedor)
  useEffect(() => {
    const el = ref.current
    if (!el) return
    const themed = el.closest('[data-theme]')
    setTheme(themeOf(el))
    if (!themed) return
    const mo = new MutationObserver(() => setTheme(themeOf(el)))
    mo.observe(themed, { attributes: true, attributeFilter: ['data-theme'] })
    return () => mo.disconnect()
  }, [])

  useEffect(() => {
    const el = ref.current
    if (!el) return
    // se monta en una tarea aparte: si el efecto se deshace enseguida (modo estricto de React o un
    // cambio rápido), el script viejo nunca se inserta y no corre sin su contenedor
    let cancelled = false
    queueMicrotask(() => {
      if (cancelled) return
      const box = document.createElement('div')
      box.className = 'tradingview-widget-container'
      box.style.height = '100%'
      box.style.width = '100%'
      const target = document.createElement('div')
      target.className = 'tradingview-widget-container__widget'
      target.style.height = '100%'
      target.style.width = '100%'
      const script = document.createElement('script')
      script.type = 'text/javascript'
      script.src = config.scriptUrl
      script.async = true
      // el script lee su configuración de su propio texto
      script.textContent = JSON.stringify(
        widgetConfig(config, symbol, timeframe, theme, { background: backgroundOf(el) }),
      )
      box.append(target, script)
      el.replaceChildren(box)
    })
    return () => {
      cancelled = true
      el.replaceChildren()
    }
  }, [config, symbol, timeframe, theme])

  return (
    // el alto va en este div: el script de TradingView le pisa el estilo al de adentro
    <div className="mt-2 w-full overflow-hidden rounded-section" style={{ height }}>
      <div ref={ref} data-tradingview-widget={symbol} className="size-full" />
    </div>
  )
}
