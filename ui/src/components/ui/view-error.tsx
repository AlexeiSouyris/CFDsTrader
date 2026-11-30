/**
 * Si una vista no se puede dibujar (#988), un aviso con «Recargar» en vez de la pantalla en negro.
 * Si el problema es que no se pudo bajar su chunk (versión vieja o el gateway reiniciándose), la
 * página se recarga sola una vez (`lib/chunk-reload`); si vuelve a fallar, queda el aviso.
 */
import { RotateCw } from 'lucide-react'
import { Component, type ErrorInfo, type ReactNode } from 'react'

import { hardReload, isChunkLoadError, reloadOnce } from '@/lib/chunk-reload'

type Props = { children: ReactNode }
type State = { error: Error | null; reloading: boolean }

export class ViewErrorBoundary extends Component<Props, State> {
  state: State = { error: null, reloading: false }

  static getDerivedStateFromError(error: unknown): Partial<State> {
    return { error: error instanceof Error ? error : new Error(String(error)) }
  }

  componentDidCatch(error: unknown, info: ErrorInfo) {
    if (isChunkLoadError(error) && reloadOnce()) {
      this.setState({ reloading: true })
      return
    }
    console.error('la vista no se pudo dibujar', error, info.componentStack)
  }

  render() {
    const { error, reloading } = this.state
    if (!error) return this.props.children
    if (reloading) return <div aria-busy="true" className="min-h-[50vh]" />
    return <ViewErrorCard chunk={isChunkLoadError(error)} />
  }
}

export function ViewErrorCard({ chunk }: { chunk: boolean }) {
  return (
    <section role="alert" className="grid min-h-[50vh] place-items-center p-4 text-center">
      <div className="max-w-md rounded-md border border-border bg-card p-6">
        <h2 className="text-[16px] font-bold">
          {chunk ? 'No se pudo cargar esta parte de la app' : 'Esta vista no se pudo mostrar'}
        </h2>
        <p className="mt-2 text-[13px] text-muted-foreground">
          {chunk
            ? 'Probablemente hay una versión nueva o el servidor se estaba reiniciando. Recargá la página para tomar la versión actual.'
            : 'Algo falló al dibujarla. Recargar la página suele arreglarlo.'}
        </p>
        <button
          type="button"
          onClick={() => void hardReload()}
          className="mt-4 inline-flex min-h-9 items-center gap-2 rounded-sm bg-primary px-3 text-[12.5px] font-bold text-primary-foreground"
        >
          <RotateCw className="size-4" aria-hidden="true" />
          Recargar
        </button>
      </div>
    </section>
  )
}
