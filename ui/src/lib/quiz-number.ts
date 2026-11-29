/** Números escritos a mano en los exámenes de la Academia (#910). Solo lee texto: no corrige nada. */

/**
 * Un número escrito a mano como decimal del contrato, o null. Solo lee texto, con el formato de las
 * preguntas (#910): coma decimal y punto de miles opcional ("11.640" → "11640", "6.038,2" →
 * "6038.2", "-1,5" → "-1.5"). Sin coma, un punto seguido de grupos de 3 cifras es de miles
 * ("1.875" → "1875"), salvo con parte entera 0 ("0.225" → "0.225"); cualquier otro punto es decimal
 * ("1.17" → "1.17").
 */
export function numberAnswer(text: string): string | null {
  let t = text.trim().replace(/\s/g, '')
  const thousands = /^-?\d{1,3}(\.\d{3})+$/
  if (t.includes(',')) {
    const [int, dec, ...rest] = t.split(',')
    if (rest.length > 0 || !/^-?\d{1,3}(\.\d{3})*$|^-?\d+$/.test(int)) return null
    t = `${int.replace(/\./g, '')}.${dec}`
  } else if (thousands.test(t) && !/^-?0\./.test(t)) {
    t = t.replace(/\./g, '')
  }
  return /^-?\d{1,12}(\.\d{1,8})?$/.test(t) ? t : null
}

/** Cómo se leyó una respuesta con punto (para que se vea si el punto fue de miles o decimal). */
export function readAs(text: string | undefined): string | null {
  if (!text?.includes('.')) return null
  const v = numberAnswer(text)
  // sin agrupar: "11640" o "1,17", así se ve si el punto fue de miles o decimal
  return v === null ? null : v.replace('.', ',').replace('-', '−')
}
