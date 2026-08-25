//! Escritura de un WAV de 16 bits y conversión de las muestras que llegan.
//!
//! # Por qué un WAV y no directamente AAC
//!
//! El audio se graba a un archivo intermedio y se multiplexa con el vídeo al
//! cerrar (ver [`super`]). Ese intermedio se escribe mientras se graba, así que
//! tiene que ser un formato que se pueda ir soltando byte a byte y que no se
//! corrompa si el proceso muere a mitad. Un WAV lo es: la cabecera son cuarenta
//! y cuatro bytes fijos y lo que sigue son muestras.
//!
//! # Por qué se convierte todo a 16 bits
//!
//! Windows entrega el audio en el formato de mezcla del dispositivo, que en la
//! práctica es coma flotante de 32 bits. Guardarlo tal cual obligaría a escribir
//! una cabecera extendida —con máscara de canales y GUID de subformato— y a
//! llevar la cuenta de tres formatos distintos por el resto del módulo.
//!
//! Bajar a 16 bits enteros deja la cabecera canónica, que cabe en una constante,
//! y no pierde nada que se vaya a oír: son ~96 dB de rango dinámico sobre una
//! narración y unos pitidos de interfaz, y detrás va un AAC con pérdida.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

use crate::error::{RecordError, Result};

/// Bytes de la cabecera de un WAV canónico: `RIFF`, `fmt ` y `data`.
const HEADER: usize = 44;

/// Cómo vienen las muestras del dispositivo.
///
/// Es lo único que hace falta saber del formato de mezcla para poder convertir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Coma flotante de 32 bits en `[-1, 1]`. Lo habitual en Windows.
    Float32,
    /// Entero con signo de 16 bits: ya es el formato de destino.
    Int16,
    /// Entero con signo de 32 bits.
    Int32,
}

impl Source {
    /// Bytes que ocupa una muestra de un solo canal.
    #[must_use]
    pub const fn width(self) -> usize {
        match self {
            Self::Float32 | Self::Int32 => 4,
            Self::Int16 => 2,
        }
    }
}

/// Formato del audio capturado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    /// Canales entrelazados: 1 mono, 2 estéreo.
    pub channels: u16,
    /// Muestras por segundo y canal.
    pub sample_rate: u32,
    /// Cómo vienen las muestras antes de convertirlas.
    pub source: Source,
}

impl Format {
    /// Bytes que ocupa un instante completo —todos los canales— ya convertido.
    #[must_use]
    pub const fn frame_bytes(&self) -> usize {
        self.channels as usize * 2
    }
}

/// Cabecera de un WAV de 16 bits con la cantidad de datos indicada.
///
/// Se genera entera de una vez porque los dos tamaños que lleva —el del bloque
/// `RIFF` y el del bloque `data`— no se conocen hasta terminar de grabar; al
/// cerrar se vuelve al principio del archivo y se reescribe.
#[must_use]
pub fn header(format: &Format, data_bytes: u32) -> [u8; HEADER] {
    let channels = format.channels;
    let rate = format.sample_rate;
    // Bytes por segundo y alineación de bloque: redundantes con el resto, pero
    // el formato los pide y hay reproductores que se fían de ellos.
    let block_align = u32::from(channels) * 2;
    let byte_rate = rate * block_align;

    let mut bytes = [0_u8; HEADER];
    let mut put = |offset: usize, value: &[u8]| {
        bytes[offset..offset + value.len()].copy_from_slice(value);
    };

    put(0, b"RIFF");
    // Todo lo que sigue a este campo: la cabecera menos los ocho primeros bytes,
    // más los datos.
    put(4, &(data_bytes + HEADER as u32 - 8).to_le_bytes());
    put(8, b"WAVE");

    put(12, b"fmt ");
    // Longitud del bloque de formato: dieciséis para PCM sin extensiones.
    put(16, &16_u32.to_le_bytes());
    // 1 es PCM entero. El 3 sería coma flotante, que es justo lo que se evita
    // convirtiendo.
    put(20, &1_u16.to_le_bytes());
    put(22, &channels.to_le_bytes());
    put(24, &rate.to_le_bytes());
    put(28, &byte_rate.to_le_bytes());
    #[expect(clippy::cast_possible_truncation, reason = "dos canales caben de sobra")]
    put(32, &(block_align as u16).to_le_bytes());
    put(34, &16_u16.to_le_bytes());

    put(36, b"data");
    put(40, &data_bytes.to_le_bytes());
    bytes
}

/// Convierte un bloque crudo del dispositivo a muestras de 16 bits.
///
/// Los bytes sobrantes al final —un bloque partido por la mitad— se descartan:
/// una muestra incompleta desalinearía los canales de todo lo que viniera
/// detrás, y un cuarto de milisegundo no se echa de menos.
#[must_use]
pub fn convert(raw: &[u8], source: Source) -> Vec<u8> {
    let width = source.width();
    let mut out = Vec::with_capacity(raw.len() / width * 2);

    for chunk in raw.chunks_exact(width) {
        let sample = match source {
            Source::Float32 => {
                let value = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                from_float(value)
            }
            Source::Int16 => i16::from_le_bytes([chunk[0], chunk[1]]),
            Source::Int32 => {
                let value = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                // Quedarse con los dieciséis bits altos es la conversión exacta,
                // y no pierde nada por arriba: desplazar un entero de treinta y
                // dos bits dieciséis posiciones deja justo el rango de un i16.
                (value >> 16) as i16
            }
        };
        out.extend_from_slice(&sample.to_le_bytes());
    }

    out
}

/// Lleva una muestra en coma flotante a entero de 16 bits.
///
/// Se recorta a `[-1, 1]` antes de escalar: el formato de mezcla de Windows
/// admite valores por encima de uno —es el margen que deja para mezclar varias
/// aplicaciones sin recortar por el camino— y multiplicarlos sin más daría la
/// vuelta al signo, que se oye como un chasquido.
#[must_use]
fn from_float(value: f32) -> i16 {
    let clamped = value.clamp(-1.0, 1.0);
    // Se escala por 32767 y no por 32768 para que el +1.0 no se salga.
    #[expect(clippy::cast_possible_truncation, reason = "recortado a [-1, 1] antes de escalar")]
    {
        (clamped * 32767.0) as i16
    }
}

/// Un WAV que se va escribiendo mientras se graba.
pub struct Writer {
    file: BufWriter<File>,
    format: Format,
    written: u32,
}

impl Writer {
    /// Crea el archivo y deja hueco para la cabecera.
    ///
    /// # Errors
    ///
    /// Si no se puede crear el archivo o escribir en él.
    pub fn create(path: &Path, format: Format) -> Result<Self> {
        let file = File::create(path)
            .map_err(|source| RecordError::Io { path: path.to_path_buf(), source })?;
        let mut writer = Self { file: BufWriter::new(file), format, written: 0 };

        // Una cabecera provisional con cero datos: al cerrar se reescribe con la
        // cuenta real. Así el archivo es legible aunque el proceso muera, solo
        // que aparentando estar vacío.
        //
        // No pasa por `put` a propósito: `written` cuenta **datos**, y sumarle
        // los cuarenta y cuatro bytes de la cabecera haría que el archivo
        // declarara más datos de los que tiene.
        writer.file.write_all(&header(&format, 0)).map_err(RecordError::Audio)?;
        Ok(writer)
    }

    /// Añade un bloque crudo del dispositivo, convirtiéndolo por el camino.
    ///
    /// # Errors
    ///
    /// Si falla la escritura en disco.
    pub fn push(&mut self, raw: &[u8]) -> Result<()> {
        let converted = convert(raw, self.format.source);
        self.put(&converted)
    }

    /// Añade silencio: los instantes indicados a cero.
    ///
    /// # Por qué hace falta
    ///
    /// Un dispositivo de reproducción en modo escucha **no entrega nada**
    /// mientras no suena nada. Si esos huecos no se rellenan, el audio acaba
    /// durando lo que ha sonado en vez de lo que ha durado la grabación, y todo
    /// lo que venga después suena adelantado.
    ///
    /// # Errors
    ///
    /// Si falla la escritura en disco.
    pub fn push_silence(&mut self, frames: u64) -> Result<()> {
        // De kilobyte en kilobyte para no reservar de golpe el silencio de una
        // grabación entera, que puede ser de minutos.
        const CHUNK: usize = 1024;
        let zeros = vec![0_u8; CHUNK];

        let mut left = frames as usize * self.format.frame_bytes();
        while left > 0 {
            let take = left.min(CHUNK);
            self.put(&zeros[..take])?;
            left -= take;
        }
        Ok(())
    }

    /// Instantes escritos hasta ahora.
    #[must_use]
    pub const fn frames(&self) -> u64 {
        self.written as u64 / self.format.frame_bytes() as u64
    }

    /// Cierra el archivo dejando la cabecera con los tamaños reales.
    ///
    /// # Errors
    ///
    /// Si falla la escritura o el reposicionamiento.
    pub fn finish(mut self) -> Result<()> {
        let head = header(&self.format, self.written);

        self.file.flush().map_err(RecordError::Audio)?;
        self.file.seek(SeekFrom::Start(0)).map_err(RecordError::Audio)?;
        self.file.write_all(&head).map_err(RecordError::Audio)?;
        self.file.flush().map_err(RecordError::Audio)
    }

    fn put(&mut self, bytes: &[u8]) -> Result<()> {
        self.file.write_all(bytes).map_err(RecordError::Audio)?;
        // Saturar en vez de desbordar: son doce horas de estéreo a 48 kHz, muy
        // por encima de cualquier grabación, pero un pánico aquí se llevaría por
        // delante una grabación buena.
        self.written = self.written.saturating_add(bytes.len() as u32);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format() -> Format {
        Format { channels: 2, sample_rate: 48_000, source: Source::Float32 }
    }

    fn field(bytes: &[u8], at: usize, len: usize) -> u32 {
        let mut value = 0_u32;
        for (index, byte) in bytes[at..at + len].iter().enumerate() {
            value |= u32::from(*byte) << (index * 8);
        }
        value
    }

    #[test]
    fn la_cabecera_dice_ser_un_wav() {
        let head = header(&format(), 0);

        assert_eq!(&head[0..4], b"RIFF");
        assert_eq!(&head[8..12], b"WAVE");
        assert_eq!(&head[12..16], b"fmt ");
        assert_eq!(&head[36..40], b"data");
    }

    #[test]
    fn la_cabecera_declara_pcm_de_dieciseis_bits() {
        // Sea cual sea el formato de origen: se convierte al escribir, así que
        // el archivo siempre es entero de dieciséis bits.
        let flotante = header(&format(), 0);
        let entero = header(&Format { source: Source::Int32, ..format() }, 0);

        for head in [flotante, entero] {
            assert_eq!(field(&head, 20, 2), 1, "el 1 es PCM entero");
            assert_eq!(field(&head, 34, 2), 16);
        }
    }

    #[test]
    fn los_tamanos_cuentan_los_datos_reales() {
        let head = header(&format(), 1000);

        assert_eq!(field(&head, 40, 4), 1000, "el bloque de datos");
        assert_eq!(field(&head, 4, 4), 1036, "el RIFF, sin sus ocho primeros bytes");
    }

    #[test]
    fn la_velocidad_declarada_cuadra_con_el_formato() {
        // Estéreo de dieciséis bits a 48 kHz: cuatro bytes por instante.
        let head = header(&format(), 0);

        assert_eq!(field(&head, 32, 2), 4, "alineación de bloque");
        assert_eq!(field(&head, 28, 4), 48_000 * 4, "bytes por segundo");
    }

    #[test]
    fn el_silencio_de_la_coma_flotante_es_el_cero_entero() {
        assert_eq!(convert(&0.0_f32.to_le_bytes(), Source::Float32), vec![0, 0]);
    }

    #[test]
    fn el_maximo_no_da_la_vuelta() {
        // Escalar por 32768 haría que el +1.0 saliera como -32768: un chasquido
        // justo en el pico, que es donde más se oye.
        let alto = convert(&1.0_f32.to_le_bytes(), Source::Float32);

        assert_eq!(i16::from_le_bytes([alto[0], alto[1]]), 32_767);
    }

    #[test]
    fn lo_que_se_pasa_de_uno_se_recorta() {
        // El formato de mezcla de Windows admite valores por encima de uno.
        let pasado = convert(&1.8_f32.to_le_bytes(), Source::Float32);
        let debajo = convert(&(-3.0_f32).to_le_bytes(), Source::Float32);

        assert_eq!(i16::from_le_bytes([pasado[0], pasado[1]]), 32_767);
        assert_eq!(i16::from_le_bytes([debajo[0], debajo[1]]), -32_767);
    }

    #[test]
    fn el_entero_de_dieciseis_pasa_tal_cual() {
        let original = (-1234_i16).to_le_bytes();

        assert_eq!(convert(&original, Source::Int16), original.to_vec());
    }

    #[test]
    fn el_entero_de_treinta_y_dos_se_queda_con_los_bits_altos() {
        let original = (1234_i32 << 16).to_le_bytes();
        let convertido = convert(&original, Source::Int32);

        assert_eq!(i16::from_le_bytes([convertido[0], convertido[1]]), 1234);
    }

    #[test]
    fn una_muestra_partida_por_la_mitad_se_descarta() {
        // Escribirla desalinearía los canales de todo lo que viniera detrás.
        let cojo = [0_u8; 6];

        assert_eq!(convert(&cojo, Source::Float32).len(), 2, "una muestra, no dos");
    }

    #[test]
    fn escribir_y_cerrar_deja_un_wav_con_su_cuenta() {
        let dir = tempfile::tempdir().expect("carpeta temporal");
        let ruta = dir.path().join("prueba.wav");

        let mut writer = Writer::create(&ruta, format()).expect("crear");
        // Dos instantes de estéreo: cuatro muestras en coma flotante.
        writer.push(&[0_u8; 16]).expect("escribir");
        writer.push_silence(3).expect("silencio");
        let escritos = writer.frames();
        writer.finish().expect("cerrar");

        let bytes = std::fs::read(&ruta).expect("leer");
        assert_eq!(escritos, 5);
        assert_eq!(bytes.len(), HEADER + 5 * 4);
        assert_eq!(field(&bytes, 40, 4), 20, "la cabecera cuadra con lo escrito");
    }

    #[test]
    fn la_cabecera_no_se_cuenta_como_datos() {
        // Contarla haría que el archivo declarase cuarenta y cuatro bytes más de
        // los que tiene, y un reproductor estricto leería basura al final.
        let dir = tempfile::tempdir().expect("carpeta temporal");
        let ruta = dir.path().join("recien-creado.wav");

        let writer = Writer::create(&ruta, format()).expect("crear");
        assert_eq!(writer.frames(), 0);
        writer.finish().expect("cerrar");

        let bytes = std::fs::read(&ruta).expect("leer");
        assert_eq!(bytes.len(), HEADER);
        assert_eq!(field(&bytes, 40, 4), 0);
    }
}
