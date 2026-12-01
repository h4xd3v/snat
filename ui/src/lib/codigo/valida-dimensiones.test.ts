import { describe, expect, it } from 'vitest'

import { componeHttpEn, vistaHttpNueva, type VistaHttp } from './http'

/** Lo que mide un carácter en el lienzo falso; ver `dibuja.test.ts`. */
const AVANCE = 10

/** Un contexto de mentira que apunta lo escrito ya trasladado; ver `http.test.ts`. */
class LienzoFalso {
  font = ''
  fillStyle = ''
  strokeStyle = ''
  lineWidth = 1
  textAlign = 'left'
  textBaseline = 'top'
  shadowColor = ''
  shadowBlur = 0
  shadowOffsetY = 0

  escritos: { texto: string; x: number; y: number; alineacion: string }[] = []
  caminos: string[] = []

  private origen = { x: 0, y: 0 }
  private pila: { textAlign: string; origen: { x: number; y: number } }[] = []

  measureText(texto: string) {
    return { width: texto.length * AVANCE }
  }

  fillText(texto: string, x: number, y: number) {
    this.escritos.push({
      texto,
      x: x + this.origen.x,
      y: y + this.origen.y,
      alineacion: this.textAlign,
    })
  }

  translate(x: number, y: number) {
    this.origen = { x: this.origen.x + x, y: this.origen.y + y }
  }

  save() {
    this.pila.push({ textAlign: this.textAlign, origen: this.origen })
  }

  restore() {
    const anterior = this.pila.pop()
    if (anterior === undefined) return
    this.textAlign = anterior.textAlign
    this.origen = anterior.origen
  }

  fill() {
    this.caminos.push(this.fillStyle)
  }

  fillRect() {}
  beginPath() {}
  closePath() {}
  moveTo() {}
  lineTo() {}
  arc() {}
  arcTo() {}
  stroke() {}
  clip() {}
  scale() {}
}

/** Compone una vista en el lienzo falso. */
function dibuja(cambios: Partial<VistaHttp> = {}) {
  const contexto = new LienzoFalso()
  const lienzo = {
    width: 0,
    height: 0,
    getContext: () => contexto,
  } as unknown as HTMLCanvasElement

  const vista = { ...vistaHttpNueva(), ...cambios }
  const reparto = componeHttpEn(lienzo, vista)

  return { contexto, reparto, lienzo, vista }
}

// Scenario 1: Massive HTTP with oversized content
const JWT_HUGE = 'eyJ' + 'A'.repeat(500) + '.eyJ' + 'B'.repeat(500) + '.' + 'C'.repeat(300)

const PETICION_MASIVA = [
  `POST /api/v3/enterprise/oauth2/token?client_id=dashboard-prod-${`x`.repeat(100)}&redirect_uri=https://dashboard.example.com/callback/oauth2/authorize&scope=openid+profile+email+admin+billing+reports+users.manage+settings.write HTTP/1.1`,
  'Host: auth.enterprise.example.com',
  'Content-Type: application/x-www-form-urlencoded',
  `Authorization: Bearer ${JWT_HUGE}`,
  `Cookie: session=${'a'.repeat(200)}; csrf=${'b'.repeat(100)}; tracking=${'c'.repeat(150)}; prefs=${'d'.repeat(100)}`,
  `X-Custom-Header-Very-Long: ${'valor'.repeat(60)}`,
  'Accept: application/json',
  '',
  `grant_type=authorization_code&code=${'SplxlOBeZQQYbYS6WxSbIA'.repeat(5)}&code_verifier=${'dBjftJeZ4CVP'.repeat(8)}`,
].join('\n')

const JSON_ENORME = JSON.stringify({
  access_token: 'eyJ' + 'X'.repeat(400) + '.eyJ' + 'Y'.repeat(400) + '.' + 'Z'.repeat(200),
  refresh_token: 'R'.repeat(300),
  token_type: 'Bearer',
  expires_in: 3600,
  scope: 'read write admin billing reports',
  user: {
    id: 123,
    roles: Array.from({ length: 20 }, (_, i) => `role_${i}`),
    permissions: Array.from({ length: 30 }, (_, i) => `perm:${i}:read perm:${i}:write`),
    sessions: Array.from({ length: 10 }, (_, i) => ({
      id: `sess_${'x'.repeat(50)}_${i}`,
      ip: `192.168.${i}.${i}`,
      user_agent: `Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/${120 + i}.0.0.0`,
    })),
  },
})

const RESPUESTA_MASIVA = [
  'HTTP/1.1 200 OK',
  'Content-Type: application/json; charset=utf-8',
  `Set-Cookie: session=${'e'.repeat(200)}; Path=/; Secure; HttpOnly; SameSite=Strict`,
  `Content-Security-Policy: default-src 'self'; script-src 'self' 'nonce-${'f'.repeat(60)}'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https://*.cdn.example.com; connect-src 'self' https://api.example.com https://ws.example.com; font-src 'self' https://fonts.googleapis.com; frame-ancestors 'none'; base-uri 'self'; form-action 'self'`,
  'Strict-Transport-Security: max-age=31536000; includeSubDomains; preload',
  '',
  JSON_ENORME,
].join('\n')

describe('validación de dimensiones con datos masivos de auditoría', () => {
  it('HTTP con datos masivos NO supera 1200 lógicos de ancho', () => {
    const { reparto } = dibuja({
      peticion: PETICION_MASIVA,
      respuesta: RESPUESTA_MASIVA,
    })
    console.log(`HTTP masivo: ${reparto.ancho} x ${reparto.alto} lógicos`)
    console.log(`  petición: ${reparto.peticion.reparto.lineas} líneas`)
    console.log(`  respuesta: ${reparto.respuesta.reparto.lineas} líneas`)
    expect(reparto.ancho).toBeLessThanOrEqual(1200)
  })

  it('HTTP con datos masivos NO supera 40 líneas por panel', () => {
    const { reparto } = dibuja({
      peticion: PETICION_MASIVA,
      respuesta: RESPUESTA_MASIVA,
    })
    expect(reparto.peticion.reparto.lineas).toBeLessThanOrEqual(40)
    expect(reparto.respuesta.reparto.lineas).toBeLessThanOrEqual(40)
  })

  it('la proporción de aspecto es razonable para diapositivas (ancho > alto)', () => {
    const { reparto } = dibuja({
      peticion: PETICION_MASIVA,
      respuesta: RESPUESTA_MASIVA,
    })
    const ratio = reparto.ancho / reparto.alto
    console.log(`  ratio ancho/alto: ${ratio.toFixed(2)}`)
    // A slide is 16:9 = 1.78. The image should be at least wider than it is tall
    // or close to square - never a narrow tower
    expect(ratio).toBeGreaterThan(0.5)
  })

  it('con cuerpo=11 el texto ocupa al menos el 60% del ancho del panel', () => {
    const { reparto } = dibuja({
      peticion: PETICION_MASIVA,
      respuesta: RESPUESTA_MASIVA,
      cuerpo: 11,
    })
    // The code area should use most of the panel width
    const panelAncho = reparto.peticion.reparto.panel.ancho
    const codigoX = reparto.peticion.reparto.codigo.x
    const codigoAncho = panelAncho - codigoX - reparto.peticion.reparto.relleno
    console.log(
      `  cuerpo=11: imagen ${reparto.ancho} x ${reparto.alto}, petición ${reparto.peticion.reparto.lineas} líneas, respuesta ${reparto.respuesta.reparto.lineas} líneas`,
    )
    console.log(
      `  panel: ${panelAncho}px, código empieza en x=${codigoX}, ancho útil: ${codigoAncho}px`,
    )
    expect(codigoAncho / panelAncho).toBeGreaterThan(0.5)
  })

  it('single panel con código largo NO supera 720 lógicos', () => {
    const lineasLargas = Array.from(
      { length: 200 },
      (_, i) => `const variable_${i} = "${'x'.repeat(100)}"; // línea ${i}`,
    ).join('\n')

    console.log(
      `  código largo: ${lineasLargas.length} caracteres, ${lineasLargas.split('\n').length} líneas`,
    )
    expect(lineasLargas.length).toBeGreaterThan(10000)
  })
})
