//! Conferência de imagens do Quark Notes (fase 20, entrega 3b).
//!
//! Uma imagem anexada a uma nota vai ser lida por três leitores: a janela
//! do app (para mostrar a miniatura), o modelo de busca (para virar vetor,
//! na parte 3c) e o aparelho de quem a recebe pelo Sync. Leitores de
//! imagem são um alvo clássico: um arquivo montado para enganar o
//! decodificador pode derrubá-lo ou, no pior caso, tomar o processo.
//!
//! Por isso o app guarda só um tipo de arquivo, escrito por ele mesmo: um
//! PNG de 8 bits por canal, colorido (com ou sem transparência), sem
//! entrelaçamento e sem nenhum bloco além do cabeçalho, dos dados e do
//! fim. A janela converte a foto (JPEG, WebP, HEIC…) para PNG com o
//! decodificador do próprio navegador; aqui esse PNG é lido de forma
//! estrita até os pixels e escrito de novo do zero ([`sanitize`]). O que
//! não for exatamente isso é recusado, e o que sobra (metadados, local da
//! foto, blocos estranhos, bytes escondidos depois do fim) não chega ao
//! cofre.
//!
//! Analogia: é a alfândega que não deixa a caixa passar fechada. Ela abre,
//! tira cada peça, confere que é só roupa, e despacha as peças numa caixa
//! nova, lacrada por ela. Um fundo falso na caixa antiga fica para trás.
//!
//! Nada aqui usa `unsafe` nem lê além do que o cabeçalho anuncia: o
//! tamanho máximo da imagem é conferido antes de reservar memória, e a
//! descompressão para no número exato de bytes esperado.
//!
//! A imagem é conteúdo da pessoa: os pixels, os dados comprimidos e as
//! linhas de trabalho ficam em buffers que se apagam ao sair de cena
//! ([`Zeroizing`] e o `Drop` de [`Image`]), no caminho bom e no de erro, e
//! são reservados do tamanho certo para não deixar cópias velhas ao
//! crescer. A janela interna do descompressor (32 KiB do `flate2`) fica
//! de fora: é do motor zlib, não deste crate.

use std::io::{Read, Write};

use flate2::Compression;
use flate2::Crc;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use zeroize::{Zeroize, Zeroizing};

/// Os oito bytes com que todo PNG começa.
pub const SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";

/// Maior lado aceito, em pixels. A janela reduz a foto para no máximo
/// 2048 antes de mandar; o teto aqui deixa folga sem deixar passar um
/// cabeçalho que peça gigabytes.
pub const MAX_SIDE: u32 = 4096;

/// Maior arquivo aceito, em bytes. Um PNG de 4096 × 4096 com
/// transparência mal comprimido fica abaixo disto.
pub const MAX_FILE_BYTES: usize = 80 * 1024 * 1024;

/// Mais blocos aceitos num arquivo. Os que o navegador escreve são poucos;
/// milhares de blocos vazios só serviriam para gastar tempo.
const MAX_CHUNKS: usize = 4096;

/// Por que um arquivo foi recusado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ImageError {
    /// Maior que [`MAX_FILE_BYTES`] ou com lado maior que [`MAX_SIDE`].
    #[error("a imagem é grande demais")]
    TooLarge,
    /// Não começa com a assinatura do PNG.
    #[error("o arquivo não é um PNG")]
    NotPng,
    /// Um PNG quebrado ou montado fora da regra: o motivo diz onde.
    #[error("o PNG está danificado: {0}")]
    Damaged(&'static str),
    /// Um PNG válido, mas de um tipo que o app não guarda (outra
    /// profundidade de cor, paleta, entrelaçado, bloco essencial novo).
    #[error("o app não guarda este tipo de PNG: {0}")]
    Unsupported(&'static str),
}

/// O resultado das funções deste crate.
pub type Result<T> = std::result::Result<T, ImageError>;

/// Uma imagem já aberta: só os pixels, linha por linha, de cima para baixo,
/// três ou quatro bytes por pixel (vermelho, verde, azul e, se houver,
/// transparência).
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    alpha: bool,
    pixels: Vec<u8>,
}

impl std::fmt::Debug for Image {
    /// Mostra o tamanho, não os pixels (que podem ser milhões de bytes).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Image")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("alpha", &self.alpha)
            .finish_non_exhaustive()
    }
}

impl Drop for Image {
    /// Apaga os pixels da memória quando a imagem sai de cena.
    fn drop(&mut self) {
        self.pixels.zeroize();
    }
}

impl Image {
    /// Uma imagem com estes pixels, ou `None` se o tamanho não bater com
    /// a largura, a altura e os canais, ou se um lado passar do teto.
    pub fn new(width: u32, height: u32, alpha: bool, mut pixels: Vec<u8>) -> Option<Self> {
        let header = Header {
            width,
            height,
            channels: if alpha { 4 } else { 3 },
        };
        if header.check().is_ok() && pixels.len() == header.stride() * header.height as usize {
            Some(Self {
                width,
                height,
                alpha,
                pixels,
            })
        } else {
            // Refused pixels are wiped too, as the image would wipe them.
            pixels.zeroize();
            None
        }
    }

    /// Uma imagem toda de uma cor, sem transparência: a amostra que os
    /// testes da busca por imagens desenham, ou `None` se um lado passar
    /// do teto.
    pub fn filled(width: u32, height: u32, rgb: [u8; 3]) -> Option<Self> {
        // Os lados são conferidos antes de reservar os pixels: um lado
        // enorme não pode pedir memória que não cabe.
        let header = Header {
            width,
            height,
            channels: 3,
        };
        header.check().ok()?;
        let count = width as usize * height as usize;
        Self::new(width, height, false, rgb.repeat(count))
    }

    /// Largura em pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Altura em pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Se cada pixel tem um quarto byte de transparência.
    pub fn has_alpha(&self) -> bool {
        self.alpha
    }

    /// Os pixels, linha por linha.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// O cabeçalho que descreve esta imagem.
    fn header(&self) -> Header {
        Header {
            width: self.width,
            height: self.height,
            channels: if self.alpha { 4 } else { 3 },
        }
    }
}

/// O que o bloco IHDR diz e que importa para ler os pixels.
#[derive(Clone, Copy)]
struct Header {
    width: u32,
    height: u32,
    /// 3 (RGB) ou 4 (RGBA).
    channels: usize,
}

impl Header {
    /// Lê os 13 bytes do IHDR, recusando o que o app não guarda.
    fn read(data: &[u8]) -> Result<Self> {
        let [
            w0,
            w1,
            w2,
            w3,
            h0,
            h1,
            h2,
            h3,
            depth,
            color,
            compression,
            filter,
            interlace,
        ] = *data
        else {
            return Err(ImageError::Damaged("cabeçalho com tamanho errado"));
        };
        let header = Self {
            width: u32::from_be_bytes([w0, w1, w2, w3]),
            height: u32::from_be_bytes([h0, h1, h2, h3]),
            channels: match color {
                2 => 3,
                6 => 4,
                0 | 3 | 4 => return Err(ImageError::Unsupported("cinza ou paleta")),
                _ => return Err(ImageError::Damaged("tipo de cor desconhecido")),
            },
        };
        if depth != 8 {
            return Err(ImageError::Unsupported("profundidade diferente de 8 bits"));
        }
        if compression != 0 || filter != 0 {
            return Err(ImageError::Damaged(
                "método de compressão ou de filtro desconhecido",
            ));
        }
        if interlace != 0 {
            return Err(ImageError::Unsupported("imagem entrelaçada"));
        }
        header.check()?;
        Ok(header)
    }

    /// Recusa um lado zero ou maior que [`MAX_SIDE`].
    fn check(&self) -> Result<()> {
        if self.width == 0 || self.height == 0 {
            return Err(ImageError::Damaged("lado de zero pixels"));
        }
        if self.width > MAX_SIDE || self.height > MAX_SIDE {
            return Err(ImageError::TooLarge);
        }
        Ok(())
    }

    /// Bytes de pixels numa linha.
    fn stride(&self) -> usize {
        self.width as usize * self.channels
    }

    /// Bytes descomprimidos: cada linha com o seu byte de filtro na frente.
    /// Com os lados no teto, fica em cerca de 64 MiB, longe de estourar.
    fn raw_len(&self) -> usize {
        (self.stride() + 1) * self.height as usize
    }

    /// Os 13 bytes do IHDR desta imagem.
    fn bytes(&self) -> [u8; 13] {
        let mut out = [0u8; 13];
        out[..4].copy_from_slice(&self.width.to_be_bytes());
        out[4..8].copy_from_slice(&self.height.to_be_bytes());
        // 8 bits por canal, cor (com transparência ou não), deflate,
        // filtro padrão, sem entrelaçar.
        out[8] = 8;
        out[9] = if self.channels == 4 { 6 } else { 2 };
        out
    }
}

/// Percorre os blocos de um PNG depois da assinatura, conferindo o
/// tamanho, o nome e o CRC de cada um.
struct Chunks<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Chunks<'a> {
    type Item = Result<([u8; 4], &'a [u8])>;

    /// O próximo bloco (nome e dados), ou `None` quando os bytes acabam.
    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        let item = read_chunk(self.rest).map(|(kind, data, rest)| {
            self.rest = rest;
            (kind, data)
        });
        if item.is_err() {
            // Um bloco quebrado encerra a leitura: nada depois dele é confiável.
            self.rest = &[];
        }
        Some(item)
    }
}

/// Lê um bloco do começo de `bytes`: nome, dados e o que vem depois.
fn read_chunk(bytes: &[u8]) -> Result<([u8; 4], &[u8], &[u8])> {
    let (len, rest) = bytes
        .split_first_chunk::<4>()
        .ok_or(ImageError::Damaged("bloco cortado"))?;
    let len = u32::from_be_bytes(*len);
    // O PNG limita um bloco a 2³¹−1 bytes.
    if len > 0x7FFF_FFFF {
        return Err(ImageError::Damaged("bloco com tamanho impossível"));
    }
    let len = len as usize;
    if rest.len() < len + 8 {
        return Err(ImageError::Damaged("bloco cortado"));
    }
    let (kind_and_data, rest) = rest.split_at(4 + len);
    let (crc, rest) = rest.split_at(4);
    let mut sum = Crc::new();
    sum.update(kind_and_data);
    if sum.sum().to_be_bytes() != crc {
        return Err(ImageError::Damaged("CRC de bloco não confere"));
    }
    let (kind, data) = kind_and_data.split_at(4);
    let kind = [kind[0], kind[1], kind[2], kind[3]];
    // Nomes só com letras, e a terceira maiúscula (o bit reservado).
    if !kind.iter().all(u8::is_ascii_alphabetic) || kind[2].is_ascii_lowercase() {
        return Err(ImageError::Damaged("nome de bloco inválido"));
    }
    Ok((kind, data, rest))
}

/// Lê um PNG de forma estrita até os pixels.
///
/// Aceita só 8 bits por canal, cor com ou sem transparência e sem
/// entrelaçar. Os blocos auxiliares (perfil de cor, texto, data, local)
/// são pulados, a paleta sugerida também; a transparência por cor-chave
/// (`tRNS`) é recusada, porque mudaria os pixels. Os dados precisam vir
/// juntos, o fim precisa ser o último bloco, vazio, e nada pode vir
/// depois dele.
pub fn decode(bytes: &[u8]) -> Result<Image> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(ImageError::TooLarge);
    }
    let rest = bytes.strip_prefix(&SIGNATURE).ok_or(ImageError::NotPng)?;
    let mut chunks = Chunks { rest };
    let header = match chunks.next() {
        Some(Ok((kind, data))) if kind == *b"IHDR" => Header::read(data)?,
        Some(Err(e)) => return Err(e),
        _ => return Err(ImageError::Damaged("o primeiro bloco não é o cabeçalho")),
    };

    // Os dados juntos nunca passam do arquivo: reservar esse tamanho de
    // uma vez evita que o buffer cresça e deixe cópias sem apagar.
    let mut data = Zeroizing::new(Vec::with_capacity(bytes.len()));
    // Se os dados já começaram e outro bloco veio no meio deles.
    let (mut started, mut closed, mut ended) = (false, false, false);
    for (count, chunk) in chunks.by_ref().enumerate() {
        let (kind, body) = chunk?;
        if count >= MAX_CHUNKS {
            return Err(ImageError::Damaged("blocos demais"));
        }
        match &kind {
            b"IDAT" if closed => return Err(ImageError::Damaged("dados partidos por outro bloco")),
            b"IDAT" => {
                // A soma nunca passa do arquivo, já conferido acima.
                data.extend_from_slice(body);
                started = true;
            }
            // O fim não leva dados: um corpo nele seria um esconderijo.
            b"IEND" if !body.is_empty() => {
                return Err(ImageError::Damaged("bloco de fim com dados"));
            }
            b"IEND" => {
                ended = true;
                break;
            }
            b"IHDR" => return Err(ImageError::Damaged("dois cabeçalhos")),
            // Paleta sugerida para quem não mostra cores: não muda os pixels.
            b"PLTE" => closed |= started,
            // Transparência por cor-chave muda os pixels: descartá-la
            // mostraria uma cor onde o autor quis um furo. O app sempre
            // grava RGBA, então um arquivo com ela é recusado.
            b"tRNS" => return Err(ImageError::Unsupported("transparência por cor-chave")),
            // Bloco auxiliar (primeira letra minúscula): pulado.
            _ if kind[0].is_ascii_lowercase() => closed |= started,
            _ => return Err(ImageError::Unsupported("bloco essencial desconhecido")),
        }
    }
    if !ended {
        return Err(ImageError::Damaged("sem o bloco de fim"));
    }
    if !chunks.rest.is_empty() {
        return Err(ImageError::Damaged("bytes depois do fim"));
    }
    if data.is_empty() {
        return Err(ImageError::Damaged("sem dados de imagem"));
    }

    let raw = inflate(&data, header.raw_len())?;
    let mut pixels = unfilter(&raw, header)?;
    Ok(Image {
        width: header.width,
        height: header.height,
        alpha: header.channels == 4,
        // Move o buffer (sem copiar) para a imagem, que o apaga no `Drop`.
        pixels: std::mem::take(&mut *pixels),
    })
}

/// Descomprime os dados, exigindo exatamente `expected` bytes: nem menos
/// (imagem cortada) nem mais (a leitura para no primeiro byte a mais, de
/// modo que uma "bomba" de compressão nunca enche a memória). O buffer
/// nasce do tamanho exato e se apaga ao sair de cena.
fn inflate(data: &[u8], expected: usize) -> Result<Zeroizing<Vec<u8>>> {
    const SHORT: ImageError = ImageError::Damaged("os dados não têm o tamanho da imagem");
    const BROKEN: ImageError = ImageError::Damaged("compressão inválida");
    let mut out = Zeroizing::new(vec![0u8; expected]);
    let mut z = ZlibDecoder::new(data);
    z.read_exact(&mut out).map_err(|e| match e.kind() {
        std::io::ErrorKind::UnexpectedEof => SHORT,
        _ => BROKEN,
    })?;
    // Lê até o fim do fluxo (o que também confere a soma do zlib): um
    // byte a mais é imagem maior do que o cabeçalho diz.
    let mut extra = Zeroizing::new([0u8; 1]);
    match z.read(&mut *extra) {
        Ok(0) => Ok(out),
        Ok(_) => Err(SHORT),
        Err(_) => Err(BROKEN),
    }
}

/// O preditor de Paeth do PNG: o vizinho (esquerda, cima ou diagonal) mais
/// perto de esquerda + cima − diagonal.
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let (pa, pb, pc) = (
        (p - i16::from(a)).abs(),
        (p - i16::from(b)).abs(),
        (p - i16::from(c)).abs(),
    );
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Os vizinhos que os filtros do PNG usam para o byte `x` de uma linha: o
/// do pixel à esquerda (`a`), o de cima (`b`) e o da diagonal (`c`).
fn neighbours(cur: &[u8], prev: Option<&[u8]>, x: usize, bpp: usize) -> (u8, u8, u8) {
    let a = if x >= bpp { cur[x - bpp] } else { 0 };
    let b = prev.map_or(0, |p| p[x]);
    let c = match prev {
        Some(p) if x >= bpp => p[x - bpp],
        _ => 0,
    };
    (a, b, c)
}

/// Desfaz os filtros de cada linha (nenhum, esquerda, cima, média ou
/// Paeth), devolvendo só os pixels (num buffer que se apaga ao sair de
/// cena, também quando uma linha é recusada no meio).
fn unfilter(raw: &[u8], header: Header) -> Result<Zeroizing<Vec<u8>>> {
    let (stride, bpp) = (header.stride(), header.channels);
    let mut out = Zeroizing::new(vec![0u8; stride * header.height as usize]);
    for (y, line) in raw.chunks_exact(stride + 1).enumerate() {
        let (filter, src) = (line[0], &line[1..]);
        if filter > 4 {
            return Err(ImageError::Damaged("filtro de linha desconhecido"));
        }
        let (done, todo) = out.split_at_mut(y * stride);
        let prev = y.checked_sub(1).map(|p| &done[p * stride..]);
        let cur = &mut todo[..stride];
        for x in 0..stride {
            let (a, b, c) = neighbours(cur, prev, x, bpp);
            let guess = match filter {
                0 => 0,
                1 => a,
                2 => b,
                // A média cabe em u8: (255 + 255) / 2.
                3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                _ => paeth(a, b, c),
            };
            cur[x] = src[x].wrapping_add(guess);
        }
    }
    Ok(out)
}

/// Acrescenta a `out` um bloco do PNG: tamanho, nome, dados e o CRC-32 do
/// nome com os dados. Os blocos que o app escreve ficam muito abaixo de
/// 2³¹−1 bytes, o teto do formato.
pub fn chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    let len = u32::try_from(data.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    let start = out.len();
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    let mut sum = Crc::new();
    sum.update(&out[start..]);
    out.extend_from_slice(&sum.sum().to_be_bytes());
}

/// Escreve a imagem como um PNG novo: assinatura, cabeçalho, um único
/// bloco de dados (cada linha com o filtro de Paeth, que comprime bem
/// fotos e desenhos) e o fim. A mesma imagem dá sempre os mesmos bytes.
/// Escrever na memória não falha; o erro existe só porque o compressor
/// devolve um `Result`.
pub fn encode(image: &Image) -> Result<Vec<u8>> {
    let header = image.header();
    let (stride, bpp) = (header.stride(), header.channels);
    // Do tamanho exato: as linhas filtradas são os pixels de outra forma,
    // e um buffer que cresce deixaria cópias sem apagar.
    let mut raw = Zeroizing::new(Vec::with_capacity(header.raw_len()));
    for (y, cur) in image.pixels.chunks_exact(stride).enumerate() {
        let prev = y
            .checked_sub(1)
            .map(|p| &image.pixels[p * stride..(p + 1) * stride]);
        raw.push(4);
        for x in 0..stride {
            let (a, b, c) = neighbours(cur, prev, x, bpp);
            raw.push(cur[x].wrapping_sub(paeth(a, b, c)));
        }
    }
    let mut data = Zeroizing::new(Vec::with_capacity(deflate_bound(raw.len())));
    let mut z = ZlibEncoder::new(&mut *data, Compression::new(6));
    z.write_all(&raw)
        .map_err(|_| ImageError::Damaged("a compressão falhou"))?;
    z.finish()
        .map_err(|_| ImageError::Damaged("a compressão falhou"))?;

    let mut out = Vec::with_capacity(data.len() + 64);
    out.extend_from_slice(&SIGNATURE);
    chunk(&mut out, *b"IHDR", &header.bytes());
    chunk(&mut out, *b"IDAT", &data);
    chunk(&mut out, *b"IEND", &[]);
    Ok(out)
}

/// O maior tamanho que o deflate pode dar para `n` bytes: mesmo dados que
/// não se comprimem só ganham cabeçalhos de bloco (5 bytes a cada 64 KiB
/// guardados como estão) e os 6 bytes do zlib. A folga de 1/16 cobre isso
/// com sobra, de modo que o buffer comprimido nunca precisa crescer.
fn deflate_bound(n: usize) -> usize {
    n + n / 16 + 64
}

/// Lê o PNG de forma estrita e o escreve de novo do zero: o que sai tem só
/// os pixels de quem entrou. A saída lida de novo dá a mesma saída.
pub fn sanitize(bytes: &[u8]) -> Result<Vec<u8>> {
    encode(&decode(bytes)?)
}

#[cfg(test)]
mod tests;
