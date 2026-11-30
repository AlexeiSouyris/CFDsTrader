/**
 * Grupos plegados del menú (#992): los grupos que la persona cerró se recuerdan en este navegador.
 * Sin `localStorage` (navegación privada, bloqueado) todo sigue andando: los grupos arrancan
 * abiertos y el cambio vale para esta visita.
 */
import { useState } from 'react'

export const NAV_COLLAPSED_KEY = 'cfds.nav.collapsed'

/** Los ids de los grupos plegados que se guardaron (solo textos; lo demás se ignora). */
export function loadCollapsed(): string[] {
  try {
    const raw = localStorage.getItem(NAV_COLLAPSED_KEY)
    if (!raw) return []
    const v: unknown = JSON.parse(raw)
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : []
  } catch {
    return []
  }
}

export function saveCollapsed(ids: readonly string[]) {
  try {
    localStorage.setItem(NAV_COLLAPSED_KEY, JSON.stringify([...ids]))
  } catch {
    // sin almacenamiento: vale para esta visita
  }
}

/**
 * Qué grupos están plegados y cómo cambiar uno. El grupo de la vista abierta (`current`) se ve
 * siempre abierto, aunque esté guardado como plegado.
 */
export function useCollapsedGroups(current: string | undefined) {
  const [collapsed, setCollapsed] = useState<string[]>(loadCollapsed)
  const isOpen = (id: string) => id === current || !collapsed.includes(id)
  const toggle = (id: string) => {
    setCollapsed((prev) => {
      // el grupo de la vista abierta no se pliega: su vista quedaría escondida
      if (id === current) return prev
      const next = prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
      saveCollapsed(next)
      return next
    })
  }
  return { isOpen, toggle }
}
