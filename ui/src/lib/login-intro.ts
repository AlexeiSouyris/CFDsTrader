/**
 * Piezas de la intro de ingreso (#989) que no son componentes: cuándo va, la carga aparte de la
 * animación y la hora del mensaje de ingreso.
 */
import { lazyView } from '@/lib/lazy-view'

/** La animación en su chunk (`login-intro.tsx`): no pesa en el paquete principal. */
export const LoginIntroLazy = lazyView(() =>
  import('@/components/ui/login-intro').then((m) => m.LoginIntro),
)

/** Baja la animación sin mostrarla (desde el ingreso, con el navegador libre). */
export const preloadLoginIntro = () => LoginIntroLazy.preload()

/** Si la intro va: no con movimiento reducido. */
export function loginIntroWanted(): boolean {
  if (typeof window === 'undefined') return false
  return window.matchMedia?.('(prefers-reduced-motion: reduce)').matches !== true
}

/** "30-11-2026 14:32 UTC". */
export function utcStamp(d: Date): string {
  const p = (n: number) => String(n).padStart(2, '0')
  return `${p(d.getUTCDate())}-${p(d.getUTCMonth() + 1)}-${d.getUTCFullYear()} ${p(d.getUTCHours())}:${p(d.getUTCMinutes())} UTC`
}
