/**
 * Botón "Script para TradingView" (#944): pide al motor el script de Pine de la vista que se está
 * mirando (mismo instrumento, timeframe y fuente) y lo ofrece para copiar o descargar. La UI no
 * arma el script ni calcula nada: muestra lo que manda el gateway.
 */
import { useState } from 'react'

import { fetchPine, type PineExport } from '@/lib/pine-api'
import type { ViewSource, ViewTimeframe } from '@/lib/liquidity-contracts'
import { dateTimeUtc } from '@/lib/format'

const btn =
  'min-h-8 rounded-sm border border-border px-2.5 text-[12px] font-semibold transition-colors hover:bg-surface disabled:opacity-50'

type State =
  | { status: 'idle' }
  | { status: 'loading' }
  | { status: 'error'; message: string }
  | { status: 'ok'; data: PineExport; copied?: 'ok' | 'error' }

function download(data: PineExport) {
  const blob = new Blob([data.script], { type: 'text/plain;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = data.filename
  a.click()
  URL.revokeObjectURL(url)
}

export function PineExportButton({
  instrument,
  timeframe,
  source,
}: {
  instrument: string
  timeframe: ViewTimeframe
  source: ViewSource['id']
}) {
  const [state, setState] = useState<State>({ status: 'idle' })
  const generate = () => {
    setState({ status: 'loading' })
    fetchPine(instrument, timeframe, source).then(
      (data) => setState({ status: 'ok', data }),
      (e: unknown) =>
        setState({ status: 'error', message: e instanceof Error ? e.message : String(e) }),
    )
  }
  return (
    <div className="grid gap-2" data-pine-export>
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          className={btn}
          onClick={generate}
          disabled={state.status === 'loading'}
        >
          {state.status === 'loading' ? 'Generando…' : 'Script para TradingView'}
        </button>
        {state.status === 'ok' && (
          <>
            <button
              type="button"
              className={btn}
              onClick={() => {
                if (!navigator.clipboard) {
                  setState({ ...state, copied: 'error' })
                  return
                }
                navigator.clipboard.writeText(state.data.script).then(
                  () => setState({ ...state, copied: 'ok' }),
                  () => setState({ ...state, copied: 'error' }),
                )
              }}
            >
              Copiar
            </button>
            <button type="button" className={btn} onClick={() => download(state.data)}>
              Descargar .pine
            </button>
          </>
        )}
      </div>
      {state.status === 'error' && (
        <p role="alert" className="text-[12px]">
          No se pudo generar el script: {state.message}
        </p>
      )}
      {state.status === 'ok' && (
        <p role="status" className="text-[12px] text-muted-foreground">
          Foto del {dateTimeUtc(state.data.generated_at)}: {state.data.counts.liquidity_levels}{' '}
          niveles, {state.data.counts.support_resistance} soportes/resistencias,{' '}
          {state.data.counts.pivots} pivotes y {state.data.counts.signals} señales
          {state.data.truncated ? ' (recortado: entran las más nuevas)' : ''}. Pegalo en el editor
          de Pine de TradingView. No se actualiza solo y es solo informativo.
          {state.copied === 'ok' && ' Copiado.'}
          {state.copied === 'error' && ' No se pudo copiar: usá Descargar.'}
        </p>
      )}
    </div>
  )
}
