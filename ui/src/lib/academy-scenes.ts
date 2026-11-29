/**
 * Animaciones paso a paso de la Academia (#887): los guiones de cada lección.
 *
 * **Son ilustraciones, no cálculos** (CLAUDE.md §1): las velas son los números redondos del ejemplo
 * de la lección (no cotizaciones) y cada paso dice a mano qué marcar. La UI no detecta pivotes,
 * patrones ni nada: dibuja lo que dice el guion. Lo que califica al alumno es el motor (examen de
 * preguntas o de replay). Si la definición del motor cambia (por ejemplo N de
 * `config/patterns.toml`), hay que revisar estos guiones junto con el texto de la lección.
 *
 * Los precios son `number` porque son posiciones en el dibujo, no dinero.
 */

/** Una vela del dibujo: apertura, máximo, mínimo y cierre (y volumen, si la escena lo muestra). */
export type SceneCandle = { o: number; h: number; l: number; c: number; v?: number }

/** El tono de una marca: candidata (en duda), confirmada, cancelada o un dibujo del alumno. */
export type Tone = 'candidate' | 'confirmed' | 'cancelled' | 'user' | 'info'

/** Una marca del paso. Las velas se cuentan desde 1, como en el texto de la lección. */
export type SceneMark =
  /** un aro alrededor de una vela */
  | { kind: 'ring'; bar: number; tone: Tone }
  /** una etiqueta arriba del máximo (`high`) o abajo del mínimo (`low`) de una vela */
  | { kind: 'tag'; bar: number; at: 'high' | 'low'; text: string; tone: Tone }
  /** una línea horizontal desde la vela `from` (o el borde) hasta `to` (o el borde derecho) */
  | { kind: 'hline'; price: number; from?: number; to?: number; text?: string; tone: Tone }
  /** una línea entre dos puntos (vela, precio) */
  | { kind: 'segment'; a: [number, number]; b: [number, number]; text?: string; tone: Tone }
  /** una zona entre dos velas y dos precios */
  | { kind: 'zone'; from: number; to: number; lo: number; hi: number; text?: string; tone: Tone }
  /** una llave bajo un grupo de velas («3 anteriores», «1 de 3») */
  | { kind: 'brace'; from: number; to: number; text: string; tone: Tone }
  /** el cursor del replay: la vela que acaba de cerrar */
  | { kind: 'cursor'; bar: number; text?: string }

export type SceneStep = {
  /** cuántas velas se ven (las primeras `show`) */
  show: number
  /** lo que dice el paso, en una o dos frases */
  caption: string
  marks: SceneMark[]
}

export type Scene = {
  id: string
  title: string
  candles: SceneCandle[]
  steps: SceneStep[]
}

// ---------------------------------------------------------------------------------------------
// 4.1 Pivote confirmado: los mismos números que el texto de la lección (N = 3).

const ALTO: SceneCandle[] = [
  { o: 6000, h: 6010, l: 5996, c: 6008 },
  { o: 6008, h: 6014, l: 6004, c: 6012 },
  { o: 6012, h: 6018, l: 6009, c: 6016 },
  { o: 6016, h: 6025, l: 6013, c: 6017 },
  { o: 6017, h: 6020, l: 6008, c: 6010 },
  { o: 6010, h: 6016, l: 6003, c: 6006 },
  { o: 6006, h: 6019, l: 6002, c: 6013 },
]

const BAJO: SceneCandle[] = [
  { o: 6000, h: 6003, l: 5990, c: 5992 },
  { o: 5992, h: 5995, l: 5985, c: 5987 },
  { o: 5987, h: 5990, l: 5982, c: 5984 },
  { o: 5984, h: 5988, l: 5975, c: 5983 },
  { o: 5983, h: 5991, l: 5980, c: 5989 },
  { o: 5989, h: 5994, l: 5983, c: 5985 },
  { o: 5985, h: 5990, l: 5979, c: 5988 },
  { o: 5988, h: 5996, l: 5986, c: 5994 },
  { o: 5994, h: 5999, l: 5990, c: 5997 },
]

const CAE: SceneCandle[] = [
  ...ALTO.slice(0, 4),
  { o: 6017, h: 6020, l: 6011, c: 6015 },
  { o: 6015, h: 6031, l: 6014, c: 6028 },
  { o: 6027, h: 6029, l: 6018, c: 6020 },
  { o: 6020, h: 6024, l: 6012, c: 6015 },
  { o: 6015, h: 6019, l: 6008, c: 6010 },
]

const PIVOTS: Scene[] = [
  {
    id: 'alto',
    title: 'Fijar un alto',
    candles: ALTO,
    steps: [
      {
        show: 3,
        caption:
          'Las velas llegan de a una y solo ves las que ya cerraron. En el replay pasa lo mismo: no hay futuro a la vista.',
        marks: [{ kind: 'cursor', bar: 3 }],
      },
      {
        show: 4,
        caption:
          'La vela 4 llega a 6.025, más arriba que las 3 anteriores (6.010, 6.014 y 6.018). Es candidata a alto, pero todavía no es un alto.',
        marks: [
          { kind: 'brace', from: 1, to: 3, text: '3 anteriores', tone: 'info' },
          { kind: 'ring', bar: 4, tone: 'candidate' },
          { kind: 'tag', bar: 4, at: 'high', text: '¿alto?', tone: 'candidate' },
          { kind: 'cursor', bar: 4 },
        ],
      },
      {
        show: 5,
        caption: 'Vela 5: máximo 6.020, más bajo que 6.025. Va 1 de las 3 velas de confirmación.',
        marks: [
          { kind: 'ring', bar: 4, tone: 'candidate' },
          { kind: 'tag', bar: 4, at: 'high', text: '¿alto?', tone: 'candidate' },
          { kind: 'brace', from: 5, to: 5, text: '1 de 3', tone: 'info' },
          { kind: 'cursor', bar: 5 },
        ],
      },
      {
        show: 6,
        caption:
          'Vela 6: máximo 6.016. Van 2 de 3. Si una de estas velas pasara 6.025, el candidato se caería.',
        marks: [
          { kind: 'ring', bar: 4, tone: 'candidate' },
          { kind: 'tag', bar: 4, at: 'high', text: '¿alto?', tone: 'candidate' },
          { kind: 'brace', from: 5, to: 6, text: '2 de 3', tone: 'info' },
          { kind: 'cursor', bar: 6 },
        ],
      },
      {
        show: 7,
        caption:
          'Vela 7: máximo 6.019. Son 3 de 3. Al cierre de la vela 7 el alto de la vela 4 queda confirmado: recién ahora existe para el motor.',
        marks: [
          { kind: 'ring', bar: 4, tone: 'confirmed' },
          { kind: 'tag', bar: 4, at: 'high', text: 'alto 6.025', tone: 'confirmed' },
          { kind: 'brace', from: 5, to: 7, text: '3 de 3: confirmado', tone: 'confirmed' },
          { kind: 'cursor', bar: 7, text: 'confirma' },
        ],
      },
      {
        show: 7,
        caption:
          'En el examen elegís «Pivote alto» y tocás la vela 4, la del máximo, no la 7. Hacelo con el cursor en la vela 7 o después: si marcás antes, el motor la cuenta como «adelantada».',
        marks: [
          { kind: 'ring', bar: 4, tone: 'user' },
          { kind: 'tag', bar: 4, at: 'high', text: 'tocá esta', tone: 'user' },
          { kind: 'hline', price: 6025, from: 4, text: '6.025', tone: 'confirmed' },
          { kind: 'cursor', bar: 7, text: 'cursor' },
        ],
      },
    ],
  },
  {
    id: 'bajo',
    title: 'Fijar un bajo',
    candles: BAJO,
    steps: [
      {
        show: 4,
        caption:
          'Es el espejo, con los mínimos. La vela 4 baja a 5.975, menos que las 3 anteriores (5.990, 5.985 y 5.982): candidata a bajo.',
        marks: [
          { kind: 'brace', from: 1, to: 3, text: '3 anteriores', tone: 'info' },
          { kind: 'ring', bar: 4, tone: 'candidate' },
          { kind: 'tag', bar: 4, at: 'low', text: '¿bajo?', tone: 'candidate' },
          { kind: 'cursor', bar: 4 },
        ],
      },
      {
        show: 6,
        caption: 'Velas 5 y 6: mínimos 5.980 y 5.983, los dos más altos que 5.975. Van 2 de 3.',
        marks: [
          { kind: 'ring', bar: 4, tone: 'candidate' },
          { kind: 'tag', bar: 4, at: 'low', text: '¿bajo?', tone: 'candidate' },
          { kind: 'brace', from: 5, to: 6, text: '2 de 3', tone: 'info' },
          { kind: 'cursor', bar: 6 },
        ],
      },
      {
        show: 7,
        caption:
          'Vela 7: mínimo 5.979, todavía arriba de 5.975. Al cierre de la 7, el bajo de la vela 4 queda confirmado.',
        marks: [
          { kind: 'ring', bar: 4, tone: 'confirmed' },
          { kind: 'tag', bar: 4, at: 'low', text: 'bajo 5.975', tone: 'confirmed' },
          { kind: 'brace', from: 5, to: 7, text: '3 de 3: confirmado', tone: 'confirmed' },
          { kind: 'cursor', bar: 7, text: 'confirma' },
        ],
      },
      {
        show: 9,
        caption:
          'La vela 7 (5.979) no es otro bajo: la vela 4, tres lugares antes, es más baja. Un pivote necesita ganarle a las 3 velas de cada lado.',
        marks: [
          { kind: 'ring', bar: 4, tone: 'confirmed' },
          { kind: 'tag', bar: 4, at: 'low', text: 'bajo 5.975', tone: 'confirmed' },
          { kind: 'ring', bar: 7, tone: 'cancelled' },
          { kind: 'tag', bar: 7, at: 'low', text: 'no', tone: 'cancelled' },
          { kind: 'hline', price: 5975, from: 4, text: '5.975', tone: 'confirmed' },
          { kind: 'cursor', bar: 9 },
        ],
      },
    ],
  },
  {
    id: 'cae',
    title: 'Un candidato que se cae',
    candles: CAE,
    steps: [
      {
        show: 5,
        caption:
          'Igual que antes: la vela 4 (6.025) es candidata y la 5 (6.020) es la primera de 3.',
        marks: [
          { kind: 'ring', bar: 4, tone: 'candidate' },
          { kind: 'tag', bar: 4, at: 'high', text: '¿alto?', tone: 'candidate' },
          { kind: 'brace', from: 5, to: 5, text: '1 de 3', tone: 'info' },
          { kind: 'cursor', bar: 5 },
        ],
      },
      {
        show: 6,
        caption:
          'La vela 6 sube a 6.031, más que 6.025. La vela 4 deja de ser candidata: por eso hay que esperar. Ahora la candidata es la 6.',
        marks: [
          { kind: 'ring', bar: 4, tone: 'cancelled' },
          { kind: 'tag', bar: 4, at: 'high', text: 'se cae', tone: 'cancelled' },
          { kind: 'ring', bar: 6, tone: 'candidate' },
          { kind: 'tag', bar: 6, at: 'high', text: '¿alto?', tone: 'candidate' },
          { kind: 'cursor', bar: 6 },
        ],
      },
      {
        show: 9,
        caption:
          'Velas 7, 8 y 9: 6.029, 6.024 y 6.019, todas más bajas. Al cierre de la 9 se confirma el alto de la vela 6. Quien marcó la 4 en la vela 5 se equivocó por apurarse.',
        marks: [
          { kind: 'ring', bar: 4, tone: 'cancelled' },
          { kind: 'ring', bar: 6, tone: 'confirmed' },
          { kind: 'tag', bar: 6, at: 'high', text: 'alto 6.031', tone: 'confirmed' },
          { kind: 'brace', from: 7, to: 9, text: '3 de 3: confirmado', tone: 'confirmed' },
          { kind: 'cursor', bar: 9, text: 'confirma' },
        ],
      },
    ],
  },
]

// ---------------------------------------------------------------------------------------------
// 3.5 Taller: las herramientas del gráfico. Doce velas de 15 m de ejemplo: un rango y una subida.

const TALLER: SceneCandle[] = [
  { o: 6000, h: 6008, l: 5996, c: 6005 },
  { o: 6005, h: 6010, l: 6001, c: 6003 },
  { o: 6003, h: 6006, l: 5995, c: 5998 },
  { o: 5998, h: 6004, l: 5994, c: 6002 },
  { o: 6002, h: 6009, l: 5999, c: 6007 },
  { o: 6007, h: 6011, l: 6003, c: 6004 },
  { o: 6004, h: 6007, l: 5995, c: 6001 },
  { o: 6001, h: 6012, l: 6000, c: 6010 },
  { o: 6010, h: 6018, l: 6008, c: 6016 },
  { o: 6016, h: 6024, l: 6014, c: 6022 },
  { o: 6022, h: 6027, l: 6017, c: 6019 },
  { o: 6019, h: 6030, l: 6018, c: 6028 },
]

const TOOLS: Scene[] = [
  {
    id: 'horizontal',
    title: 'Línea horizontal',
    candles: TALLER,
    steps: [
      {
        show: 12,
        caption:
          'Las velas 3, 4 y 7 frenaron cerca de 5.995. Para marcar ese precio elegís «Línea horizontal» (—) en la barra de dibujo.',
        marks: [
          { kind: 'tag', bar: 3, at: 'low', text: '5.995', tone: 'info' },
          { kind: 'tag', bar: 4, at: 'low', text: '5.994', tone: 'info' },
          { kind: 'tag', bar: 7, at: 'low', text: '5.995', tone: 'info' },
        ],
      },
      {
        show: 12,
        caption:
          'Un clic a la altura de 5.995 alcanza: la línea queda en ese precio de punta a punta y sigue a las velas al mover o acercar el gráfico.',
        marks: [{ kind: 'hline', price: 5995, text: '5.995', tone: 'user' }],
      },
      {
        show: 12,
        caption:
          'Para borrarla: elegí Navegar (la flecha), hacé clic sobre la línea y apretá Supr, o el botón «Borrar dibujo». Esc la deselecciona.',
        marks: [{ kind: 'hline', price: 5995, text: 'Supr', tone: 'cancelled' }],
      },
    ],
  },
  {
    id: 'tendencia',
    title: 'Línea de tendencia',
    candles: TALLER,
    steps: [
      {
        show: 12,
        caption:
          'Con «Línea de tendencia» (/) apretás en un punto y arrastrás hasta otro. Acá: del mínimo de la vela 4 (5.994)…',
        marks: [{ kind: 'tag', bar: 4, at: 'low', text: 'desde acá', tone: 'user' }],
      },
      {
        show: 12,
        caption:
          '…hasta el mínimo de la vela 11 (6.017), que es más alto. Al soltar queda la línea: muestra que los mínimos vienen subiendo, no adónde va el precio.',
        marks: [
          { kind: 'segment', a: [4, 5994], b: [11, 6017], text: 'mínimos más altos', tone: 'user' },
        ],
      },
    ],
  },
  {
    id: 'zona',
    title: 'Zona (rectángulo)',
    candles: TALLER,
    steps: [
      {
        show: 12,
        caption:
          'Entre las velas 1 y 8 el precio se movió entre 5.994 y 6.012: un rango. Con «Rectángulo» (▭) arrastrás de una esquina a la opuesta.',
        marks: [
          { kind: 'tag', bar: 8, at: 'high', text: '6.012', tone: 'info' },
          { kind: 'tag', bar: 4, at: 'low', text: '5.994', tone: 'info' },
        ],
      },
      {
        show: 12,
        caption:
          'Queda marcada la zona: un rango de precios durante un tiempo. La papelera de la barra borra todos los dibujos del instrumento.',
        marks: [{ kind: 'zone', from: 1, to: 8, lo: 5994, hi: 6012, text: 'rango', tone: 'user' }],
      },
    ],
  },
  {
    id: 'medir',
    title: 'Medir',
    candles: TALLER,
    steps: [
      {
        show: 12,
        caption:
          'Con la regla, o con Shift + arrastrar en modo Navegar, apretás en una vela y arrastrás hasta otra. Cada punto se pega al cierre de su vela.',
        marks: [
          { kind: 'tag', bar: 7, at: 'low', text: 'cierre 6.001', tone: 'user' },
          { kind: 'ring', bar: 7, tone: 'user' },
        ],
      },
      {
        show: 12,
        caption:
          'Al soltar, la etiqueta dice cuánto: +27 puntos (+0,45 %), 5 velas, 1 h 15 min en 15 m. Verde si sube, rojo si baja. Un clic o Esc la quita.',
        marks: [
          { kind: 'segment', a: [7, 6001], b: [12, 6028], text: '+27 · 5 velas', tone: 'user' },
          { kind: 'ring', bar: 7, tone: 'user' },
          { kind: 'ring', bar: 12, tone: 'user' },
        ],
      },
    ],
  },
  {
    id: 'timeframe',
    title: 'Cambiar de timeframe',
    candles: TALLER,
    steps: [
      {
        show: 12,
        caption: 'Estas 12 velas son de 15 m. Cuatro velas de 15 m cubren una hora.',
        marks: [
          { kind: 'brace', from: 1, to: 4, text: '1 h', tone: 'info' },
          { kind: 'brace', from: 5, to: 8, text: '1 h', tone: 'info' },
          { kind: 'brace', from: 9, to: 12, text: '1 h', tone: 'info' },
        ],
      },
      {
        show: 12,
        caption:
          'En 1 h, las velas 1 a 4 son una sola: abre en 6.000 (apertura de la 1), cierra en 6.002 (cierre de la 4), máximo 6.010 y mínimo 5.994 (los extremos de las cuatro).',
        marks: [
          {
            kind: 'zone',
            from: 1,
            to: 4,
            lo: 5994,
            hi: 6010,
            text: '1 vela de 1 h',
            tone: 'confirmed',
          },
        ],
      },
      {
        show: 12,
        caption:
          'Lo mismo con las otras dos horas. Los dibujos se guardan con hora y precio: si cambiás de 15 m a 1 h, tu línea sigue en el mismo lugar.',
        marks: [
          { kind: 'zone', from: 1, to: 4, lo: 5994, hi: 6010, tone: 'confirmed' },
          { kind: 'zone', from: 5, to: 8, lo: 5995, hi: 6012, tone: 'confirmed' },
          { kind: 'zone', from: 9, to: 12, lo: 6008, hi: 6030, tone: 'confirmed' },
          { kind: 'hline', price: 5995, text: '5.995', tone: 'user' },
        ],
      },
    ],
  },
]

/** Las animaciones de cada lección, por id de lección. Una lección sin entrada no muestra nada. */
export const LESSON_SCENES: Readonly<Record<string, readonly Scene[]>> = {
  '3.5': TOOLS,
  '4.1': PIVOTS,
}
