/**
 * Fondo de matriz de puntos del ingreso (#958). Idea de "modern-login-signup" (21st.dev), reescrita
 * sin three.js ni CDNs: WebGL2 directo (un triángulo que cubre la pantalla y un fragment shader).
 * - puntos cuadrados de 6 px en una grilla de 20 px, blancos, con opacidad al azar de {0,3 0,5 0,8 1};
 * - aparecen en una onda desde el centro y después titilan: cada celda cambia cada ~5 s, desfasadas;
 * - sin WebGL2, la misma grilla quieta en canvas 2D; sin canvas (jsdom), no dibuja nada;
 * - `prefers-reduced-motion: reduce`: un solo cuadro quieto, sin bucle;
 * - DPR hasta 2, se ajusta al redimensionar, se pausa con la pestaña oculta y se detiene al desmontar.
 */
import { useEffect, useRef } from 'react'

const CELL = 20
const DOT = 6
const TWINKLE_S = 5
/** Brillo general: los puntos quedan detrás de la tarjeta, no compiten con el formulario. */
const STRENGTH = 0.55

const VERT = `#version 300 es
in vec2 p;
void main() { gl_Position = vec4(p, 0.0, 1.0); }`

const FRAG = `#version 300 es
precision highp float;
uniform vec2 u_res;
uniform float u_dpr;
uniform float u_time;
out vec4 o;
float h(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
void main() {
  vec2 px = gl_FragCoord.xy / u_dpr;
  vec2 id = floor(px / ${CELL}.0);
  vec2 local = px - id * ${CELL}.0;
  float off = (${CELL}.0 - ${DOT}.0) * 0.5;
  if (local.x < off || local.y < off || local.x >= off + ${DOT}.0 || local.y >= off + ${DOT}.0) {
    o = vec4(0.0, 0.0, 0.0, 1.0);
    return;
  }
  float epoch = floor((u_time + h(id * 0.37) * ${TWINKLE_S}.0) / ${TWINKLE_S}.0);
  float r = h(id + epoch * 13.17);
  float a = r < 0.25 ? 0.3 : r < 0.5 ? 0.5 : r < 0.75 ? 0.8 : 1.0;
  vec2 center = u_res / u_dpr * 0.5 / ${CELL}.0;
  float wave = clamp(u_time * 20.0 - distance(id + 0.5, center) - h(id * 1.7) * 4.0, 0.0, 1.0);
  o = vec4(vec3(a * wave * ${STRENGTH}), 1.0);
}`

/** Opacidad de una celda para el respaldo quieto: la misma regla, sin tiempo. */
function cellAlpha(x: number, y: number) {
  const r = Math.abs(Math.sin(x * 12.9898 + y * 78.233) * 43758.5453) % 1
  return r < 0.25 ? 0.3 : r < 0.5 ? 0.5 : r < 0.75 ? 0.8 : 1
}

function drawStatic(canvas: HTMLCanvasElement, dpr: number) {
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  const w = canvas.width / dpr
  const h = canvas.height / dpr
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
  ctx.fillStyle = '#000'
  ctx.fillRect(0, 0, w, h)
  const off = (CELL - DOT) / 2
  for (let y = 0; y * CELL < h; y++)
    for (let x = 0; x * CELL < w; x++) {
      ctx.fillStyle = `rgb(255 255 255 / ${cellAlpha(x, y) * STRENGTH})`
      ctx.fillRect(x * CELL + off, y * CELL + off, DOT, DOT)
    }
}

function compile(gl: WebGL2RenderingContext, type: number, src: string) {
  const s = gl.createShader(type)
  if (!s) return null
  gl.shaderSource(s, src)
  gl.compileShader(s)
  return gl.getShaderParameter(s, gl.COMPILE_STATUS) ? s : null
}

/** Prepara WebGL2; devuelve la función que dibuja un cuadro, o null si no se puede. */
function setupGl(canvas: HTMLCanvasElement) {
  const gl = canvas.getContext('webgl2', { antialias: false, alpha: false })
  if (!gl) return null
  const vs = compile(gl, gl.VERTEX_SHADER, VERT)
  const fs = compile(gl, gl.FRAGMENT_SHADER, FRAG)
  const prog = gl.createProgram()
  if (!vs || !fs || !prog) return null
  gl.attachShader(prog, vs)
  gl.attachShader(prog, fs)
  gl.linkProgram(prog)
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return null
  gl.useProgram(prog)
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
  const loc = gl.getAttribLocation(prog, 'p')
  gl.enableVertexAttribArray(loc)
  gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0)
  const uRes = gl.getUniformLocation(prog, 'u_res')
  const uDpr = gl.getUniformLocation(prog, 'u_dpr')
  const uTime = gl.getUniformLocation(prog, 'u_time')
  return (time: number, dpr: number) => {
    gl.viewport(0, 0, canvas.width, canvas.height)
    gl.uniform2f(uRes, canvas.width, canvas.height)
    gl.uniform1f(uDpr, dpr)
    gl.uniform1f(uTime, time)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }
}

export function DotMatrix({ className }: { className?: string }) {
  const ref = useRef<HTMLCanvasElement>(null)

  useEffect(() => {
    const canvas = ref.current
    if (!canvas) return
    const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false
    let draw: ReturnType<typeof setupGl> = null
    try {
      draw = setupGl(canvas)
    } catch {
      draw = null
    }
    let dpr = 1
    let raf = 0
    let start = 0
    let elapsed = 0

    const frame = (now: number) => {
      if (!start) start = now - elapsed * 1000
      elapsed = (now - start) / 1000
      draw?.(elapsed, dpr)
      raf = requestAnimationFrame(frame)
    }
    const stop = () => {
      cancelAnimationFrame(raf)
      raf = 0
      start = 0
    }
    const play = () => {
      if (!raf && draw && !reduced && !document.hidden) raf = requestAnimationFrame(frame)
    }
    const resize = () => {
      dpr = Math.min(window.devicePixelRatio || 1, 2)
      canvas.width = Math.max(1, Math.round(canvas.clientWidth * dpr))
      canvas.height = Math.max(1, Math.round(canvas.clientHeight * dpr))
      // quieto: con movimiento reducido, un cuadro ya "aparecido"; sin WebGL2, la grilla en 2D
      if (draw && reduced) draw(1000, dpr)
      else if (!draw) drawStatic(canvas, dpr)
    }
    const onVisibility = () => (document.hidden ? stop() : play())

    resize()
    play()
    window.addEventListener('resize', resize)
    document.addEventListener('visibilitychange', onVisibility)
    return () => {
      stop()
      window.removeEventListener('resize', resize)
      document.removeEventListener('visibilitychange', onVisibility)
    }
  }, [])

  return <canvas ref={ref} aria-hidden="true" className={className} />
}
