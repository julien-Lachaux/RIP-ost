//! Banques de tables livrées avec le plugin, sous CC0 : provenance dans `wavetables/README.md`.

pub struct Bank {
    pub name: &'static str,
    /// Origine et licence, montrées dans la vue Tables.
    pub about: &'static str,
    /// Échantillons par trame dans les fichiers de la banque.
    pub frame_len: usize,
    pub tables: &'static [Table],
}

pub struct Table {
    /// Enregistré dans les projets : ne change plus après la première version publiée. Sans extension, il ne peut pas être
    /// confondu avec un fichier de l'utilisateur.
    pub id: &'static str,
    pub name: &'static str,
    wav: &'static [u8],
}

macro_rules! table {
    ($bank:literal, $file:literal, $name:literal) => {
        Table {
            id: concat!($bank, ":", $file),
            name: $name,
            wav: include_bytes!(concat!("../wavetables/", $bank, "/", $file, ".wav")),
        }
    };
}

pub static BANKS: [Bank; 2] = [
    Bank {
        name: "Adventure Kid",
        about: "Kristoffer Ekstrand, licence CC0. Une table par famille d’ondes.",
        frame_len: 600,
        tables: &[
            table!("akwf", "aguitar", "Guitare acoustique"),
            table!("akwf", "eguitar", "Guitare électrique"),
            table!("akwf", "ebass", "Basse électrique"),
            table!("akwf", "dbass", "Contrebasse"),
            table!("akwf", "cello", "Violoncelle"),
            table!("akwf", "violin", "Violon"),
            table!("akwf", "piano", "Piano"),
            table!("akwf", "epiano", "Piano électrique"),
            table!("akwf", "clavinet", "Clavinet"),
            table!("akwf", "eorgan", "Orgue électronique"),
            table!("akwf", "flute", "Flûte"),
            table!("akwf", "oboe", "Hautbois"),
            table!("akwf", "clarinett", "Clarinette"),
            table!("akwf", "altosax", "Saxophone alto"),
            table!("akwf", "hvoice", "Voix humaine"),
            table!("akwf", "theremin", "Thérémine"),
            table!("akwf", "birds", "Oiseaux"),
            table!("akwf", "stringbox", "String box"),
            table!("akwf", "fmsynth", "Synthé FM"),
            table!("akwf", "oscchip", "Puces sonores"),
            table!("akwf", "vgame", "Jeu vidéo"),
            table!("akwf", "vgamebasic", "Jeu vidéo simple"),
            table!("akwf", "bitreduced", "Bits réduits"),
            table!("akwf", "distorted", "Saturées"),
            table!("akwf", "granular", "Granulaire"),
            table!("akwf", "hdrawn", "Dessinées à la main"),
            table!("akwf", "linear", "Segments droits"),
            table!("akwf", "overtone", "Harmoniques"),
            table!("akwf", "sinharm", "Sinus harmoniques"),
            table!("akwf", "pluckalgo", "Corde pincée"),
            table!("akwf", "bw_saw", "Dents de scie"),
            table!("akwf", "bw_squ", "Carrées"),
            table!("akwf", "bw_tri", "Triangles"),
            table!("akwf", "bw_blended", "Formes mélangées"),
        ],
    },
    Bank {
        name: "WaveEdit",
        about: "Communauté WaveEdit Online, annoncée CC0. 64 trames par table.",
        frame_len: 256,
        tables: &[
            table!("waveedit", "additive", "Additive"),
            table!("waveedit", "alto_sax", "Alto Sax"),
            table!("waveedit", "bbells", "Bbells"),
            table!("waveedit", "bowing", "Bowing"),
            table!("waveedit", "chebyshev", "Chebyshev"),
            table!("waveedit", "drone", "Drone"),
            table!("waveedit", "feedback", "Feedback"),
            table!("waveedit", "folding", "Folding"),
            table!("waveedit", "fourier", "Fourier"),
            table!("waveedit", "fractal_01", "Fractal 01"),
            table!("waveedit", "geometric", "Geometric"),
            table!("waveedit", "harmonic", "Harmonic"),
            table!("waveedit", "hyperbolic", "Hyperbolic"),
            table!("waveedit", "magnetic", "Magnetic"),
            table!("waveedit", "morphing", "Morphing"),
            table!("waveedit", "sitar", "Sitar"),
            table!("waveedit", "supersaw", "Supersaw"),
            table!("waveedit", "talking", "Talking"),
            table!("waveedit", "vocal", "Vocal"),
            table!("waveedit", "voxsynth", "Voxsynth"),
        ],
    },
];

impl Table {
    /// Trames bout à bout, ramenées à l'amplitude 1 : le niveau varie beaucoup d'une source à l'autre.
    pub fn samples(&self) -> Vec<f32> {
        // Fichiers du dépôt, tous en PCM 16 bits mono avec un en-tête de 44 octets (vérifié par les tests).
        let (samples, _) = self.wav[44..].as_chunks::<2>();
        let samples = samples.iter().map(|&b| f32::from(i16::from_le_bytes(b)));
        let peak = samples.clone().fold(1.0f32, |peak, s| peak.max(s.abs()));
        samples.map(|s| s / peak).collect()
    }
}

/// Table des banques qui porte cet identifiant, avec la taille de ses trames.
pub fn find(id: &str) -> Option<(&'static Table, usize)> {
    BANKS
        .iter()
        .flat_map(|bank| bank.tables.iter().map(|table| (table, bank.frame_len)))
        .find(|(table, _)| table.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wav::MAX_FRAMES;

    #[test]
    fn les_fichiers_ont_le_format_attendu() {
        let mut ids = std::collections::HashSet::new();
        for bank in &BANKS {
            for table in bank.tables {
                let (id, w) = (table.id, table.wav);
                assert!(ids.insert(id), "{id} en double");
                assert_eq!(
                    (&w[..4], &w[8..16]),
                    (&b"RIFF"[..], &b"WAVEfmt "[..]),
                    "{id}"
                );
                // Bloc de format de 16 octets, PCM, mono ; puis 16 bits et les données.
                assert_eq!(w[16..24], [16, 0, 0, 0, 1, 0, 1, 0], "{id}");
                assert_eq!((w[34], &w[36..40]), (16, &b"data"[..]), "{id}");
                let size = u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize;
                assert_eq!(size, w.len() - 44, "{id}");
                let samples = table.samples();
                assert_eq!(samples.len() % bank.frame_len, 0, "{id}");
                assert!(
                    (1..=MAX_FRAMES).contains(&(samples.len() / bank.frame_len)),
                    "{id}"
                );
                assert_eq!(
                    samples.iter().fold(0.0f32, |p, s| p.max(s.abs())),
                    1.0,
                    "{id}"
                );
            }
        }
    }
}
