import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
import App from './App.tsx'
import { ViewErrorBoundary } from '@/components/ui/view-error'
import { reloadOnce } from '@/lib/chunk-reload'
import { installAuthWatch } from './lib/auth-api.ts'

// Un 401 de la API (la sesión venció o se cerró en otro equipo) vuelve a la pantalla de ingreso
// (#960).
installAuthWatch()

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <ViewErrorBoundary>
      <App />
    </ViewErrorBoundary>
  </StrictMode>,
)

// Vistas en chunks aparte (#886, #988): si después de un build nuevo (o con el gateway
// reiniciándose) falta el chunk que pide esta pestaña, se limpia la caché del service worker y se
// recarga para tomar el `index.html` nuevo. Una sola vez por minuto y pestaña (marca en
// `sessionStorage`): si vuelve a fallar, el error sigue y la vista muestra el aviso «Recargar».
window.addEventListener('vite:preloadError', (event) => {
  if (reloadOnce()) event.preventDefault()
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
