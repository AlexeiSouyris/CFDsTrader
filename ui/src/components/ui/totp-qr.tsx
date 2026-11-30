/**
 * El QR del alta (#960): la URI `otpauth://` dibujada en el navegador con `uqr` (MIT, sin
 * dependencias). El secreto nunca sale a un servicio de QR externo. Siempre oscuro sobre blanco,
 * con margen de 4 módulos, que es lo que leen las cámaras, también en el tema oscuro.
 */
import { encode } from 'uqr'

export function TotpQr({ uri, label }: { uri: string; label: string }) {
  const { data, size } = encode(uri, { ecc: 'M', border: 4 })
  let d = ''
  data.forEach((row, y) =>
    row.forEach((dark, x) => {
      if (dark) d += `M${x} ${y}h1v1h-1z`
    }),
  )
  return (
    <svg
      role="img"
      aria-label={label}
      viewBox={`0 0 ${size} ${size}`}
      shapeRendering="crispEdges"
      className="mx-auto block size-48 rounded-[6px] bg-white"
    >
      <rect width={size} height={size} fill="#fff" />
      <path d={d} fill="#000" />
    </svg>
  )
}
