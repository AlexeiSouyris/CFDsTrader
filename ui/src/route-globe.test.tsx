import { describe, expect, it } from 'vitest'

import { angle, landDots, rotate, slerp, toVec } from '@/components/ui/route-globe-utils/globe'
import { isLand } from '@/components/ui/route-globe-utils/land'

const HUB = { name: 'Puerto A', lon: 50, lat: 26 }

describe('geometría del globo', () => {
  it('toVec da vectores unitarios y slerp queda sobre la esfera entre los extremos', () => {
    const a = toVec(HUB.lon, HUB.lat)
    const b = toVec(121, 30)
    expect(Math.hypot(...a)).toBeCloseTo(1, 9)
    const m = slerp(a, b, 0.5)
    expect(Math.hypot(...m)).toBeCloseTo(1, 9)
    expect(angle(a, m)).toBeCloseTo(angle(a, b) / 2, 9)
    expect(slerp(a, b, 0)).toEqual(a)
  })

  it('girar por -lon pone el punto de frente (z máximo)', () => {
    const v = rotate(toVec(50, 0), (-50 * Math.PI) / 180, 0)
    expect(v[2]).toBeCloseTo(1, 9)
  })

  it('la máscara distingue tierra de mar en puntos obvios', () => {
    expect(isLand(20, 0)).toBe(true) // África central
    expect(isLand(-60, -10)).toBe(true) // Amazonía
    expect(isLand(100, 60)).toBe(true) // Siberia
    expect(isLand(-30, 0)).toBe(false) // Atlántico
    expect(isLand(-150, 0)).toBe(false) // Pacífico
    expect(isLand(51, 42)).toBe(false) // mar Caspio (agujero)
    expect(isLand(34, 43)).toBe(false) // mar Negro (agujero)
  })

  it('los puntos de tierra son una fracción razonable y se calculan una sola vez', () => {
    const dots = landDots(6000)
    expect(dots.length / 6000).toBeGreaterThan(0.2)
    expect(dots.length / 6000).toBeLessThan(0.4)
    expect(landDots(6000)).toBe(dots)
  })
})
