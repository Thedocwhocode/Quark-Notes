//! Gerador de QR code do Quark Notes (fase 13, entrega 6).
//!
//! De um link ou de um texto, monta o QR code no próprio aparelho e o
//! entrega em SVG (para a prévia, a cópia e o arquivo) ou em PNG (para a
//! cópia como imagem e o arquivo). Nada sai do computador e nada fica
//! guardado: a mesma entrada dá sempre o mesmo desenho.
//!
//! Quem monta a matriz de quadradinhos é o `qrcodegen` (MIT, sem
//! dependências). O SVG e o PNG são escritos aqui, em poucas linhas, para
//! não trazer uma biblioteca de imagem inteira por um desenho em preto e
//! branco.
//!
//! Analogia: o `qrcodegen` é quem pinta o tabuleiro de xadrez; este crate
//! só tira a foto (PNG) ou faz a planta (SVG) do tabuleiro pronto.

use std::fmt::Write as _;

use qrcodegen::{QrCode, QrCodeEcc};

/// Margem branca em volta do desenho, em módulos. Quatro é o mínimo que a
/// norma pede para um leitor achar o código sem confundir com o fundo.
pub const BORDER: usize = 4;

/// Maior texto aceito, em bytes: o que cabe no maior QR code (versão 40)
/// com a correção mais baixa. Acima disso nenhum QR code comporta.
pub const MAX_BYTES: usize = 2953;

/// Lado que o PNG busca, em pixels: o tamanho de cada módulo é escolhido para
/// a imagem chegar a isto, nítida para imprimir ou colar numa apresentação.
/// Um código pequeno fica abaixo, porque cada módulo para em [`PNG_MAX_SCALE`].
const PNG_TARGET_SIDE: usize = 512;

/// Lado máximo de cada módulo no PNG, em pixels.
const PNG_MAX_SCALE: usize = 16;

/// Quanto do código pode se perder (sujeira, dobra, um logo por cima) e o
/// leitor ainda o lê. Mais correção deixa o desenho mais denso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Cerca de 7% recuperável.
    Low,
    /// Cerca de 15% recuperável; o padrão do app.
    Medium,
    /// Cerca de 25% recuperável.
    Quartile,
    /// Cerca de 30% recuperável.
    High,
}

impl Level {
    /// O nível com o nome que a tela manda ("low", "medium", "quartile",
    /// "high"), ou `None` para um nome desconhecido.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "quartile" => Some(Self::Quartile),
            "high" => Some(Self::High),
            _ => None,
        }
    }

    /// O nível equivalente do `qrcodegen`.
    fn ecc(self) -> QrCodeEcc {
        match self {
            Self::Low => QrCodeEcc::Low,
            Self::Medium => QrCodeEcc::Medium,
            Self::Quartile => QrCodeEcc::Quartile,
            Self::High => QrCodeEcc::High,
        }
    }
}

/// Por que um texto não virou QR code.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QrError {
    /// O texto está vazio (ou só tem espaços): um QR code dele não leva a nada.
    #[error("empty text")]
    Empty,
    /// O texto não cabe num QR code com o nível de correção escolhido.
    #[error("text too long for a QR code")]
    TooLong,
}

/// Um QR code pronto: o lado em módulos e quais módulos são escuros, linha
/// por linha, sem a margem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Qr {
    size: usize,
    dark: Vec<bool>,
}

impl Qr {
    /// Monta o QR code de `text` com a correção `level`. O texto vai como
    /// está, sem cortar espaços nem trocar letras, porque quem lê precisa
    /// receber exatamente o que foi escrito.
    pub fn new(text: &str, level: Level) -> Result<Self, QrError> {
        if text.trim().is_empty() {
            return Err(QrError::Empty);
        }
        // Barra antes de chamar o gerador, que tentaria todas as versões
        // até desistir: um texto colado por engano pode ter megabytes.
        if text.len() > MAX_BYTES {
            return Err(QrError::TooLong);
        }
        let code = QrCode::encode_text(text, level.ecc()).map_err(|_| QrError::TooLong)?;
        // O lado vai de 21 a 177, sempre positivo.
        let side = code.size();
        let size = usize::try_from(side).unwrap_or(0);
        let dark = (0..side)
            .flat_map(|y| (0..side).map(move |x| (x, y)))
            .map(|(x, y)| code.get_module(x, y))
            .collect();
        Ok(Self { size, dark })
    }

    /// Lado do código em módulos, sem a margem.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Lado do desenho com a margem dos dois lados, em módulos.
    pub fn side(&self) -> usize {
        self.size + 2 * BORDER
    }

    /// Se o módulo na coluna `x` e linha `y` do desenho (contando a margem)
    /// é escuro. A margem é sempre clara.
    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        let (Some(cx), Some(cy)) = (x.checked_sub(BORDER), y.checked_sub(BORDER)) else {
            return false;
        };
        cx < self.size && cy < self.size && self.dark[cy * self.size + cx]
    }

    /// O desenho em SVG: um fundo branco e um único caminho preto, em que
    /// cada trecho seguido de módulos escuros numa linha vira um retângulo.
    /// Juntar os trechos deixa o arquivo várias vezes menor do que um
    /// quadrado por módulo. `crispEdges` evita a costura clara entre
    /// quadrados vizinhos em qualquer ampliação.
    pub fn svg(&self) -> String {
        let side = self.side();
        let mut path = String::new();
        for y in 0..side {
            let mut x = 0;
            while x < side {
                if !self.is_dark(x, y) {
                    x += 1;
                    continue;
                }
                let start = x;
                while x < side && self.is_dark(x, y) {
                    x += 1;
                }
                // Escrever numa String nunca falha.
                let _ = write!(path, "M{start},{y}h{}v1H{start}z", x - start);
            }
        }
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {side} {side}\" \
             shape-rendering=\"crispEdges\"><rect width=\"{side}\" height=\"{side}\" \
             fill=\"#fff\"/><path fill=\"#000\" d=\"{path}\"/></svg>"
        )
    }

    /// Pixels por módulo no PNG: o menor tamanho inteiro que leva o lado da
    /// imagem a [`PNG_TARGET_SIDE`], até [`PNG_MAX_SCALE`].
    pub fn png_scale(&self) -> usize {
        PNG_TARGET_SIDE
            .div_ceil(self.side())
            .clamp(1, PNG_MAX_SCALE)
    }

    /// O desenho em PNG, em tons de cinza com um bit por pixel (0 é preto,
    /// 1 é branco), cada módulo com [`Qr::png_scale`] pixels de lado.
    ///
    /// Os dados vão em blocos "guardados" do deflate, sem compressão: a
    /// imagem já é pequena (dezenas de KB, porque um pixel ocupa um bit) e
    /// assim o codificador cabe em poucas linhas fáceis de conferir.
    pub fn png(&self) -> Vec<u8> {
        let scale = self.png_scale();
        let width = self.side() * scale;
        let row_bytes = width.div_ceil(8);
        // Cada linha começa com o byte de filtro 0 ("nenhum").
        let mut raw = Vec::with_capacity(width * (row_bytes + 1));
        for py in 0..width {
            raw.push(0);
            let mut row = vec![0u8; row_bytes];
            for px in 0..width {
                if !self.is_dark(px / scale, py / scale) {
                    row[px / 8] |= 0x80 >> (px % 8);
                }
            }
            raw.extend_from_slice(&row);
        }
        // O lado vai até 185 módulos vezes 16 pixels: cabe em u32 com folga.
        let side = u32::try_from(width).unwrap_or(u32::MAX);
        let mut header = Vec::with_capacity(13);
        header.extend_from_slice(&side.to_be_bytes());
        header.extend_from_slice(&side.to_be_bytes());
        // Um bit por pixel, tons de cinza, deflate, filtro padrão, sem entrelaçar.
        header.extend_from_slice(&[1, 0, 0, 0, 0]);

        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        chunk(&mut out, *b"IHDR", &header);
        chunk(&mut out, *b"IDAT", &zlib_stored(&raw));
        chunk(&mut out, *b"IEND", &[]);
        out
    }
}

/// Acrescenta a `out` um bloco do PNG: tamanho, tipo, dados e o CRC-32 do
/// tipo com os dados.
fn chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    // Um bloco do PNG tem no máximo 2³¹−1 bytes; os nossos ficam abaixo de 1 MB.
    let len = u32::try_from(data.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    let start = out.len();
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// `data` no formato zlib com blocos "guardados" do deflate (sem
/// compressão), de até 65 535 bytes cada, e o Adler-32 no fim.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    const BLOCK: usize = 0xFFFF;
    // 0x78 0x01: deflate com janela de 32 KB, sem dicionário; o par é
    // múltiplo de 31, como o zlib exige.
    let mut out = Vec::with_capacity(data.len() + data.len() / BLOCK * 5 + 11);
    out.extend_from_slice(&[0x78, 0x01]);
    let mut blocks = data.chunks(BLOCK).peekable();
    if blocks.peek().is_none() {
        // Nada a guardar: um único bloco final e vazio.
        out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(block) = blocks.next() {
        let last = blocks.peek().is_none();
        out.push(u8::from(last));
        // `chunks(BLOCK)` garante que cabe em 16 bits.
        let len = u16::try_from(block.len()).unwrap_or(u16::MAX);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// O CRC-32 do PNG (polinômio 0xEDB88320, o mesmo do zip), bit a bit. Os
/// arquivos são pequenos, então a tabela de 1 KB não compensa. Público
/// porque a planilha da matriz de extração (`qn_core`) monta um zip.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// O Adler-32 do zlib: duas somas módulo 65 521.
fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lê o PNG que [`Qr::png`] escreve, conferindo cada CRC e o Adler-32,
    /// e devolve o lado e os pixels (true = preto).
    fn decode_png(png: &[u8]) -> (usize, Vec<bool>) {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let mut at = 8;
        let (mut side, mut idat) = (0, Vec::new());
        loop {
            let len = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
            let kind = &png[at + 4..at + 8];
            let data = &png[at + 8..at + 8 + len];
            let crc = u32::from_be_bytes(png[at + 8 + len..at + 12 + len].try_into().unwrap());
            assert_eq!(crc, crc32(&png[at + 4..at + 8 + len]), "CRC of {kind:?}");
            match kind {
                b"IHDR" => {
                    side = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
                    assert_eq!(&data[4..8], &data[..4], "square");
                    assert_eq!(&data[8..], &[1, 0, 0, 0, 0]);
                }
                b"IDAT" => idat.extend_from_slice(data),
                b"IEND" => break,
                other => panic!("unexpected chunk {other:?}"),
            }
            at += 12 + len;
        }
        assert_eq!(at + 12, png.len(), "nothing after IEND");
        // zlib com blocos guardados.
        assert_eq!(&idat[..2], &[0x78, 0x01]);
        assert_eq!(u16::from_be_bytes([idat[0], idat[1]]) % 31, 0);
        let mut raw = Vec::new();
        let mut i = 2;
        loop {
            let last = idat[i] == 1;
            assert!(idat[i] <= 1, "stored block header");
            let len = u16::from_le_bytes([idat[i + 1], idat[i + 2]]);
            let nlen = u16::from_le_bytes([idat[i + 3], idat[i + 4]]);
            assert_eq!(len, !nlen);
            raw.extend_from_slice(&idat[i + 5..i + 5 + len as usize]);
            i += 5 + len as usize;
            if last {
                break;
            }
        }
        let adler = u32::from_be_bytes(idat[i..i + 4].try_into().unwrap());
        assert_eq!(adler, adler32(&raw));
        assert_eq!(i + 4, idat.len());
        let row = side.div_ceil(8) + 1;
        assert_eq!(raw.len(), side * row);
        let pixels = (0..side)
            .flat_map(|y| (0..side).map(move |x| (x, y)))
            .map(|(x, y)| {
                assert_eq!(raw[y * row], 0, "filter byte");
                raw[y * row + 1 + x / 8] & (0x80 >> (x % 8)) == 0
            })
            .collect();
        (side, pixels)
    }

    #[test]
    fn crc_and_adler_match_known_values() {
        // Valores de referência do zlib para "123456789".
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(adler32(b"123456789"), 0x091E_01DE);
        assert_eq!(crc32(b""), 0);
        assert_eq!(adler32(b""), 1);
    }

    #[test]
    fn empty_and_blank_text_is_refused() {
        assert_eq!(Qr::new("", Level::Medium), Err(QrError::Empty));
        assert_eq!(Qr::new(" \n\t", Level::Medium), Err(QrError::Empty));
    }

    #[test]
    fn text_past_the_largest_code_is_refused() {
        // Cabe no limite com correção baixa, mas não com a alta.
        let full = "a".repeat(MAX_BYTES);
        assert!(Qr::new(&full, Level::Low).is_ok());
        assert_eq!(Qr::new(&full, Level::High), Err(QrError::TooLong));
        let over = "a".repeat(MAX_BYTES + 1);
        assert_eq!(Qr::new(&over, Level::Low), Err(QrError::TooLong));
        // Um texto colado por engano é barrado sem chegar ao gerador.
        assert_eq!(
            Qr::new(&"x".repeat(5_000_000), Level::Low),
            Err(QrError::TooLong)
        );
    }

    #[test]
    fn a_short_link_makes_a_small_code_and_more_correction_a_denser_one() {
        let low = Qr::new("https://example.org", Level::Low).unwrap();
        assert_eq!(low.size(), 25, "version 2");
        let high = Qr::new("https://example.org", Level::High).unwrap();
        assert!(high.size() > low.size());
        // A margem é clara e os três quadrados de canto aparecem.
        assert!(!low.is_dark(0, 0));
        assert!(!low.is_dark(BORDER - 1, BORDER));
        assert!(low.is_dark(BORDER, BORDER));
        assert!(low.is_dark(BORDER + low.size() - 1, BORDER));
        assert!(low.is_dark(BORDER, BORDER + low.size() - 1));
        assert!(!low.is_dark(low.side() - 1, low.side() - 1));
        assert!(!low.is_dark(usize::MAX, 0));
    }

    #[test]
    fn the_same_text_always_gives_the_same_drawing() {
        let a = Qr::new("Olá, 世界 ✓", Level::Medium).unwrap();
        let b = Qr::new("Olá, 世界 ✓", Level::Medium).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.svg(), b.svg());
        assert_eq!(a.png(), b.png());
        assert_ne!(a, Qr::new("Olá, 世界", Level::Medium).unwrap());
    }

    #[test]
    fn the_svg_covers_exactly_the_dark_modules() {
        let qr = Qr::new("https://quark.notes/x?a=1&b=<2>", Level::Quartile).unwrap();
        let svg = qr.svg();
        let side = qr.side();
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(svg.contains(&format!("viewBox=\"0 0 {side} {side}\"")));
        // O texto não vai para dentro do SVG: nada de `<` ou `&` vindos dele.
        assert!(!svg.contains("<2>") && !svg.contains("&b"));
        // Refaz a grade a partir dos retângulos do caminho.
        let d = svg.split("d=\"").nth(1).unwrap().split('"').next().unwrap();
        let mut grid = vec![false; side * side];
        for rect in d.split('M').filter(|r| !r.is_empty()) {
            let (xy, rest) = rect.split_once('h').unwrap();
            let (x, y) = xy.split_once(',').unwrap();
            let (x, y): (usize, usize) = (x.parse().unwrap(), y.parse().unwrap());
            let w: usize = rest.split_once('v').unwrap().0.parse().unwrap();
            assert!(w > 0);
            for cx in x..x + w {
                assert!(!grid[y * side + cx], "overlap at {cx},{y}");
                grid[y * side + cx] = true;
            }
        }
        for y in 0..side {
            for x in 0..side {
                assert_eq!(grid[y * side + x], qr.is_dark(x, y), "module {x},{y}");
            }
        }
    }

    #[test]
    fn the_png_is_valid_and_matches_the_modules() {
        for (text, level) in [
            ("a", Level::Low),
            ("https://example.org/artigo", Level::High),
        ] {
            let qr = Qr::new(text, level).unwrap();
            let scale = qr.png_scale();
            let (side, pixels) = decode_png(&qr.png());
            assert_eq!(side, qr.side() * scale);
            assert!(side >= PNG_TARGET_SIDE || scale == PNG_MAX_SCALE);
            for py in 0..side {
                for px in 0..side {
                    assert_eq!(pixels[py * side + px], qr.is_dark(px / scale, py / scale));
                }
            }
        }
    }

    #[test]
    fn the_largest_code_still_makes_a_png_that_crosses_block_boundaries() {
        let qr = Qr::new(&"z".repeat(MAX_BYTES), Level::Low).unwrap();
        assert_eq!(qr.size(), 177, "version 40");
        // 185 módulos vezes 3 pixels: 555 de lado, cerca de 39 KB de dados,
        // que ainda cabem em um bloco; 16 pixels no menor código também.
        assert_eq!(qr.png_scale(), 3);
        let (side, _) = decode_png(&qr.png());
        assert_eq!(side, 555);
        // Mais de 65 535 bytes passam por vários blocos guardados.
        let big: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let z = zlib_stored(&big);
        assert_eq!(z.len(), 2 + big.len() + 4 * 5 + 4);
        assert_eq!(z[2], 0, "first block is not the last");
        assert_eq!(
            zlib_stored(&[]),
            vec![0x78, 0x01, 1, 0, 0, 0xFF, 0xFF, 0, 0, 0, 1]
        );
    }

    #[test]
    fn level_names_are_the_ones_the_screen_sends() {
        assert_eq!(Level::from_name("low"), Some(Level::Low));
        assert_eq!(Level::from_name("medium"), Some(Level::Medium));
        assert_eq!(Level::from_name("quartile"), Some(Level::Quartile));
        assert_eq!(Level::from_name("high"), Some(Level::High));
        assert_eq!(Level::from_name("High"), None);
    }
}
