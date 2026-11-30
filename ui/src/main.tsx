import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
import App from './App.tsx'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)

// Vistas en chunks aparte (#886): si después de un build nuevo falta el chunk viejo que pide esta
// pestaña, se recarga para tomar el `index.html` nuevo. Una sola vez por pestaña: la marca evita
// un bucle.
const RELOADED_KEY = 'cfds.chunk-reload'
window.addEventListener('vite:preloadError', (event) => {
  try {
    if (sessionStorage.getItem(RELOADED_KEY)) return
    sessionStorage.setItem(RELOADED_KEY, '1')
  } catch {
    return
  }
  event.preventDefault()
  location.reload()
})

// PWA (#307): el service worker guarda solo el armazón, nunca /api (ver `public/sw.js`). Solo en
// el build de producción: en desarrollo, la caché taparía los cambios de Vite.
if (import.meta.env.PROD && 'serviceWorker' in navigator) {
  window.addEventListener('load', () => {
    navigator.serviceWorker.register('/sw.js').catch((e: unknown) => {
      console.warn('no se pudo registrar el service worker', e)
    })
  })
}
