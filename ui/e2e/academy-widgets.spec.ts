/**
 * Interactivos de las lecciones (#925) en un navegador real: se ven en su lección, sin fallas
 * serias de axe y, a 375 px, sin desplazar la página de costado.
 */
import AxeBuilder from '@axe-core/playwright'
import { expect, test, type Page } from '@playwright/test'

import academyCatalog from './fixtures/academy-catalog.json' with { type: 'json' }
import academyLessonDoc from './fixtures/academy-lesson-doc.json' with { type: 'json' }
import { MOBILE, openView } from './support'

async function checks(page: Page, region: string, mobile: boolean) {
  const { violations } = await new AxeBuilder({ page }).include(region).analyze()
  expect(
    violations.filter((v) => v.impact === 'serious' || v.impact === 'critical').map((v) => v.id),
  ).toEqual([])
  if (mobile) {
    const wide = await page.evaluate(
      () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
    )
    expect(wide).toBe(false)
  }
}

for (const mobile of [false, true]) {
  test(`0.3: recorrido por los candados${mobile ? ' (375 px)' : ''}`, async ({ page }) => {
    if (mobile) await page.setViewportSize(MOBILE)
    const { unmocked, errors } = await openView(page, 'academia', 'dark', async (p) => {
      await p.route('**/api/v1/academy/lessons/*/doc', (r) => r.fulfill({ json: academyLessonDoc }))
    })
    const map = page.getByRole('navigation', { name: 'Mapa de niveles' })
    await map.getByRole('button', { name: /Cómo se usa la Academia/ }).click()
    const tour = page.getByRole('region', { name: 'Recorrido por los candados' })
    await expect(tour).toBeVisible()
    await expect(tour.locator('[data-tour-tool="tool.watchlist"]')).toContainText('Watchlist')
    await checks(page, 'section[aria-label="Recorrido por los candados"]', mobile)
    await page.getByRole('button', { name: 'Siguiente' }).click()
    await page.getByRole('button', { name: 'Siguiente' }).click()
    await expect(tour).toContainText('lección 1.1')
    await tour.getByRole('link', { name: 'Ir a la lección 1.1' }).click()
    await expect(
      page.getByRole('heading', { level: 2, name: /Contado, futuros y CFD/ }),
    ).toBeVisible()
    expect(errors).toEqual([])
    expect(unmocked).toEqual([])
  })
}

for (const mobile of [false, true]) {
  test(`1.2: posición larga o corta${mobile ? ' (375 px)' : ''}`, async ({ page }) => {
    if (mobile) await page.setViewportSize(MOBILE)
    const { unmocked, errors } = await openView(page, 'academia', 'dark', async (p) => {
      await p.route('**/api/v1/academy/lessons/*/doc', (r) => r.fulfill({ json: academyLessonDoc }))
    })
    const map = page.getByRole('navigation', { name: 'Mapa de niveles' })
    await map.getByRole('button', { name: /Largo y corto/ }).click()
    await expect(page.locator('[data-pnl-result="50"]')).toBeVisible()
    await page.getByRole('button', { name: 'Corto', exact: true }).click()
    await expect(page.locator('[data-pnl-result="-50"]')).toBeVisible()
    await checks(page, '[data-widget="long-short"]', mobile)
    expect(errors).toEqual([])
    expect(unmocked).toEqual([])
  })
}

for (const mobile of [false, true]) {
  test(`4.1: pivotes que aparecen al confirmarse${mobile ? ' (375 px)' : ''}`, async ({ page }) => {
    if (mobile) await page.setViewportSize(MOBILE)
    const { unmocked, errors } = await openView(page, 'academia', 'dark', async (p) => {
      await p.route('**/api/v1/academy/lessons/*/doc', (r) => r.fulfill({ json: academyLessonDoc }))
    })
    const map = page.getByRole('navigation', { name: 'Mapa de niveles' })
    await map.getByRole('button', { name: /Pivote confirmado/ }).click()
    const widget = page.locator('[data-widget="pivots"]')
    await expect(widget).toContainText('velas de confirmación')
    await widget.getByRole('button', { name: 'Avanzar 10' }).click()
    await expect(widget.locator('[data-pivot-news]')).toContainText('Vela')
    await checks(page, '[data-widget="pivots"]', mobile)
    expect(errors).toEqual([])
    expect(unmocked).toEqual([])
  })
}

for (const mobile of [false, true]) {
  test(`2.1: spread sobre una vela${mobile ? ' (375 px)' : ''}`, async ({ page }) => {
    if (mobile) await page.setViewportSize(MOBILE)
    const { unmocked, errors } = await openView(page, 'academia', 'dark', async (p) => {
      await p.route('**/api/v1/academy/lessons/*/doc', (r) => r.fulfill({ json: academyLessonDoc }))
    })
    const map = page.getByRole('navigation', { name: 'Mapa de niveles' })
    await map.getByRole('button', { name: /^2\.1/ }).click()
    const widget = page.locator('[data-widget="spread"]')
    await expect(widget.locator('[data-spread-band]')).toBeVisible()
    await expect(widget.getByText('0,23 R con un stop de 4 puntos')).toBeVisible()
    await checks(page, '[data-widget="spread"]', mobile)
    expect(errors).toEqual([])
    expect(unmocked).toEqual([])
  })
}

for (const mobile of [false, true]) {
  test(`2.3: orden al cierre, ejecución en la apertura siguiente${mobile ? ' (375 px)' : ''}`, async ({
    page,
  }) => {
    if (mobile) await page.setViewportSize(MOBILE)
    const { unmocked, errors } = await openView(page, 'academia', 'dark', async (p) => {
      await p.route('**/api/v1/academy/lessons/*/doc', (r) => r.fulfill({ json: academyLessonDoc }))
    })
    const map = page.getByRole('navigation', { name: 'Mapa de niveles' })
    await map.getByRole('button', { name: /^2\.3/ }).click()
    const widget = page.locator('[data-widget="news-fill"]')
    await widget.getByRole('button', { name: /Siguiente vela/ }).click()
    await widget.getByRole('button', { name: 'Vender al cierre' }).click()
    await expect(widget.locator('[data-news-fill]')).toContainText('Se ejecutó en la apertura')
    await checks(page, '[data-widget="news-fill"]', mobile)
    expect(errors).toEqual([])
    expect(unmocked).toEqual([])
  })
}

for (const mobile of [false, true]) {
  test(`4.3: tendencia de 1 h y dobles${mobile ? ' (375 px)' : ''}`, async ({ page }) => {
    if (mobile) await page.setViewportSize(MOBILE)
    const { unmocked, errors } = await openView(page, 'academia', 'dark', async (p) => {
      await p.route('**/api/v1/academy/lessons/*/doc', (r) => r.fulfill({ json: academyLessonDoc }))
    })
    const map = page.getByRole('navigation', { name: 'Mapa de niveles' })
    await map.getByRole('button', { name: /Tendencia y ruptura/ }).click()
    const widget = page.locator('[data-widget="trend"]')
    await expect(widget.locator('[data-band]').first()).toBeAttached()
    await expect(widget.locator('[data-trend-summary]')).toContainText('Dobles techos y suelos')
    await checks(page, '[data-widget="trend"]', mobile)
    expect(errors).toEqual([])
    expect(unmocked).toEqual([])
  })
}

for (const mobile of [false, true]) {
  test(`2.2: noches de financiación${mobile ? ' (375 px)' : ''}`, async ({ page }) => {
    if (mobile) await page.setViewportSize(MOBILE)
    const { unmocked, errors } = await openView(page, 'academia', 'dark', async (p) => {
      await p.route('**/api/v1/academy/lessons/*/doc', (r) => r.fulfill({ json: academyLessonDoc }))
      // `ticket_costs.v1` de ejemplo, solo para esta prueba: la cuenta de verdad es del motor
      await p.route('**/api/v1/paper/costs?*', (r) => {
        const q = new URL(r.request().url()).searchParams
        return r.fulfill({
          json: {
            instrument_id: q.get('instrument_id'),
            side: q.get('side'),
            size: q.get('size'),
            reference: q.get('price'),
            price_given: true,
            nights: Number(q.get('nights')),
            benchmark_pct: '3.94',
            admin_fee_pct: '3',
            spread_points: '0.9',
            slippage_points: '0.19',
            spread: '0.9',
            slippage: '0.38',
            commission: '0',
            funding_per_night: '1.1567',
            funding: '1.16',
            total: '2.44',
            total_points: '2.44',
            total_account: '2.44',
            as_of: `${q.get('at')}T23:59:59Z`,
          },
        })
      })
    })
    const map = page.getByRole('navigation', { name: 'Mapa de niveles' })
    await map.getByRole('button', { name: /Financiación nocturna/ }).click()
    const widget = page.locator('[data-widget="funding"]')
    await expect(widget.locator('[data-funding]')).toContainText('3,94 %')
    await checks(page, '[data-widget="funding"]', mobile)
    expect(errors).toEqual([])
    expect(unmocked).toEqual([])
  })
}

/** El catálogo de prueba con la lección 11.8 (#1089) en el nivel 11, sin tocar el compartido. */
const CATALOG_11_8 = {
  ...academyCatalog,
  levels: academyCatalog.levels.map((l) =>
    l.level === 11
      ? {
          ...l,
          lessons: [
            ...l.lessons,
            {
              id: '11.8',
              title: 'Fade de la desviación VWAP',
              objective:
                'Ordenar en cuatro pasos la idea de ir en contra de un precio muy alejado del VWAP.',
              doc: 'docs/academia/nivel-11-8-fade-desviacion-vwap.md',
              exam: { kind: 'quiz', ready: false, questions: [] },
              unlocks: [],
            },
          ],
        }
      : l,
  ),
}

for (const mobile of [false, true]) {
  test(`11.8: paso a paso del fade de la desviación VWAP${mobile ? ' (375 px)' : ''}`, async ({
    page,
  }) => {
    if (mobile) await page.setViewportSize(MOBILE)
    const { unmocked, errors } = await openView(page, 'academia', 'dark', async (p) => {
      await p.route('**/api/v1/academy/lessons/*/doc', (r) => r.fulfill({ json: academyLessonDoc }))
      await p.route('**/api/v1/academy/catalog', (r) => r.fulfill({ json: CATALOG_11_8 }))
    })
    const map = page.getByRole('navigation', { name: 'Mapa de niveles' })
    await map.getByRole('button', { name: /Fade de la desviación VWAP/ }).click()
    const widget = page.locator('[data-widget="vwap-fade"]')
    await widget.getByRole('button', { name: /Objetivo/ }).click()
    await expect(widget).toContainText('Objetivo: el VWAP')
    await widget.getByRole('button', { name: 'Anterior' }).click()
    await expect(widget.getByRole('link', { name: /Ir a la lección 11\.4/ })).toBeVisible()
    await checks(page, '[data-widget="vwap-fade"]', mobile)
    expect(errors).toEqual([])
    expect(unmocked).toEqual([])
  })
}
