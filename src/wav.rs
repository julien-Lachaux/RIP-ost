//! Lecture des WAV de l'utilisateur : wavetables et samples. Le fichier peut venir d'internet : rien n'est cru sur parole, et rien n'est alloué
//! avant d'avoir vérifié les tailles.

/// Taille d'une trame dans les wavetables de Serum.
pub const FRAME_LEN: usize = 2048;
pub const MAX_FRAMES: usize = 256;
/// Le plus gros fichier utile (256 trames, stéréo, 32 bits) pèse 4 Mio ; le reste est une marge pour les métadonnées.
pub const MAX_FILE_LEN: u64 = 8 * 1024 * 1024;

const PCM: u16 = 1;
const FLOAT: u16 = 3;
const EXTENSIBLE: u16 = 0xFFFE;

/// Un sample stéréo de 32 bits à 48 kHz peut durer 52 secondes.
pub const MAX_SAMPLE_FILE_LEN: u64 = 20_000_000;

/// Format et données, tailles vérifiées.
struct Wav<'a> {
    format: Format,
    data: &'a [u8],
    /// Bloc propre à Serum.
    clm: Option<&'a [u8]>,
}

fn read(bytes: &[u8]) -> Result<Wav<'_>, &'static str> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("ce n'est pas un fichier WAV");
    }
    let (mut format, mut data, mut clm) = (None, None, None);
    let mut rest = &bytes[12..];
    while rest.len() >= 8 {
        let size = u32::from_le_bytes([rest[4], rest[5], rest[6], rest[7]]) as usize;
        let Some(body) = rest[8..].get(..size) else {
            break;
        };
        match &rest[..4] {
            b"fmt " => format = Some(read_format(body)?),
            b"data" => data = Some(body),
            b"clm " => clm = Some(body),
            _ => {}
        }
        // Les blocs sont alignés sur deux octets.
        rest = rest[8 + size..].get(size % 2..).unwrap_or_default();
    }
    let (Some(format), Some(data)) = (format, data) else {
        return Err("WAV incomplet : le format ou les données manquent");
    };
    Ok(Wav { format, data, clm })
}

/// Rend les trames bout à bout, sans dépasser l'amplitude 1. D'un fichier stéréo, seul le canal gauche est lu.
pub fn parse(bytes: &[u8]) -> Result<Vec<f32>, &'static str> {
    let Wav { format, data, clm } = read(bytes)?;
    if let Some(clm) = clm {
        check_serum_frame_len(clm)?;
    }
    let block = format.width * format.channels;
    let samples = data.len() / block;
    if samples == 0 || data.len() % block != 0 || samples % FRAME_LEN != 0 {
        return Err("la longueur n'est pas un multiple de 2048 échantillons");
    }
    if samples / FRAME_LEN > MAX_FRAMES {
        return Err("plus de 256 trames");
    }
    let mut out: Vec<f32> = data.chunks_exact(block).map(format.decode).collect();
    limit(&mut out)?;
    Ok(out)
}

/// Rend les échantillons stéréo d'un sample et sa fréquence, sans dépasser l'amplitude 1.
pub fn parse_sample(bytes: &[u8]) -> Result<(Vec<[f32; 2]>, f32), &'static str> {
    let Wav { format, data, .. } = read(bytes)?;
    let block = format.width * format.channels;
    if data.is_empty() || data.len() % block != 0 {
        return Err("les données sont vides ou tronquées");
    }
    if !(1_000..=768_000).contains(&format.rate) {
        return Err("fréquence d'échantillonnage hors limites");
    }
    // Le dernier canal est aussi le premier d'un fichier mono.
    let right = block - format.width;
    let mut out: Vec<[f32; 2]> = data
        .chunks_exact(block)
        .map(|b| [(format.decode)(b), (format.decode)(&b[right..])])
        .collect();
    limit(out.as_flattened_mut())?;
    Ok((out, format.rate as f32))
}

/// Refuse les valeurs non finies et ramène l'amplitude à 1 au plus.
fn limit(samples: &mut [f32]) -> Result<(), &'static str> {
    if samples.iter().any(|s| !s.is_finite()) {
        return Err("le fichier contient des valeurs non finies");
    }
    let peak = samples.iter().fold(1.0f32, |peak, s| peak.max(s.abs()));
    for s in samples {
        *s /= peak;
    }
    Ok(())
}

/// WAV mono en flottants 32 bits, avec le bloc `clm ` qui annonce des trames de 2048 à Serum et à ceux qui le lisent.
pub fn encode(samples: &[f32]) -> Vec<u8> {
    let data_len = samples.len() as u32 * 4;
    let mut out = Vec::with_capacity(samples.len() * 4 + 78);
    out.extend(b"RIFF");
    out.extend((data_len + 70).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(FLOAT.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(44_100u32.to_le_bytes());
    out.extend(176_400u32.to_le_bytes());
    out.extend(4u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend(b"clm ");
    out.extend(26u32.to_le_bytes());
    out.extend(b"<!>2048 10000000 wavetable");
    out.extend(b"data");
    out.extend(data_len.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

type Decode = fn(&[u8]) -> f32;

struct Format {
    /// Décodeur du premier canal d'un bloc.
    decode: Decode,
    /// Octets par échantillon.
    width: usize,
    channels: usize,
    /// Fréquence d'échantillonnage annoncée, non vérifiée.
    rate: u32,
}

fn read_format(fmt: &[u8]) -> Result<Format, &'static str> {
    let u16_at = |i: usize| {
        fmt.get(i..i + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .ok_or("en-tête de format trop court")
    };
    let channels = u16_at(2)?;
    let bits = u16_at(14)?;
    let tag = match u16_at(0)? {
        // Le vrai format est au début du GUID de l'en-tête étendu.
        EXTENSIBLE => u16_at(24)?,
        tag => tag,
    };
    if !(1..=2).contains(&channels) {
        return Err("seuls les WAV mono et stéréo sont acceptés");
    }
    let decode: Decode = match (tag, bits) {
        (PCM, 16) => |b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0,
        (PCM, 24) => |b| i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / 2_147_483_648.0,
        (PCM, 32) => |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
        (FLOAT, 32) => |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        _ => return Err("format accepté : PCM 16, 24 ou 32 bits, ou flottant 32 bits"),
    };
    Ok(Format {
        decode,
        width: usize::from(bits / 8),
        channels: usize::from(channels),
        rate: u32::from(u16_at(4)?) | u32::from(u16_at(6)?) << 16,
    })
}

/// Serum écrit un bloc `clm ` qui commence par `<!>2048 `. Une autre taille annoncée donnerait un découpage faux.
fn check_serum_frame_len(clm: &[u8]) -> Result<(), &'static str> {
    let Some(text) = clm.strip_prefix(b"<!>") else {
        return Ok(());
    };
    let digits = text.iter().take_while(|b| b.is_ascii_digit()).count();
    if &text[..digits] == b"2048" {
        Ok(())
    } else {
        Err("seules les trames de 2048 échantillons sont acceptées")
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut c = id.to_vec();
        c.extend((body.len() as u32).to_le_bytes());
        c.extend(body);
        if body.len() % 2 == 1 {
            c.push(0);
        }
        c
    }

    fn fmt(tag: u16, channels: u16, bits: u16) -> Vec<u8> {
        let block = channels * bits / 8;
        let mut f = Vec::new();
        f.extend(tag.to_le_bytes());
        f.extend(channels.to_le_bytes());
        f.extend(44_100u32.to_le_bytes());
        f.extend((44_100 * u32::from(block)).to_le_bytes());
        f.extend(block.to_le_bytes());
        f.extend(bits.to_le_bytes());
        f
    }

    fn riff(chunks: &[Vec<u8>]) -> Vec<u8> {
        let body = chunks.concat();
        let mut w = b"RIFF".to_vec();
        w.extend((body.len() as u32 + 4).to_le_bytes());
        w.extend(b"WAVE");
        w.extend(body);
        w
    }

    /// WAV mono en flottants 32 bits.
    pub fn float_wav(samples: &[f32]) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        riff(&[chunk(b"fmt ", &fmt(FLOAT, 1, 32)), chunk(b"data", &data)])
    }

    fn wav(tag: u16, channels: u16, bits: u16, block: &[u8], blocks: usize) -> Vec<u8> {
        riff(&[
            chunk(b"fmt ", &fmt(tag, channels, bits)),
            chunk(b"data", &block.repeat(blocks)),
        ])
    }

    #[test]
    fn lit_les_formats_courants() {
        let half = 0.5f32.to_le_bytes();
        for (tag, bits, sample) in [
            (PCM, 16, &[0x00, 0x40][..]),
            (PCM, 24, &[0x00, 0x00, 0x40]),
            (PCM, 32, &[0x00, 0x00, 0x00, 0x40]),
            (FLOAT, 32, &half),
        ] {
            let out = parse(&wav(tag, 1, bits, sample, 2 * FRAME_LEN)).unwrap();
            assert_eq!(out, vec![0.5; 2 * FRAME_LEN], "{tag} {bits}");
        }
    }

    #[test]
    fn garde_le_canal_gauche_d_un_fichier_stereo() {
        let out = parse(&wav(PCM, 2, 16, &[0x00, 0xC0, 0x00, 0x40], FRAME_LEN)).unwrap();
        assert_eq!(out, vec![-0.5; FRAME_LEN]);
    }

    #[test]
    fn lit_l_en_tete_etendu_et_saute_les_blocs_inconnus() {
        let mut f = fmt(EXTENSIBLE, 1, 16);
        f.extend([22, 0, 16, 0, 4, 0, 0, 0]);
        f.extend(PCM.to_le_bytes());
        f.extend([0; 14]);
        let w = riff(&[
            chunk(b"fmt ", &f),
            chunk(b"LIST", &[1, 2, 3]),
            chunk(b"clm ", b"<!>2048 10000000 wavetable"),
            chunk(b"data", &[0x00, 0x40].repeat(FRAME_LEN)),
        ]);
        assert_eq!(parse(&w).unwrap(), vec![0.5; FRAME_LEN]);
    }

    #[test]
    fn relit_ce_qu_il_ecrit() {
        let samples: Vec<f32> = (0..2 * FRAME_LEN).map(|i| i as f32 / 4096.0).collect();
        let bytes = encode(&samples);
        let riff_len = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        assert_eq!(riff_len as usize + 8, bytes.len());
        assert_eq!(parse(&bytes).unwrap(), samples);
    }

    #[test]
    fn refuse_une_autre_taille_de_trame() {
        let w = riff(&[
            chunk(b"fmt ", &fmt(PCM, 1, 16)),
            chunk(b"clm ", b"<!>1024 10000000 wavetable"),
            chunk(b"data", &[0; 2 * FRAME_LEN]),
        ]);
        assert!(parse(&w).unwrap_err().contains("trames de 2048"));
    }

    #[test]
    fn borne_le_nombre_de_trames() {
        assert!(parse(&wav(PCM, 1, 16, &[0; 2], MAX_FRAMES * FRAME_LEN)).is_ok());
        let trop = wav(PCM, 1, 16, &[0; 2], (MAX_FRAMES + 1) * FRAME_LEN);
        assert_eq!(parse(&trop), Err("plus de 256 trames"));
        for blocks in [0, 1, FRAME_LEN - 1, FRAME_LEN + 1] {
            assert!(parse(&wav(PCM, 1, 16, &[0; 2], blocks)).is_err());
        }
    }

    #[test]
    fn refuse_les_valeurs_non_finies_et_borne_l_amplitude() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut s = vec![0.0; FRAME_LEN];
            s[7] = bad;
            assert!(parse(&float_wav(&s)).unwrap_err().contains("non finies"));
        }
        let out = parse(&float_wav(&[f32::MAX; FRAME_LEN])).unwrap();
        assert_eq!(out, vec![1.0; FRAME_LEN]);
    }

    #[test]
    fn refuse_formats_inconnus_et_fichiers_tronques() {
        assert!(parse(b"").is_err());
        assert!(parse(b"RIFF\0\0\0\0WAVE").is_err());
        assert!(parse(&wav(PCM, 1, 8, &[0], FRAME_LEN)).is_err());
        assert!(parse(&wav(PCM, 0, 16, &[0; 2], FRAME_LEN)).is_err());
        assert!(parse(&wav(PCM, 6, 16, &[0; 12], FRAME_LEN)).is_err());
        let w = float_wav(&[0.0; FRAME_LEN]);
        assert!(parse(&w[..w.len() - 1]).is_err());
        // Une taille annoncée énorme ne doit rien allouer.
        let mut w = w;
        w[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse(&w).is_err());
    }

    #[test]
    fn lit_un_sample_mono_ou_stereo_de_longueur_libre() {
        let (out, rate) = parse_sample(&wav(PCM, 2, 16, &[0x00, 0xC0, 0x00, 0x40], 3)).unwrap();
        assert_eq!((out, rate), (vec![[-0.5, 0.5]; 3], 44_100.0));
        let (out, _) = parse_sample(&float_wav(&[4.0, -2.0])).unwrap();
        assert_eq!(out, [[1.0; 2], [-0.5; 2]]);
        assert!(parse_sample(&float_wav(&[f32::NAN])).is_err());
        assert!(parse_sample(&float_wav(&[])).is_err());
        for rate in [0u32, 999, 768_001, u32::MAX] {
            let mut w = float_wav(&[0.0; 4]);
            w[24..28].copy_from_slice(&rate.to_le_bytes());
            assert!(parse_sample(&w).is_err(), "{rate}");
        }
    }

    /// Mutations pseudo-aléatoires : aucune panique, et ce qui est accepté respecte les bornes.
    #[test]
    fn resiste_aux_fichiers_abimes() {
        let valid = wav(PCM, 1, 16, &[0x34, 0x12], FRAME_LEN);
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut random = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for _ in 0..50_000 {
            let mut w = valid.clone();
            for _ in 0..=random(4) {
                // Les 44 octets d'en-tête sont ceux qui comptent.
                w[random(44)] = random(256) as u8;
            }
            if random(4) == 0 {
                w.truncate(random(valid.len()));
            }
            if let Ok(out) = parse(&w) {
                assert!(!out.is_empty() && out.len() <= MAX_FRAMES * FRAME_LEN);
                assert!(out.iter().all(|s| s.abs() <= 1.0));
            }
            if let Ok((out, rate)) = parse_sample(&w) {
                assert!(!out.is_empty() && 2 * out.len() <= w.len() && rate >= 1_000.0);
                assert!(out.iter().flatten().all(|s| s.abs() <= 1.0));
            }
        }
    }
}
