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
  /** un perfil de volumen de costado: casilleros de precio con su volumen (dados, no calculados) */
  | { kind: 'profile'; bins: ProfileBin[] }
  /** una «burbuja»: un trade de `size` contratos en la vela `bar` al precio `price` (área ∝ tamaño) */
  | { kind: 'bubble'; bar: number; price: number; size: number; text?: string; tone: Tone }

/** Un casillero del perfil: de `lo` a `hi`, con `v` contratos y su tono. */
export type ProfileBin = { lo: number; hi: number; v: number; tone: Tone }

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

// ---------------------------------------------------------------------------------------------
// Patrones (#889): las definiciones del motor (config/patterns.toml, spec §5), con velas de ejemplo.

const SOPORTE: SceneCandle[] = [
  { o: 6030, h: 6034, l: 6018, c: 6020 },
  { o: 6020, h: 6024, l: 6008, c: 6010 },
  { o: 6010, h: 6013, l: 5998, c: 6001 },
  { o: 6001, h: 6006, l: 5990, c: 6004 },
  { o: 6004, h: 6016, l: 6002, c: 6014 },
  { o: 6014, h: 6022, l: 6010, c: 6019 },
  { o: 6019, h: 6025, l: 6012, c: 6015 },
  { o: 6015, h: 6018, l: 6004, c: 6006 },
  { o: 6006, h: 6010, l: 5999, c: 6002 },
  { o: 6002, h: 6005, l: 5996, c: 5999 },
  { o: 5999, h: 6007, l: 5994, c: 6005 },
  { o: 6005, h: 6014, l: 6003, c: 6012 },
  { o: 6012, h: 6020, l: 6008, c: 6017 },
  { o: 6017, h: 6021, l: 6009, c: 6011 },
  { o: 6011, h: 6014, l: 6004, c: 6007 },
  { o: 6007, h: 6010, l: 6001, c: 6003 },
  { o: 6003, h: 6009, l: 5998, c: 6006 },
  { o: 6006, h: 6015, l: 6004, c: 6013 },
  { o: 6013, h: 6019, l: 6008, c: 6010 },
  { o: 6010, h: 6013, l: 6003, c: 6005 },
  { o: 6005, h: 6012, l: 6000, c: 6010 },
  { o: 6010, h: 6020, l: 6008, c: 6018 },
]

const DOBLE_SUELO: SceneCandle[] = [
  { o: 6040, h: 6043, l: 6025, c: 6028 },
  { o: 6028, h: 6031, l: 6012, c: 6015 },
  { o: 6015, h: 6018, l: 6004, c: 6008 },
  { o: 6008, h: 6014, l: 6000, c: 6012 },
  { o: 6012, h: 6022, l: 6009, c: 6020 },
  { o: 6020, h: 6027, l: 6016, c: 6024 },
  { o: 6024, h: 6031, l: 6020, c: 6028 },
  { o: 6028, h: 6034, l: 6023, c: 6031 },
  { o: 6031, h: 6037, l: 6026, c: 6034 },
  { o: 6034, h: 6040, l: 6028, c: 6030 },
  { o: 6030, h: 6033, l: 6022, c: 6025 },
  { o: 6025, h: 6029, l: 6018, c: 6021 },
  { o: 6021, h: 6026, l: 6017, c: 6024 },
  { o: 6024, h: 6027, l: 6019, c: 6020 },
  { o: 6020, h: 6024, l: 6017, c: 6018 },
  { o: 6018, h: 6025, l: 6015, c: 6023 },
  { o: 6023, h: 6030, l: 6020, c: 6028 },
  { o: 6028, h: 6034, l: 6024, c: 6032 },
  { o: 6032, h: 6038, l: 6027, c: 6035 },
  { o: 6035, h: 6039, l: 6029, c: 6033 },
  { o: 6033, h: 6039, l: 6030, c: 6038 },
  { o: 6038, h: 6052, l: 6036, c: 6049 },
  { o: 6049, h: 6056, l: 6044, c: 6053 },
]

const BARRIDA: SceneCandle[] = [
  { o: 6010, h: 6013, l: 5998, c: 6000 },
  { o: 6000, h: 6003, l: 5990, c: 5993 },
  { o: 5993, h: 5996, l: 5984, c: 5987 },
  { o: 5987, h: 5992, l: 5980, c: 5990 },
  { o: 5990, h: 5999, l: 5986, c: 5997 },
  { o: 5997, h: 6004, l: 5993, c: 6001 },
  { o: 6001, h: 6005, l: 5995, c: 5998 },
  { o: 5998, h: 6001, l: 5990, c: 5993 },
  { o: 5993, h: 5996, l: 5986, c: 5989 },
  { o: 5989, h: 5990, l: 5976, c: 5985 },
  { o: 5985, h: 5994, l: 5983, c: 5992 },
]

const ROTO: SceneCandle[] = [
  { o: 6010, h: 6013, l: 5998, c: 6000 },
  { o: 6000, h: 6003, l: 5990, c: 5993 },
  { o: 5993, h: 5996, l: 5984, c: 5987 },
  { o: 5987, h: 5992, l: 5980, c: 5990 },
  { o: 5990, h: 5999, l: 5986, c: 5997 },
  { o: 5997, h: 6004, l: 5993, c: 6001 },
  { o: 6001, h: 6005, l: 5995, c: 5998 },
  { o: 5998, h: 6001, l: 5990, c: 5993 },
  { o: 5993, h: 5996, l: 5986, c: 5989 },
  { o: 5989, h: 5990, l: 5976, c: 5978 },
  { o: 5978, h: 5981, l: 5969, c: 5972 },
]

const RUPTURA: SceneCandle[] = [
  { o: 5990, h: 5994, l: 5986, c: 5992 },
  { o: 5992, h: 6006, l: 5990, c: 6004 },
  { o: 6004, h: 6018, l: 6002, c: 6016 },
  { o: 6016, h: 6030, l: 6012, c: 6022 },
  { o: 6022, h: 6025, l: 6010, c: 6013 },
  { o: 6013, h: 6018, l: 6006, c: 6015 },
  { o: 6015, h: 6021, l: 6011, c: 6019 },
  { o: 6019, h: 6026, l: 6016, c: 6024 },
  { o: 6024, h: 6029, l: 6020, c: 6026 },
  { o: 6026, h: 6040, l: 6024, c: 6034 },
  { o: 6034, h: 6038, l: 6028, c: 6031 },
]

const MARTILLO: SceneCandle[] = [
  { o: 6040, h: 6042, l: 6028, c: 6030 },
  { o: 6030, h: 6033, l: 6019, c: 6022 },
  { o: 6022, h: 6025, l: 6012, c: 6015 },
  { o: 6015, h: 6018, l: 6006, c: 6009 },
  { o: 6009, h: 6012, l: 6000, c: 6003 },
  { o: 6003, h: 6006, l: 5996, c: 6000 },
  { o: 6000, h: 6005, l: 5980, c: 6004 },
  { o: 6004, h: 6014, l: 6002, c: 6012 },
]

const ENVOLVENTE: SceneCandle[] = [
  { o: 6040, h: 6042, l: 6028, c: 6030 },
  { o: 6030, h: 6033, l: 6019, c: 6022 },
  { o: 6022, h: 6025, l: 6012, c: 6015 },
  { o: 6015, h: 6018, l: 6006, c: 6009 },
  { o: 6009, h: 6012, l: 6000, c: 6003 },
  { o: 6003, h: 6006, l: 5996, c: 6000 },
  { o: 6004, h: 6006, l: 5995, c: 5997 },
  { o: 5996, h: 6012, l: 5994, c: 6008 },
]

const SOPORTE_SCENES: Scene[] = [
  {
    id: 'soporte',
    title: 'Soporte con 3 toques',
    candles: SOPORTE,
    steps: [
      {
        show: 20,
        caption:
          'Tres pivotes bajos confirmados (N = 3): 5.990 en la vela 4, 5.994 en la 11 y 5.998 en la 17. El de la 17 se confirma al cierre de la 20.',
        marks: [
          { kind: 'tag', bar: 4, at: 'low', text: '5.990', tone: 'confirmed' },
          { kind: 'tag', bar: 11, at: 'low', text: '5.994', tone: 'confirmed' },
          { kind: 'tag', bar: 17, at: 'low', text: '5.998', tone: 'confirmed' },
          { kind: 'cursor', bar: 20 },
        ],
      },
      {
        show: 20,
        caption:
          'Promedio: 5.994. El 0,15 % de 5.994 son unos 9 puntos, y los tres están a 4 puntos o menos: es un soporte en 5.994, con 3 toques.',
        marks: [
          { kind: 'zone', from: 1, to: 20, lo: 5985, hi: 6003, text: '±0,15 %', tone: 'info' },
          { kind: 'hline', price: 5994, text: '5.994', tone: 'confirmed' },
          { kind: 'cursor', bar: 20 },
        ],
      },
      {
        show: 22,
        caption:
          'Vela 21: su mínimo (6.000) entra en la zona y cierra en 6.010, arriba del nivel. Para el motor eso es un rechazo. Describe lo que pasó; no asegura que siga subiendo.',
        marks: [
          { kind: 'hline', price: 5994, text: '5.994', tone: 'confirmed' },
          { kind: 'ring', bar: 21, tone: 'candidate' },
          { kind: 'tag', bar: 21, at: 'high', text: 'rechazo', tone: 'candidate' },
        ],
      },
      {
        show: 22,
        caption:
          'En el examen de niveles: elegí «Nivel» y tocá el gráfico a esa altura (o escribí el precio). Acierta si queda a 0,25 ATR o menos de un nivel del motor.',
        marks: [{ kind: 'hline', price: 5994, text: 'tu marca', tone: 'user' }],
      },
    ],
  },
]

const DOBLE_SUELO_SCENES: Scene[] = [
  {
    id: 'doble-suelo',
    title: 'Doble suelo',
    candles: DOBLE_SUELO,
    steps: [
      {
        show: 7,
        caption: 'S1: pivote bajo en 6.000 (vela 4), confirmado al cierre de la vela 7.',
        marks: [
          { kind: 'tag', bar: 4, at: 'low', text: 'S1 6.000', tone: 'confirmed' },
          { kind: 'cursor', bar: 7 },
        ],
      },
      {
        show: 19,
        caption:
          'S2: pivote bajo en 6.015 (vela 16), confirmado en la 19. Entre los dos hay 12 velas (vale de 10 a 60) y la diferencia es 15 ÷ 6.000 = 0,25 % (vale hasta 0,3 %).',
        marks: [
          { kind: 'tag', bar: 4, at: 'low', text: 'S1', tone: 'confirmed' },
          { kind: 'tag', bar: 16, at: 'low', text: 'S2 6.015', tone: 'confirmed' },
          { kind: 'brace', from: 5, to: 16, text: '12 velas', tone: 'info' },
          { kind: 'cursor', bar: 19 },
        ],
      },
      {
        show: 19,
        caption:
          'Neckline: el máximo más alto entre S1 y S2, 6.040 (vela 10). Altura: 6.040 − 6.000 = 40 puntos; con un ATR de 15 (supuesto) supera 1 ATR.',
        marks: [
          { kind: 'tag', bar: 4, at: 'low', text: 'S1', tone: 'confirmed' },
          { kind: 'tag', bar: 16, at: 'low', text: 'S2', tone: 'confirmed' },
          { kind: 'hline', price: 6040, from: 4, text: '6.040', tone: 'candidate' },
          { kind: 'cursor', bar: 19 },
        ],
      },
      {
        show: 23,
        caption:
          'Gatillo: la vela 22 cierra en 6.049, arriba del neckline, y la 21 había cerrado debajo (6.038). Pasó 3 velas después de confirmar S2 (vale hasta 20). Es una definición para medir, no una señal que funcione sola.',
        marks: [
          { kind: 'hline', price: 6040, from: 4, text: '6.040', tone: 'confirmed' },
          { kind: 'ring', bar: 22, tone: 'confirmed' },
          { kind: 'tag', bar: 22, at: 'high', text: 'gatillo', tone: 'confirmed' },
          { kind: 'cursor', bar: 22 },
        ],
      },
    ],
  },
]

const SWEEP_SCENES: Scene[] = [
  {
    id: 'barrida',
    title: 'Barrida (sweep)',
    candles: BARRIDA,
    steps: [
      {
        show: 9,
        caption:
          'La línea es el último pivote bajo de 1 h confirmado: 5.980. En el lenguaje ICT/SMC, debajo «hay liquidez»: órdenes de stop.',
        marks: [{ kind: 'hline', price: 5980, text: '5.980', tone: 'confirmed' }],
      },
      {
        show: 10,
        caption:
          'La vela 10 pincha hasta 5.976, debajo del pivote, y cierra en 5.985, arriba. Mínimo < 5.980 y cierre > 5.980: es una barrida.',
        marks: [
          { kind: 'hline', price: 5980, text: '5.980', tone: 'confirmed' },
          { kind: 'ring', bar: 10, tone: 'confirmed' },
          { kind: 'tag', bar: 10, at: 'low', text: 'sweep', tone: 'confirmed' },
        ],
      },
      {
        show: 11,
        caption:
          'Una barrida dice que el precio pinchó y volvió; no dice que vaya a subir. Sobre ICT/SMC no encontramos estudios revisados a favor.',
        marks: [
          { kind: 'hline', price: 5980, text: '5.980', tone: 'confirmed' },
          { kind: 'ring', bar: 10, tone: 'confirmed' },
        ],
      },
    ],
  },
  {
    id: 'roto',
    title: 'Roto, no barrido',
    candles: ROTO,
    steps: [
      {
        show: 10,
        caption:
          'Mismo pivote en 5.980. La vela 10 baja a 5.976 pero cierra en 5.978, debajo: no es barrida. Para el mapa de liquidez el nivel quedó roto.',
        marks: [
          { kind: 'hline', price: 5980, text: '5.980', tone: 'cancelled' },
          { kind: 'ring', bar: 10, tone: 'cancelled' },
          { kind: 'tag', bar: 10, at: 'low', text: 'roto', tone: 'cancelled' },
        ],
      },
    ],
  },
  {
    id: 'bos',
    title: 'Ruptura (BOS / CHoCH)',
    candles: RUPTURA,
    steps: [
      {
        show: 7,
        caption: 'Pivote alto de 15 m en 6.030 (vela 4), confirmado al cierre de la vela 7.',
        marks: [
          { kind: 'hline', price: 6030, from: 4, text: '6.030', tone: 'confirmed' },
          { kind: 'cursor', bar: 7 },
        ],
      },
      {
        show: 10,
        caption:
          'La vela 10 cierra en 6.034, arriba de 6.030, y la 9 había cerrado debajo (6.026): ruptura alcista. Si la tendencia de 1 h es alcista es un BOS; si es bajista, un CHoCH; si es neutral, ninguna.',
        marks: [
          { kind: 'hline', price: 6030, from: 4, text: '6.030', tone: 'confirmed' },
          { kind: 'ring', bar: 10, tone: 'confirmed' },
          { kind: 'tag', bar: 10, at: 'high', text: 'ruptura', tone: 'confirmed' },
          { kind: 'cursor', bar: 10 },
        ],
      },
      {
        show: 11,
        caption:
          'Cada pivote se rompe una sola vez: si el precio vuelve abajo y cruza de nuevo, no es otra ruptura.',
        marks: [{ kind: 'hline', price: 6030, from: 4, to: 10, text: '6.030', tone: 'cancelled' }],
      },
    ],
  },
]

const VELAS_SCENES: Scene[] = [
  {
    id: 'martillo',
    title: 'Martillo',
    candles: MARTILLO,
    steps: [
      {
        show: 6,
        caption:
          'Regla 1, venía cayendo: el cierre de la vela anterior (6.000, vela 6) es menor que el de 5 velas antes (6.030, vela 1).',
        marks: [
          { kind: 'tag', bar: 1, at: 'high', text: '6.030', tone: 'info' },
          { kind: 'tag', bar: 6, at: 'low', text: '6.000', tone: 'info' },
          { kind: 'cursor', bar: 6 },
        ],
      },
      {
        show: 7,
        caption:
          'Vela 7 cerrada: O 6.000, H 6.005, L 5.980, C 6.004. Cuerpo 4, rango 25, mecha inferior 20 (≥ 2 × 4) y superior 1 (≤ 0,3 × 25).',
        marks: [
          { kind: 'ring', bar: 7, tone: 'candidate' },
          { kind: 'tag', bar: 7, at: 'low', text: 'mecha 20', tone: 'candidate' },
          { kind: 'cursor', bar: 7 },
        ],
      },
      {
        show: 7,
        caption:
          'Cuerpo 4 ≥ 0,05 × 25 y, con un ATR de 20, rango 25 ≥ 0,5 × 20. Cumple las 5 reglas: martillo. Es una forma medible, no una predicción.',
        marks: [
          { kind: 'ring', bar: 7, tone: 'confirmed' },
          { kind: 'tag', bar: 7, at: 'low', text: 'martillo', tone: 'confirmed' },
          { kind: 'cursor', bar: 7 },
        ],
      },
    ],
  },
  {
    id: 'envolvente',
    title: 'Envolvente alcista',
    candles: ENVOLVENTE,
    steps: [
      {
        show: 7,
        caption: 'Vela 7 bajista: abre 6.004 y cierra 5.997 (cuerpo 7).',
        marks: [
          { kind: 'ring', bar: 7, tone: 'info' },
          { kind: 'cursor', bar: 7 },
        ],
      },
      {
        show: 8,
        caption:
          'Vela 8 alcista: abre 5.996 (≤ 5.997) y cierra 6.008 (≥ 6.004), con cuerpo 12, más grande que 7. Su cuerpo envuelve al anterior: envolvente alcista.',
        marks: [
          { kind: 'ring', bar: 7, tone: 'info' },
          { kind: 'ring', bar: 8, tone: 'confirmed' },
          { kind: 'tag', bar: 8, at: 'high', text: 'envolvente', tone: 'confirmed' },
          { kind: 'cursor', bar: 8 },
        ],
      },
    ],
  },
]

// ---------------------------------------------------------------------------------------------
// 11.4 Absorción (#890): velas de futuros con volumen (contratos) de ejemplo. El motor todavía no
// detecta absorciones: la definición es la propuesta provisoria de la lección.

const ABSORCION: SceneCandle[] = [
  { o: 6040, h: 6044, l: 6030, c: 6032, v: 950 },
  { o: 6032, h: 6036, l: 6020, c: 6023, v: 1050 },
  { o: 6023, h: 6027, l: 6012, c: 6015, v: 1000 },
  { o: 6015, h: 6019, l: 6004, c: 6007, v: 980 },
  { o: 6007, h: 6012, l: 5998, c: 6001, v: 1100 },
  { o: 6001, h: 6005, l: 5991, c: 5994, v: 1020 },
  { o: 5994, h: 5999, l: 5986, c: 5989, v: 990 },
  { o: 5989, h: 5993, l: 5981, c: 5984, v: 1000 },
  { o: 5984, h: 5988, l: 5981, c: 5983, v: 1080 },
  { o: 5983, h: 5985, l: 5980, c: 5984, v: 3200 },
  { o: 5984, h: 5996, l: 5983, c: 5994, v: 1300 },
  { o: 5994, h: 6003, l: 5990, c: 6000, v: 1100 },
]

const DESPLAZAMIENTO: SceneCandle[] = [
  ...ABSORCION.slice(0, 9),
  { o: 5983, h: 5985, l: 5952, c: 5955, v: 3600 },
  { o: 5955, h: 5960, l: 5946, c: 5950, v: 1500 },
  { o: 5950, h: 5958, l: 5944, c: 5954, v: 1200 },
]

// 11.4 Absorción con trades grandes (#967): DATOS SINTÉTICOS, inventados para ilustrar el criterio
// de la lección (N trades ≥ X contratos al mismo precio ± 1 tick en 60 s, desplazamiento ≤ 1 tick y
// confirmación). No tenemos trades uno por uno: ni el motor ni la app pueden detectar esto hoy.
// Velas de 1 minuto de un futuro con tick de 0,25.

const BURBUJAS: SceneCandle[] = [
  { o: 4997, h: 4998, l: 4996.75, c: 4997.75 },
  { o: 4997.75, h: 4998.75, l: 4997.5, c: 4998.5 },
  { o: 4998.5, h: 4999.5, l: 4998.25, c: 4999.25 },
  { o: 4999.25, h: 4999.75, l: 4999, c: 4999.5 },
  { o: 4999.5, h: 5000, l: 4999.25, c: 4999.75 },
  { o: 4999.75, h: 5000, l: 4999.5, c: 4999.75 },
  { o: 4999.75, h: 5000, l: 4999.25, c: 4999.5 },
  { o: 4999.5, h: 4999.5, l: 4998.5, c: 4998.75 },
  { o: 4998.75, h: 4998.75, l: 4997.75, c: 4997.75 },
  { o: 4997.75, h: 4998, l: 4997.25, c: 4997.5 },
]

const EMPUJE: SceneCandle[] = [
  ...BURBUJAS.slice(0, 4),
  { o: 4999.5, h: 5001.5, l: 4999.25, c: 5001.25 },
  { o: 5001.25, h: 5002, l: 5000.75, c: 5001.75 },
]

const BURBUJA_SCENES: Scene[] = [
  {
    id: 'burbujas',
    title: 'Trades grandes que no mueven el precio (sintético)',
    candles: BURBUJAS,
    steps: [
      {
        show: 4,
        caption:
          'DATOS SINTÉTICOS. Velas de 1 minuto de un futuro (tick 0,25). Cada burbuja sería un trade de una sola vez; el tamaño del círculo, los contratos.',
        marks: [
          { kind: 'bubble', bar: 3, price: 4999, size: 20, tone: 'info' },
          { kind: 'bubble', bar: 4, price: 4999.5, size: 15, tone: 'info' },
        ],
      },
      {
        show: 7,
        caption:
          'En menos de 60 segundos, tres compras agresoras de 85, 97 y 112 contratos (≥ 50) pegan en 5.000,00. Lo normal sería que tanto tamaño empuje el precio.',
        marks: [
          { kind: 'hline', price: 5000, text: '5.000,00', tone: 'candidate' },
          { kind: 'bubble', bar: 5, price: 5000, size: 85, text: '85', tone: 'candidate' },
          { kind: 'bubble', bar: 6, price: 5000, size: 97, text: '97', tone: 'candidate' },
          { kind: 'bubble', bar: 7, price: 5000, size: 112, text: '112', tone: 'candidate' },
        ],
      },
      {
        show: 7,
        caption:
          'Pero el precio no pasó de 5.000,00: 0 ticks de avance (≤ 1). Alguien con órdenes límite de venta pudo estar absorbiendo. Todavía es solo una candidata: falta la confirmación.',
        marks: [
          { kind: 'hline', price: 5000, text: '0 ticks', tone: 'candidate' },
          { kind: 'bubble', bar: 5, price: 5000, size: 85, tone: 'candidate' },
          { kind: 'bubble', bar: 6, price: 5000, size: 97, tone: 'candidate' },
          { kind: 'bubble', bar: 7, price: 5000, size: 112, tone: 'candidate' },
          { kind: 'cursor', bar: 7 },
        ],
      },
      {
        show: 9,
        caption:
          'Confirmación: antes de 5 minutos el precio baja 8 ticks (2 puntos) hasta 4.998,00 sin operar arriba de 5.000,25. Recién acá, al cierre de la vela 9, se cumple el criterio completo.',
        marks: [
          { kind: 'hline', price: 5000, text: '5.000,00', tone: 'confirmed' },
          { kind: 'hline', price: 4998, from: 7, text: '−8 ticks', tone: 'confirmed' },
          { kind: 'bubble', bar: 5, price: 5000, size: 85, tone: 'confirmed' },
          { kind: 'bubble', bar: 6, price: 5000, size: 97, tone: 'confirmed' },
          { kind: 'bubble', bar: 7, price: 5000, size: 112, tone: 'confirmed' },
          { kind: 'cursor', bar: 9, text: 'confirma' },
        ],
      },
      {
        show: 10,
        caption:
          'La burbuja que importa no es la más grande, sino la grande que no movió el precio. Igual: es una lectura posible, no probada, y en esta app no hay trades uno por uno para buscarla.',
        marks: [{ kind: 'hline', price: 5000, text: '5.000,00', tone: 'info' }],
      },
    ],
  },
  {
    id: 'empuje',
    title: 'Un trade grande que sí mueve el precio (sintético)',
    candles: EMPUJE,
    steps: [
      {
        show: 5,
        caption:
          'DATOS SINTÉTICOS. Una compra de 110 contratos en 4.999,75 y el precio sube 7 ticks en la misma vela: el tamaño movió el precio, como es lo normal.',
        marks: [
          { kind: 'bubble', bar: 5, price: 4999.75, size: 110, text: '110', tone: 'info' },
          { kind: 'tag', bar: 5, at: 'high', text: '+7 ticks', tone: 'info' },
        ],
      },
      {
        show: 6,
        caption:
          'Eso no es absorción: hubo avance (más de 1 tick). Mucho tamaño con avance es empuje, no un vendedor que aguanta.',
        marks: [
          { kind: 'bubble', bar: 5, price: 4999.75, size: 110, tone: 'cancelled' },
          { kind: 'tag', bar: 5, at: 'low', text: 'no es absorción', tone: 'cancelled' },
        ],
      },
    ],
  },
]

const ABSORCION_SCENES: Scene[] = [
  {
    id: 'absorcion',
    title: 'Absorción en un soporte',
    candles: ABSORCION,
    steps: [
      {
        show: 9,
        caption:
          'El precio baja hacia un soporte del motor en 5.980. Abajo, el volumen de los futuros: unos 1.000 contratos por vela.',
        marks: [{ kind: 'hline', price: 5980, text: '5.980', tone: 'confirmed' }],
      },
      {
        show: 10,
        caption:
          'Vela 10: 3.200 contratos, más de 3 veces la mediana. Condición 1: mucho volumen (volumen relativo ≥ 2).',
        marks: [
          { kind: 'hline', price: 5980, text: '5.980', tone: 'confirmed' },
          { kind: 'tag', bar: 10, at: 'high', text: 'vol 3.200', tone: 'candidate' },
          { kind: 'cursor', bar: 10 },
        ],
      },
      {
        show: 10,
        caption:
          'Pero el rango es de 5 puntos (5.980 a 5.985); con un ATR de 14, 0,36 ATR. Condición 2: poco avance. Y toca el soporte: condición 3.',
        marks: [
          { kind: 'hline', price: 5980, text: '5.980', tone: 'confirmed' },
          { kind: 'ring', bar: 10, tone: 'candidate' },
          { kind: 'tag', bar: 10, at: 'high', text: 'rango 5', tone: 'candidate' },
          { kind: 'cursor', bar: 10 },
        ],
      },
      {
        show: 10,
        caption:
          'Mucho esfuerzo, poco resultado: absorción, con la definición de la lección. Una lectura posible: compras límite aguantaron las ventas. No la única.',
        marks: [
          { kind: 'hline', price: 5980, text: '5.980', tone: 'confirmed' },
          { kind: 'ring', bar: 10, tone: 'confirmed' },
          { kind: 'tag', bar: 10, at: 'low', text: 'absorción', tone: 'confirmed' },
          { kind: 'cursor', bar: 10 },
        ],
      },
      {
        show: 12,
        caption:
          'Acá el precio después subió, pero podría no haberlo hecho: la absorción describe una vela, no anticipa la siguiente. No está probada como señal.',
        marks: [
          { kind: 'hline', price: 5980, text: '5.980', tone: 'confirmed' },
          { kind: 'ring', bar: 10, tone: 'confirmed' },
        ],
      },
    ],
  },
  {
    id: 'desplazamiento',
    title: 'Mucho volumen con avance',
    candles: DESPLAZAMIENTO,
    steps: [
      {
        show: 10,
        caption:
          'Mismo soporte, mismo volumen alto (3.600). Pero la vela 10 recorre 33 puntos y cierra abajo, lejos del nivel: mucho avance.',
        marks: [
          { kind: 'hline', price: 5980, text: '5.980', tone: 'cancelled' },
          { kind: 'tag', bar: 10, at: 'high', text: 'vol 3.600', tone: 'info' },
          { kind: 'cursor', bar: 10 },
        ],
      },
      {
        show: 12,
        caption:
          'Eso no es absorción: el volumen sí movió el precio. Se parece más a una vela de desplazamiento (lección 11.1), y el soporte quedó roto.',
        marks: [
          { kind: 'hline', price: 5980, text: 'roto', tone: 'cancelled' },
          { kind: 'ring', bar: 10, tone: 'cancelled' },
          { kind: 'tag', bar: 10, at: 'low', text: 'no es absorción', tone: 'cancelled' },
        ],
      },
    ],
  },
]

// ---------------------------------------------------------------------------------------------
// 11.2 Perfil de volumen (#891): casilleros de 4 puntos con volúmenes de ejemplo (10.000 contratos
// en total). El área de valor sale a mano con la regla de la lección (empezar en el POC y sumar el
// vecino con más volumen hasta el 70 %); el cálculo real lo hace el motor en cfds_liquidity::profile.

const SESION: SceneCandle[] = [
  { o: 20010, h: 20018, l: 20002, c: 20016 },
  { o: 20016, h: 20024, l: 20012, c: 20020 },
  { o: 20020, h: 20030, l: 20017, c: 20026 },
  { o: 20026, h: 20040, l: 20022, c: 20033 },
  { o: 20033, h: 20035, l: 20019, c: 20021 },
  { o: 20021, h: 20025, l: 20013, c: 20017 },
  { o: 20017, h: 20022, l: 20008, c: 20012 },
  { o: 20012, h: 20019, l: 20000, c: 20018 },
  { o: 20018, h: 20026, l: 20015, c: 20023 },
  { o: 20023, h: 20027, l: 20016, c: 20019 },
]

const REPARTO: SceneCandle[] = [{ o: 20001, h: 20008, l: 20000, c: 20007 }]

const PERFIL_SCENES: Scene[] = [
  {
    id: 'reparto',
    title: 'Repartir una barra',
    candles: REPARTO,
    steps: [
      {
        show: 1,
        caption:
          'Una barra de 1 minuto del futuro: mínimo 20.000, máximo 20.008 y 800 contratos. No se sabe a qué precio se operó cada uno.',
        marks: [{ kind: 'tag', bar: 1, at: 'high', text: '800 contratos', tone: 'info' }],
      },
      {
        show: 1,
        caption:
          'El motor reparte el volumen en partes iguales a lo largo del rango. Con casilleros de 4 puntos: 400 en 20.000–20.004 y 400 en 20.004–20.008. Es una aproximación.',
        marks: [
          { kind: 'zone', from: 1, to: 1, lo: 20000, hi: 20004, text: '400', tone: 'candidate' },
          { kind: 'zone', from: 1, to: 1, lo: 20004, hi: 20008, text: '400', tone: 'candidate' },
        ],
      },
    ],
  },
  {
    id: 'sesion',
    title: 'POC y área de valor',
    candles: SESION,
    steps: [
      {
        show: 10,
        caption:
          'Sumando las barras de toda la sesión, cada casillero de 4 puntos junta su volumen. El perfil se dibuja de costado: una barra por precio (10.000 contratos en total).',
        marks: [
          {
            kind: 'profile',
            bins: [
              { lo: 20000, hi: 20004, v: 300, tone: 'info' },
              { lo: 20004, hi: 20008, v: 600, tone: 'info' },
              { lo: 20008, hi: 20012, v: 900, tone: 'info' },
              { lo: 20012, hi: 20016, v: 1500, tone: 'info' },
              { lo: 20016, hi: 20020, v: 2200, tone: 'info' },
              { lo: 20020, hi: 20024, v: 1800, tone: 'info' },
              { lo: 20024, hi: 20028, v: 1200, tone: 'info' },
              { lo: 20028, hi: 20032, v: 800, tone: 'info' },
              { lo: 20032, hi: 20036, v: 500, tone: 'info' },
              { lo: 20036, hi: 20040, v: 200, tone: 'info' },
            ],
          },
        ],
      },
      {
        show: 10,
        caption: 'El casillero con más volumen es el POC: 20.016–20.020, con 2.200 contratos.',
        marks: [
          {
            kind: 'profile',
            bins: [
              { lo: 20000, hi: 20004, v: 300, tone: 'info' },
              { lo: 20004, hi: 20008, v: 600, tone: 'info' },
              { lo: 20008, hi: 20012, v: 900, tone: 'info' },
              { lo: 20012, hi: 20016, v: 1500, tone: 'info' },
              { lo: 20016, hi: 20020, v: 2200, tone: 'confirmed' },
              { lo: 20020, hi: 20024, v: 1800, tone: 'info' },
              { lo: 20024, hi: 20028, v: 1200, tone: 'info' },
              { lo: 20028, hi: 20032, v: 800, tone: 'info' },
              { lo: 20032, hi: 20036, v: 500, tone: 'info' },
              { lo: 20036, hi: 20040, v: 200, tone: 'info' },
            ],
          },
          { kind: 'hline', price: 20018, text: 'POC', tone: 'confirmed' },
        ],
      },
      {
        show: 10,
        caption:
          'Área de valor: desde el POC se suma el vecino con más volumen. Arriba hay 1.800 y abajo 1.500: entra el de arriba (4.000). Después 1.500 contra 1.200: entra el de abajo (5.500).',
        marks: [
          {
            kind: 'profile',
            bins: [
              { lo: 20000, hi: 20004, v: 300, tone: 'info' },
              { lo: 20004, hi: 20008, v: 600, tone: 'info' },
              { lo: 20008, hi: 20012, v: 900, tone: 'info' },
              { lo: 20012, hi: 20016, v: 1500, tone: 'candidate' },
              { lo: 20016, hi: 20020, v: 2200, tone: 'confirmed' },
              { lo: 20020, hi: 20024, v: 1800, tone: 'candidate' },
              { lo: 20024, hi: 20028, v: 1200, tone: 'info' },
              { lo: 20028, hi: 20032, v: 800, tone: 'info' },
              { lo: 20032, hi: 20036, v: 500, tone: 'info' },
              { lo: 20036, hi: 20040, v: 200, tone: 'info' },
            ],
          },
        ],
      },
      {
        show: 10,
        caption:
          'Sigue: 1.200 arriba (6.700) y después 900 abajo (7.600). Ya pasó el 70 % de 10.000: el área de valor va de 20.008 (VAL) a 20.028 (VAH).',
        marks: [
          {
            kind: 'profile',
            bins: [
              { lo: 20000, hi: 20004, v: 300, tone: 'info' },
              { lo: 20004, hi: 20008, v: 600, tone: 'info' },
              { lo: 20008, hi: 20012, v: 900, tone: 'candidate' },
              { lo: 20012, hi: 20016, v: 1500, tone: 'candidate' },
              { lo: 20016, hi: 20020, v: 2200, tone: 'confirmed' },
              { lo: 20020, hi: 20024, v: 1800, tone: 'candidate' },
              { lo: 20024, hi: 20028, v: 1200, tone: 'candidate' },
              { lo: 20028, hi: 20032, v: 800, tone: 'info' },
              { lo: 20032, hi: 20036, v: 500, tone: 'info' },
              { lo: 20036, hi: 20040, v: 200, tone: 'info' },
            ],
          },
          { kind: 'hline', price: 20028, text: 'VAH', tone: 'candidate' },
          { kind: 'hline', price: 20018, text: 'POC', tone: 'confirmed' },
          { kind: 'hline', price: 20008, text: 'VAL', tone: 'candidate' },
        ],
      },
      {
        show: 10,
        caption:
          'Es una descripción de dónde se operó, no un pronóstico. El CFD de IG no tiene volumen: el perfil sale de los futuros. La única regla con perfil que probamos (H4.3) no pasó.',
        marks: [
          { kind: 'hline', price: 20028, text: 'VAH', tone: 'candidate' },
          { kind: 'hline', price: 20018, text: 'POC', tone: 'confirmed' },
          { kind: 'hline', price: 20008, text: 'VAL', tone: 'candidate' },
        ],
      },
    ],
  },
]

// ---------------------------------------------------------------------------------------------
// 11.6 Delta estimado y divergencia (#967): velas y volúmenes de ejemplo. El delta estimado es el
// del motor (cfds_liquidity::session_flow: V × (2C − H − L) ÷ (H − L)), puesto a mano en cada
// paso con los números del texto; la divergencia usa pivotes confirmados con N = 3.

const DELTA_VELA: SceneCandle[] = [
  { o: 6008, h: 6010, l: 6000, c: 6002.5, v: 1000 },
  { o: 6008, h: 6010, l: 6000, c: 6002.5, v: 1000 },
]

const DIVERGENCIA: SceneCandle[] = [
  { o: 1792, h: 1802, l: 1792, c: 1802, v: 2000 },
  { o: 1802, h: 1804, l: 1801, c: 1803, v: 1000 },
  { o: 1803, h: 1806, l: 1802, c: 1805, v: 1000 },
  { o: 1805, h: 1810, l: 1804, c: 1809, v: 1500 },
  { o: 1809, h: 1809, l: 1803, c: 1803, v: 1000 },
  { o: 1803, h: 1804, l: 1800, c: 1800, v: 1500 },
  { o: 1800, h: 1805, l: 1799, c: 1804, v: 400 },
  { o: 1804, h: 1812, l: 1803, c: 1803, v: 2000 },
  { o: 1803, h: 1804, l: 1798, c: 1798, v: 800 },
  { o: 1798, h: 1800, l: 1795, c: 1796, v: 800 },
  { o: 1796, h: 1799, l: 1794, c: 1795, v: 800 },
]

const DELTA_SCENES: Scene[] = [
  {
    id: 'estimado',
    title: 'Estimar el delta de una vela',
    candles: DELTA_VELA,
    steps: [
      {
        show: 1,
        caption:
          'Una vela de futuros: máximo 6.010, mínimo 6.000, cierre 6.002,5 y 1.000 contratos. No sabemos quién agredió en cada operación.',
        marks: [{ kind: 'tag', bar: 1, at: 'high', text: 'V 1.000', tone: 'info' }],
      },
      {
        show: 1,
        caption:
          'El motor reparte el volumen según dónde cerró: 1.000 × (2 × 6.002,5 − 6.010 − 6.000) ÷ 10 = −500. Cerró en el cuarto de abajo: «más vendedor».',
        marks: [
          { kind: 'hline', price: 6002.5, from: 1, to: 1, text: 'cierre', tone: 'candidate' },
          { kind: 'tag', bar: 1, at: 'low', text: 'δ est. −500', tone: 'candidate' },
        ],
      },
      {
        show: 2,
        caption:
          'Otra vela con la misma apertura, máximo, mínimo, cierre y volumen da el mismo −500. Pero en una pudieron dominar los vendedores agresores y en la otra los compradores: con velas no se distingue.',
        marks: [
          { kind: 'tag', bar: 1, at: 'low', text: 'δ est. −500', tone: 'candidate' },
          { kind: 'tag', bar: 2, at: 'low', text: 'δ est. −500', tone: 'candidate' },
          { kind: 'tag', bar: 2, at: 'high', text: '¿real?', tone: 'cancelled' },
        ],
      },
      {
        show: 2,
        caption:
          'El estimado va de −1.000 a +1.000 y el real también: en el peor caso se equivoca en 2.000 contratos. Por eso se rotula «estimado» y no es delta.',
        marks: [{ kind: 'brace', from: 1, to: 2, text: 'mismo OHLCV', tone: 'info' }],
      },
    ],
  },
  {
    id: 'divergencia',
    title: 'Divergencia bajista, con pivotes confirmados',
    candles: DIVERGENCIA,
    steps: [
      {
        show: 7,
        caption:
          'El precio sube. La vela 4 hace un máximo de 1.810 y tiene 3 velas más bajas a cada lado: es un pivote alto, confirmado al cierre de la vela 7. Acumulado del delta estimado en la vela 4 (desde la primera vela): +3.833.',
        marks: [
          { kind: 'ring', bar: 4, tone: 'confirmed' },
          { kind: 'tag', bar: 4, at: 'high', text: 'acum. +3.833', tone: 'confirmed' },
          { kind: 'cursor', bar: 7, text: 'confirma' },
        ],
      },
      {
        show: 8,
        caption:
          'La vela 8 llega a 1.812, más arriba que 1.810. Pero todavía no es un pivote: faltan 3 velas para saberlo. Marcar la divergencia acá sería mirar el futuro.',
        marks: [
          { kind: 'ring', bar: 4, tone: 'confirmed' },
          { kind: 'ring', bar: 8, tone: 'candidate' },
          { kind: 'tag', bar: 8, at: 'high', text: '¿pivote?', tone: 'candidate' },
          { kind: 'cursor', bar: 8 },
        ],
      },
      {
        show: 11,
        caption:
          'Cierran 3 velas más bajas: el pivote de la vela 8 se confirma en la 11. Máximo más alto (1.812 > 1.810) con el acumulado más bajo (−400 < +3.833): divergencia bajista, marcada en la vela 11.',
        marks: [
          { kind: 'segment', a: [4, 1810], b: [8, 1812], text: 'precio ↑', tone: 'info' },
          { kind: 'tag', bar: 4, at: 'high', text: 'acum. +3.833', tone: 'confirmed' },
          { kind: 'tag', bar: 8, at: 'high', text: 'acum. −400', tone: 'confirmed' },
          { kind: 'cursor', bar: 11, text: 'divergencia' },
        ],
      },
      {
        show: 11,
        caption:
          'Acá el precio después bajó, pero eso es este ejemplo. La divergencia describe lo que pasó; no está probada como señal en esta app.',
        marks: [{ kind: 'cursor', bar: 11, text: 'divergencia' }],
      },
    ],
  },
]

// ---------------------------------------------------------------------------------------------
// 11.7 Nivel = dónde, flujo = qué (#967): velas y volúmenes de ejemplo (los mismos números del texto
// y del test del motor). Toque con tolerancia 0,1 ATR y agotamiento de 3 velas, puestos a mano.

const NIVEL_FLUJO: SceneCandle[] = [
  { o: 1803, h: 1804, l: 1800, c: 1800.5, v: 900 },
  { o: 1800, h: 1800, l: 1795, c: 1795.5, v: 1000 },
  { o: 1795, h: 1797, l: 1792, c: 1793.25, v: 1000 },
  { o: 1795.5, h: 1799, l: 1795, c: 1796.6, v: 1000 },
  { o: 1796.6, h: 1802, l: 1796, c: 1801.5, v: 1400 },
]

const NIVEL_FLUJO_SCENES: Scene[] = [
  {
    id: 'nivel-flujo',
    title: 'Primero el nivel, después el flujo',
    candles: NIVEL_FLUJO,
    steps: [
      {
        show: 1,
        caption:
          'Antes de mirar el flujo, el dónde: el mínimo del día anterior, 1.796, ya existe desde el cierre de ayer.',
        marks: [{ kind: 'hline', price: 1796, text: 'mín. día ant.', tone: 'confirmed' }],
      },
      {
        show: 3,
        caption:
          'El precio baja hacia el nivel. Delta estimado de las velas 2 y 3: −800 y −500. Las ventas estimadas ya se achican.',
        marks: [
          { kind: 'hline', price: 1796, text: 'mín. día ant.', tone: 'confirmed' },
          { kind: 'tag', bar: 2, at: 'low', text: '−800', tone: 'info' },
          { kind: 'tag', bar: 3, at: 'low', text: '−500', tone: 'info' },
        ],
      },
      {
        show: 4,
        caption:
          'La vela 4 toca 1.796 (mínimo 1.795) y cierra arriba, en 1.796,6, con −200: tres deltas negativos cada vez más chicos en un soporte. Agotamiento de vendedores, con la definición de la lección.',
        marks: [
          { kind: 'hline', price: 1796, text: 'mín. día ant.', tone: 'confirmed' },
          { kind: 'tag', bar: 2, at: 'low', text: '−800', tone: 'info' },
          { kind: 'tag', bar: 3, at: 'low', text: '−500', tone: 'info' },
          { kind: 'tag', bar: 4, at: 'low', text: '−200', tone: 'candidate' },
          { kind: 'ring', bar: 4, tone: 'confirmed' },
          { kind: 'cursor', bar: 4, text: 'toque' },
        ],
      },
      {
        show: 5,
        caption:
          'Acá el precio después subió. Es un ejemplo: la lectura describe lo que pasó hasta la vela 4, no anticipa la 5, y no está probada como señal.',
        marks: [
          { kind: 'hline', price: 1796, text: 'mín. día ant.', tone: 'info' },
          { kind: 'ring', bar: 4, tone: 'confirmed' },
        ],
      },
    ],
  },
]

/** Las animaciones de cada lección, por id de lección. Una lección sin entrada no muestra nada. */
export const LESSON_SCENES: Readonly<Record<string, readonly Scene[]>> = {
  '3.1': VELAS_SCENES,
  '3.5': TOOLS,
  '4.1': PIVOTS,
  '4.2': SOPORTE_SCENES,
  '4.3': DOBLE_SUELO_SCENES,
  '5.2': SWEEP_SCENES,
  '11.2': PERFIL_SCENES,
  '11.4': [...ABSORCION_SCENES, ...BURBUJA_SCENES],
  '11.6': DELTA_SCENES,
  '11.7': NIVEL_FLUJO_SCENES,
}
