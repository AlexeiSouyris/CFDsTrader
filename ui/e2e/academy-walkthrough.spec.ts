/**
 * «Paso a paso» de la Academia (#887) en un navegador real: la animación de la lección 4.1 avanza,
 * no tiene fallas serias de axe y a 375 px no desplaza la página de costado. El navegador de las
 * pruebas pide movimiento reducido: los pasos cambian sin transiciones.
 */
import AxeBuilder from '@axe-core/playwright'
import { expect, test } from '@playwright/test'

import academyLessonDoc from './fixtures/academy-lesson-doc.json' with { type: 'json' }
import { MOBILE, openView } from './support'

for (const mobile of [false, true]) {
  test(`4.1: el paso a paso avanza${mobile ? ' (375 px)' : ''}`, async ({ page }) => {
    if (mobile) await page.setViewportSize(MOBILE)
    const { unmocked, errors } = await openView(page, 'academia', 'dark', async (p) => {
      await p.route('**/api/v1/academy/lessons/4.1/doc', (r) =>
        r.fulfill({ json: { ...academyLessonDoc, lesson_id: '4.1' } }),
      )
    })
    const map = page.getByRole('navigation', { name: 'Mapa de niveles' })
    await map.getByRole('button', { name: /Pivote confirmado/ }).click()
    const anim = page.getByRole('figure', { name: 'Animación: Fijar un alto' })
    await expect(anim).toBeVisible()
    await expect(anim.getByText(/^1\/6/)).toBeVisible()
    await anim.getByRole('button', { name: 'Siguiente' }).click()
    await expect(anim.getByText(/candidata a alto/)).toBeVisible()
    await page.getByRole('button', { name: 'Fijar un bajo' }).click()
    await expect(page.getByRole('figure', { name: 'Animación: Fijar un bajo' })).toBeVisible()

    const { violations } = await new AxeBuilder({ page }).include('figure').analyze()
    expect(
      violations.filter((v) => v.impact === 'serious' || v.impact === 'critical').map((v) => v.id),
    ).toEqual([])
    if (mobile) {
      const wide = await page.evaluate(
        () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
      )
      expect(wide).toBe(false)
    }
    expect(errors).toEqual([])
    expect(unmocked).toEqual([])
  })
}
