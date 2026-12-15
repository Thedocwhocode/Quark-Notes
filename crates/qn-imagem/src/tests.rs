//! Testes da conferência de imagens: o que entra certo sai igual, e cada
//! jeito de montar um PNG fora da regra é recusado com o motivo.

use super::*;
use proptest::prelude::*;

/// Uma imagem de teste com um gradiente que exercita todos os filtros.
fn gradient(width: u32, height: u32, alpha: bool) -> Image {
    let channels = if alpha { 4 } else { 3 };
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            for c in 0..channels {
                pixels.push((x * 7 + y * 13 + c * 51) as u8);
            }
        }
    }
    Image::new(width, height, alpha, pixels).unwrap()
}

/// Comprime com zlib, como o PNG guarda os dados.
fn zlib(raw: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::new(6));
    z.write_all(raw).unwrap();
    z.finish().unwrap()
}

/// Um IHDR de 8 bits com estes lados, tipo de cor e entrelaçamento.
fn ihdr(width: u32, height: u32, color: u8, interlace: u8) -> Vec<u8> {
    let mut h = width.to_be_bytes().to_vec();
    h.extend_from_slice(&height.to_be_bytes());
    h.extend_from_slice(&[8, color, 0, 0, interlace]);
    h
}

/// Monta um PNG à mão com estes blocos, na ordem dada.
fn png(blocks: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut out = SIGNATURE.to_vec();
    for (kind, data) in blocks {
        chunk(&mut out, *kind, data);
    }
    out
}

/// Um PNG RGB de 2 × 2 válido, com dados crus dados (linhas com o byte de
/// filtro na frente).
fn small(raw: &[u8]) -> Vec<u8> {
    png(&[
        (*b"IHDR", ihdr(2, 2, 2, 0)),
        (*b"IDAT", zlib(raw)),
        (*b"IEND", vec![]),
    ])
}

#[test]
fn a_filled_image_is_one_colour_and_keeps_to_the_ceiling() {
    let image = Image::filled(3, 2, [1, 2, 3]).unwrap();
    assert_eq!(
        (image.width(), image.height(), image.has_alpha()),
        (3, 2, false)
    );
    assert_eq!(
        decode(&encode(&image).unwrap()).unwrap().pixels(),
        [1, 2, 3].repeat(6)
    );
    assert!(Image::filled(MAX_SIDE + 1, 1, [0, 0, 0]).is_none());
    // Refused before any pixel is set aside, however large the sides.
    assert!(Image::filled(u32::MAX, u32::MAX, [0, 0, 0]).is_none());
    assert!(Image::filled(0, 4, [0, 0, 0]).is_none());
}

#[test]
fn round_trip_keeps_the_pixels() {
    for (w, h, alpha) in [(1, 1, false), (3, 5, true), (17, 2, false), (64, 33, true)] {
        let image = gradient(w, h, alpha);
        let bytes = encode(&image).unwrap();
        assert_eq!(decode(&bytes).unwrap(), image);
        assert_eq!(
            sanitize(&bytes).unwrap(),
            bytes,
            "reler e reescrever dá o mesmo"
        );
    }
}

#[test]
fn every_filter_is_undone() {
    // Linha 1: pixels (10,20,30) e (40,50,60); linha 2: (11,22,33) e (44,55,66).
    let want = [10, 20, 30, 40, 50, 60, 11, 22, 33, 44, 55, 66];
    // Sem filtro na primeira linha; a segunda com cada um dos cinco.
    let first = [0, 10, 20, 30, 40, 50, 60];
    let second: [[u8; 7]; 5] = [
        [0, 11, 22, 33, 44, 55, 66],
        // Esquerda: o primeiro pixel não tem vizinho; o segundo subtrai o primeiro.
        [1, 11, 22, 33, 33, 33, 33],
        // Cima: subtrai a linha de cima.
        [2, 1, 2, 3, 4, 5, 6],
        // Média: (esquerda + cima) / 2.
        [
            3,
            6,
            12,
            18,
            44 - (11 + 40) / 2,
            55 - (22 + 50) / 2,
            66 - (33 + 60) / 2,
        ],
        // Paeth: com cima maior, o preditor escolhe o vizinho mais perto.
        [
            4,
            11 - 10,
            22 - 20,
            33 - 30,
            44 - paeth(11, 40, 10),
            55 - paeth(22, 50, 20),
            66 - paeth(33, 60, 30),
        ],
    ];
    for line in second {
        let raw: Vec<u8> = first.iter().chain(line.iter()).copied().collect();
        let image = decode(&small(&raw)).unwrap();
        assert_eq!(image.pixels(), want, "filtro {}", line[0]);
        assert!(!image.has_alpha());
        assert_eq!((image.width(), image.height()), (2, 2));
    }
}

#[test]
fn extra_blocks_are_dropped() {
    let raw = [0, 1, 2, 3, 4, 5, 6, 0, 7, 8, 9, 10, 11, 12];
    let bytes = png(&[
        (*b"IHDR", ihdr(2, 2, 2, 0)),
        (*b"tEXt", b"Comment\0segredo".to_vec()),
        (*b"eXIf", b"MM\0*local da foto".to_vec()),
        (*b"PLTE", vec![0, 0, 0]),
        (*b"IDAT", zlib(&raw)),
        (*b"tIME", vec![7, 234, 12, 15, 0, 0, 0]),
        (*b"IEND", vec![]),
    ]);
    let clean = sanitize(&bytes).unwrap();
    for hidden in [
        &b"segredo"[..],
        b"local",
        b"tEXt",
        b"eXIf",
        b"PLTE",
        b"tIME",
    ] {
        assert!(!clean.windows(hidden.len()).any(|w| w == hidden));
    }
    assert_eq!(decode(&clean).unwrap(), decode(&bytes).unwrap());
}

#[test]
fn split_data_is_read_in_order() {
    let raw = [0, 1, 2, 3, 4, 5, 6, 0, 7, 8, 9, 10, 11, 12];
    let z = zlib(&raw);
    let (a, b) = z.split_at(z.len() / 2);
    let bytes = png(&[
        (*b"IHDR", ihdr(2, 2, 2, 0)),
        (*b"IDAT", a.to_vec()),
        (*b"IDAT", b.to_vec()),
        (*b"IEND", vec![]),
    ]);
    assert_eq!(
        decode(&bytes).unwrap().pixels(),
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]
    );
}

/// O motivo de recusa de cada PNG montado fora da regra.
#[test]
fn malformed_files_are_refused() {
    let raw = [0u8, 1, 2, 3, 4, 5, 6, 0, 7, 8, 9, 10, 11, 12];
    let good = small(&raw);
    let end = || (*b"IEND", vec![]);
    let data = || (*b"IDAT", zlib(&raw));
    let damaged = |e: Result<Image>| matches!(e, Err(ImageError::Damaged(_)));
    let unsupported = |e: Result<Image>| matches!(e, Err(ImageError::Unsupported(_)));

    assert_eq!(decode(b"GIF89a"), Err(ImageError::NotPng));
    assert_eq!(decode(&[]), Err(ImageError::NotPng));
    assert!(damaged(decode(&SIGNATURE)));

    // Um byte trocado no meio quebra o CRC do bloco.
    let mut flipped = good.clone();
    let at = flipped.len() - 20;
    flipped[at] ^= 1;
    assert!(damaged(decode(&flipped)));

    // Cortado no meio de um bloco.
    assert!(damaged(decode(&good[..good.len() - 5])));
    // Sem o fim.
    assert!(damaged(decode(&png(&[
        (*b"IHDR", ihdr(2, 2, 2, 0)),
        data()
    ]))));
    // Bytes escondidos depois do fim.
    let mut tail = good;
    tail.extend_from_slice(b"<script>");
    assert!(damaged(decode(&tail)));
    // O cabeçalho não vem primeiro, ou vem duas vezes.
    assert!(damaged(decode(&png(&[
        data(),
        (*b"IHDR", ihdr(2, 2, 2, 0)),
        end()
    ]))));
    assert!(damaged(decode(&png(&[
        (*b"IHDR", ihdr(2, 2, 2, 0)),
        (*b"IHDR", ihdr(2, 2, 2, 0)),
        data(),
        end()
    ]))));
    // Sem dados.
    assert!(damaged(decode(&png(&[
        (*b"IHDR", ihdr(2, 2, 2, 0)),
        end()
    ]))));
    // Dados partidos por outro bloco.
    let z = zlib(&raw);
    let (a, b) = z.split_at(z.len() / 2);
    assert!(damaged(decode(&png(&[
        (*b"IHDR", ihdr(2, 2, 2, 0)),
        (*b"IDAT", a.to_vec()),
        (*b"tEXt", b"x\0y".to_vec()),
        (*b"IDAT", b.to_vec()),
        end()
    ]))));
    // Um bloco essencial que o app não conhece, e um nome fora da regra.
    let with_block =
        |kind: [u8; 4]| png(&[(*b"IHDR", ihdr(2, 2, 2, 0)), (kind, vec![]), data(), end()]);
    assert!(unsupported(decode(&with_block(*b"ABCD"))));
    assert!(damaged(decode(&with_block(*b"abcd"))));
    assert!(damaged(decode(&with_block(*b"a1cD"))));
    // Transparência por cor-chave mudaria os pixels: recusada.
    assert!(unsupported(decode(&with_block(*b"tRNS"))));
    // Um fim com dados escondidos dentro dele.
    assert!(damaged(decode(&png(&[
        (*b"IHDR", ihdr(2, 2, 2, 0)),
        data(),
        (*b"IEND", b"<script>".to_vec()),
    ]))));

    // Tipos que o app não guarda.
    for color in [0, 3, 4] {
        assert!(unsupported(decode(&png(&[
            (*b"IHDR", ihdr(2, 2, color, 0)),
            data(),
            end()
        ]))));
    }
    assert!(damaged(decode(&png(&[
        (*b"IHDR", ihdr(2, 2, 5, 0)),
        data(),
        end()
    ]))));
    assert!(unsupported(decode(&png(&[
        (*b"IHDR", ihdr(2, 2, 2, 1)),
        data(),
        end()
    ]))));
    let mut sixteen = ihdr(2, 2, 2, 0);
    sixteen[8] = 16;
    assert!(unsupported(decode(&png(&[
        (*b"IHDR", sixteen),
        data(),
        end()
    ]))));
    let mut method = ihdr(2, 2, 2, 0);
    method[10] = 1;
    assert!(damaged(decode(&png(&[(*b"IHDR", method), data(), end()]))));
    assert!(damaged(decode(&png(&[
        (*b"IHDR", vec![0; 12]),
        data(),
        end()
    ]))));

    // Lados zero ou acima do teto.
    assert!(damaged(decode(&png(&[
        (*b"IHDR", ihdr(0, 2, 2, 0)),
        data(),
        end()
    ]))));
    assert_eq!(
        decode(&png(&[
            (*b"IHDR", ihdr(MAX_SIDE + 1, 1, 2, 0)),
            data(),
            end()
        ])),
        Err(ImageError::TooLarge)
    );

    // Filtro de linha que não existe.
    let mut bad_filter = raw;
    bad_filter[7] = 5;
    assert!(damaged(decode(&small(&bad_filter))));
    // Dados curtos ou longos demais para o cabeçalho.
    let size = Err(ImageError::Damaged("os dados não têm o tamanho da imagem"));
    assert_eq!(decode(&small(&raw[..10])), size);
    assert_eq!(decode(&small(&[raw.as_slice(), &[0]].concat())), size);
    // A soma do zlib no fim do fluxo é conferida, mesmo com o tamanho certo.
    let mut sum_off = zlib(&raw);
    let last = sum_off.len() - 1;
    sum_off[last] ^= 1;
    assert_eq!(
        decode(&png(&[
            (*b"IHDR", ihdr(2, 2, 2, 0)),
            (*b"IDAT", sum_off),
            end()
        ])),
        Err(ImageError::Damaged("compressão inválida"))
    );
    // Compressão que não é zlib.
    assert!(damaged(decode(&png(&[
        (*b"IHDR", ihdr(2, 2, 2, 0)),
        (*b"IDAT", raw.to_vec()),
        end()
    ]))));
}

#[test]
fn a_compression_bomb_stops_at_the_expected_size() {
    // Um pixel no cabeçalho, 64 MiB de zeros nos dados: a leitura para no
    // quinto byte e recusa, sem descomprimir o resto.
    let bomb = vec![0u8; 64 * 1024 * 1024];
    let bytes = png(&[
        (*b"IHDR", ihdr(1, 1, 2, 0)),
        (*b"IDAT", zlib(&bomb)),
        (*b"IEND", vec![]),
    ]);
    assert!(bytes.len() < 200 * 1024);
    assert!(matches!(decode(&bytes), Err(ImageError::Damaged(_))));
}

#[test]
fn the_compressed_buffer_never_has_to_grow() {
    // Ruído não se comprime: é o pior caso do deflate. O tamanho reservado
    // de antemão (deflate_bound) precisa caber o resultado, para o buffer
    // não crescer e deixar uma cópia sem apagar.
    let mut seed = 0x9e37_79b9_u32;
    let pixels: Vec<u8> = (0..300 * 200 * 4)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as u8
        })
        .collect();
    let image = Image::new(300, 200, true, pixels).unwrap();
    let raw_len = image.header().raw_len();
    let bytes = encode(&image).unwrap();
    // Assinatura, cabeçalho (25), moldura do bloco de dados (12) e fim (12).
    let data_len = bytes.len() - SIGNATURE.len() - 25 - 12 - 12;
    assert!(data_len > raw_len, "o ruído não devia comprimir");
    assert!(data_len <= deflate_bound(raw_len));
}

#[test]
fn files_over_the_limit_are_refused_before_reading() {
    let mut big = SIGNATURE.to_vec();
    big.resize(MAX_FILE_BYTES + 1, 0);
    assert_eq!(decode(&big), Err(ImageError::TooLarge));
}

#[test]
fn image_new_checks_the_size() {
    assert!(Image::new(2, 2, false, vec![0; 12]).is_some());
    assert!(Image::new(2, 2, true, vec![0; 12]).is_none());
    assert!(Image::new(0, 2, false, vec![]).is_none());
    assert!(Image::new(MAX_SIDE + 1, 1, false, vec![0; (MAX_SIDE as usize + 1) * 3]).is_none());
}

proptest! {
    /// Qualquer imagem dentro do teto sai igual depois de escrita e lida.
    #[test]
    fn any_image_round_trips(
        w in 1u32..24,
        h in 1u32..24,
        alpha in any::<bool>(),
        seed in any::<u64>(),
    ) {
        let channels = if alpha { 4 } else { 3 };
        let mut state = seed | 1;
        let pixels: Vec<u8> = (0..(w * h) as usize * channels)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect();
        let image = Image::new(w, h, alpha, pixels).unwrap();
        let bytes = encode(&image).unwrap();
        prop_assert_eq!(decode(&bytes).unwrap(), image);
        // O que o app escreve já está na forma limpa: outro aparelho que
        // confere se a cópia recebida é igual à reescrita sempre a aceita.
        prop_assert_eq!(sanitize(&bytes).unwrap(), bytes);
    }

    /// Trocar bytes de um PNG válido nunca derruba a leitura, e o que ela
    /// ainda aceitar sai reescrito do mesmo jeito na segunda vez.
    #[test]
    fn mutated_files_never_panic(
        flips in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..8),
    ) {
        let mut bytes = encode(&gradient(9, 7, true)).unwrap();
        for (at, value) in flips {
            let i = at % bytes.len();
            bytes[i] = value;
        }
        if let Ok(clean) = sanitize(&bytes) {
            prop_assert_eq!(sanitize(&clean).unwrap(), clean);
        }
    }
}
