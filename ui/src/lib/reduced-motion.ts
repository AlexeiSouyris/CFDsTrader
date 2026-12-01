/** `true` si la persona pidió menos movimiento (`prefers-reduced-motion: reduce`). */
export const prefersReducedMotion = () =>
  typeof window !== 'undefined' &&
  window.matchMedia?.('(prefers-reduced-motion: reduce)').matches === true
