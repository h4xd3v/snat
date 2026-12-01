import { describe, expect, it } from 'vitest'

import { componeHttpEn, vistaHttpNueva, type VistaHttp } from './http'

/** Lo que mide un carácter en el lienzo falso; ver `dibuja.test.ts`. */
const AVANCE = 10

/**
 * Un contexto de mentira que apunta lo escrito **ya trasladado**.
 *
 * La vista coloca cada mitad con `translate`, así que aquí hace falta llevar
 * el origen: sin él las dos mitades parecerían escritas una encima de la otra.
 */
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

const JWT_TOKEN =
  'eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCIsImtpZCI6IjFhMmIzYyJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IkpvaG4gRG9lIiwiYWRtaW4iOnRydWUsImlhdCI6MTUxNjIzOTAyMiwiZXhwIjoxNzE2MjM5MDIyLCJpc3MiOiJodHRwczovL2F1dGguZXhhbXBsZS5jb20iLCJhdWQiOiJhcGkuZXhhbXBsZS5jb20iLCJzY29wZSI6InJlYWQgd3JpdGUgYWRtaW4ifQ.signature_placeholder_base64_encoded_string_that_is_very_long_to_simulate_real_jwt'

const PETICION_LARGA = `POST /api/v2/auth/oauth2/token?client_id=app-dashboard-prod&redirect_uri=https://dashboard.example.com/callback&scope=openid+profile+email+admin HTTP/1.1
Host: auth.example.com
Content-Type: application/x-www-form-urlencoded
Authorization: Bearer ${JWT_TOKEN}
X-Request-ID: 550e8400-e29b-41d4-a716-446655440000
X-Forwarded-For: 192.168.1.100, 10.0.0.1, 172.16.0.1
Cookie: session=abc123def456ghi789jkl012mno345pqr678stu901vwx234yz567abc890def123; csrftoken=aabbccdd11223344; preferences=eyJsYW5nIjoiZXMiLCJ0aGVtZSI6ImRhcmsifQ==
Accept: application/json, text/plain, */*
Accept-Language: es-ES,es;q=0.9,en-US;q=0.8,en;q=0.7
Cache-Control: no-cache
Pragma: no-cache
User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36

grant_type=authorization_code&code=SplxlOBeZQQYbYS6WxSbIA&code_verifier=dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk`

const RESPUESTA_LARGA = `HTTP/1.1 200 OK
Content-Type: application/json; charset=utf-8
X-Request-ID: 550e8400-e29b-41d4-a716-446655440000
X-RateLimit-Limit: 100
X-RateLimit-Remaining: 97
Set-Cookie: session=new_session_token_abc123def456ghi789; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=3600
Strict-Transport-Security: max-age=31536000; includeSubDomains; preload
Content-Security-Policy: default-src 'self'; script-src 'self' 'nonce-abc123'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https:; connect-src 'self' https://api.example.com
X-Content-Type-Options: nosniff
X-Frame-Options: DENY
Referrer-Policy: strict-origin-when-cross-origin

{"access_token":"eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiJ1c2VyXzEyMyIsInNjb3BlIjoicmVhZCB3cml0ZSIsImV4cCI6MTcxNjI0MjYyMn0.mock_signature_value_here_base64","token_type":"Bearer","expires_in":3600,"refresh_token":"dGhpcyBpcyBhIHJlZnJlc2ggdG9rZW4gdGhhdCBpcyBhbHNvIHZlcnkgbG9uZyBhbmQgc2hvdWxkIGJlIHJlZGFjdGVk","scope":"read write","id_token":"eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJ1c2VyXzEyMyIsIm5hbWUiOiJKb2huIERvZSIsImVtYWlsIjoiam9obkBleGFtcGxlLmNvbSJ9.another_mock_signature","user":{"id":123,"username":"johndoe","email":"john@example.com","roles":["admin","editor","viewer"],"permissions":["read:users","write:users","read:reports","write:reports","admin:settings","admin:users","admin:billing"],"profile":{"first_name":"John","last_name":"Doe","avatar":"https://cdn.example.com/avatars/123.jpg","preferences":{"theme":"dark","language":"es","notifications":true,"two_factor":true}}}}`

/** Los valores con los que el MCP pide la imagen. */
const MCP = { ancho_maximo: 901, cuerpo: 11 }

type Resultado = ReturnType<typeof dibuja>

/** Saca por consola las medidas de una composición. */
function informa(rotulo: string, { reparto, contexto }: Resultado) {
  const masLarga = contexto.escritos.reduce((max, cada) => Math.max(max, cada.texto.length), 0)
  console.log(
    `[auditoría] ${rotulo}: ancho=${reparto.ancho} alto=${reparto.alto}` +
      ` (a 2x: ${reparto.ancho * 2}x${reparto.alto * 2})` +
      ` | mitad=${reparto.peticion.reparto.panel.ancho}` +
      ` | líneas petición=${reparto.peticion.reparto.lineas} respuesta=${reparto.respuesta.reparto.lineas}` +
      ` | escrito más largo=${masLarga} caracteres (${masLarga * AVANCE}px)`,
  )
}

/** Bordes izquierdo y derecho de algo escrito, según su alineación. */
function bordes(escrito: { texto: string; x: number; alineacion: string }) {
  const ancho = escrito.texto.length * AVANCE
  const izquierda =
    escrito.alineacion === 'right'
      ? escrito.x - ancho
      : escrito.alineacion === 'center'
        ? escrito.x - ancho / 2
        : escrito.x
  return { izquierda, derecha: izquierda + ancho }
}

describe('auditoría de la vista HTTP con datos realistas', () => {
  it('reporta dimensiones con datos de auditoría realistas', () => {
    const resultado = dibuja({ peticion: PETICION_LARGA, respuesta: RESPUESTA_LARGA, ...MCP })
    informa('por defecto (ancho_maximo=901, cuerpo=11)', resultado)

    const { reparto, lienzo } = resultado
    expect(lienzo.width).toBe(reparto.ancho)
    expect(lienzo.height).toBe(reparto.alto)
    // Más de 1800 lógicos son 3600+ a 2x: demasiado para una diapositiva.
    expect(reparto.ancho, 'la imagen es demasiado ancha para una diapositiva').toBeLessThanOrEqual(
      1800,
    )
  })

  it('sin indicar ancho_maximo, usa el límite por defecto (1200)', () => {
    // Con el valor por defecto de `vistaHttpNueva()` la imagen queda acotada.
    const resultado = dibuja({ peticion: PETICION_LARGA, respuesta: RESPUESTA_LARGA })
    informa('por defecto de vistaHttpNueva (ancho_maximo=1200)', resultado)

    expect(resultado.vista.ancho_maximo).toBe(1200)
    expect(resultado.reparto.ancho).toBeLessThanOrEqual(1200)
  })

  it('con ancho_maximo explícito en 0, crece libremente', () => {
    const resultado = dibuja({
      peticion: PETICION_LARGA,
      respuesta: RESPUESTA_LARGA,
      ancho_maximo: 0,
    })
    informa('crecimiento libre (ancho_maximo=0)', resultado)

    // Sin límite: la imagen crece con la línea más larga.
    expect(resultado.reparto.ancho).toBeGreaterThan(1200)
  })

  it('reporta dimensiones con líneas extra-largas (CSP header, URLs)', () => {
    const lineaDe = (texto: string, prefijo: string) =>
      texto.split('\n').find((linea) => linea.startsWith(prefijo))!

    const peticion = [
      lineaDe(PETICION_LARGA, 'POST '),
      lineaDe(PETICION_LARGA, 'Authorization:'),
      lineaDe(PETICION_LARGA, 'Cookie:'),
    ].join('\n')
    const respuesta = [
      'HTTP/1.1 200 OK',
      lineaDe(RESPUESTA_LARGA, 'Content-Security-Policy:'),
      lineaDe(RESPUESTA_LARGA, 'Set-Cookie:'),
    ].join('\n')

    for (const linea of [...peticion.split('\n'), ...respuesta.split('\n')]) {
      console.log(`[auditoría] línea de ${linea.length} caracteres: ${linea.slice(0, 40)}…`)
    }

    const libre = dibuja({ peticion, respuesta, ancho_maximo: 0, cuerpo: 11 })
    informa('extra-largas, crecimiento libre', libre)

    const limitada = dibuja({ peticion, respuesta, ...MCP })
    informa('extra-largas, ancho_maximo=901', limitada)

    expect(limitada.reparto.ancho, 'con límite').toBeLessThanOrEqual(901)
    // El crecimiento libre se pide con `ancho_maximo: 0` explícito, y entonces
    // la imagen sigue a la línea más larga: mucho más ancha que la limitada.
    expect(libre.reparto.ancho, 'sin límite').toBeGreaterThan(limitada.reparto.ancho)
  })

  it('el wrapping mantiene las líneas dentro del panel', () => {
    const resultado = dibuja({ peticion: PETICION_LARGA, respuesta: RESPUESTA_LARGA, ...MCP })
    const { contexto, reparto } = resultado
    informa('wrapping (ancho_maximo=901, cuerpo=11)', resultado)

    const frontera = reparto.respuesta.x
    const fuera: string[] = []
    let derechaMaxima = 0

    for (const escrito of contexto.escritos) {
      const { izquierda, derecha } = bordes(escrito)
      derechaMaxima = Math.max(derechaMaxima, derecha)
      const corto = `«${escrito.texto.slice(0, 30)}» [${izquierda}, ${derecha}]`

      if (izquierda < 0 || derecha > reparto.ancho) {
        fuera.push(`${corto} se sale de la imagen (0..${reparto.ancho})`)
      } else if (izquierda < frontera && derecha > frontera) {
        fuera.push(`${corto} cruza el divisor (${frontera})`)
      }
      if (escrito.y < 0 || escrito.y >= reparto.alto) {
        fuera.push(`${corto} y=${escrito.y} fuera del alto (${reparto.alto})`)
      }
    }

    console.log(
      `[auditoría] wrapping: ${contexto.escritos.length} escritos, borde derecho máximo=${derechaMaxima}` +
        ` (imagen=${reparto.ancho}), fuera de sitio=${fuera.length}`,
    )
    for (const cada of fuera.slice(0, 10)) console.log(`[auditoría]   ${cada}`)

    expect(reparto.ancho).toBeLessThanOrEqual(901)
    expect(fuera).toEqual([])
  })

  it('la imagen cabe en una diapositiva (< 1920 lógicos de ancho)', () => {
    const resultado = dibuja({ peticion: PETICION_LARGA, respuesta: RESPUESTA_LARGA, ...MCP })
    informa('diapositiva (ancho_maximo=901, cuerpo=11)', resultado)

    expect(resultado.reparto.ancho).toBeLessThanOrEqual(1920)
  })
})
