//! Modèle de l'éditeur de wavetables : des trames et les opérations d'édition, sans interface.

use std::f32::consts::TAU;
use std::sync::Arc;

use crate::dsp::{TABLE_LEN, Wavetable};
use crate::wav::MAX_FRAMES;

type Frame = [f32; TABLE_LEN];

/// Colonnes que le clavier peut choisir dans une trame.
pub const COLUMNS: usize = 64;
const MAX_UNDO: usize = 50;
/// Harmoniques réglables, à partir de la fondamentale.
pub const HARMONICS: usize = 16;

pub struct WaveEdit {
    /// Au moins une trame, au plus `MAX_FRAMES`.
    frames: Vec<Arc<Frame>>,
    selected: usize,
    /// Les trames inchangées sont partagées : une étape ne pèse que ce qu'elle a modifié.
    undo: Vec<(Vec<Arc<Frame>>, usize)>,
    /// Trame et harmonique du geste en cours : un glissement s'annule d'un coup.
    harmonic: Option<(usize, usize)>,
    name: String,
    /// Faux pour une table livrée avec le plugin, jusqu'à la première retouche.
    own: bool,
    saved: bool,
}

impl WaveEdit {
    /// Part de la version la plus riche de chaque trame. `own` dit si la table est un fichier de l'utilisateur.
    pub fn new(table: &Wavetable, name: &str, own: bool) -> Self {
        let frames = table
            .frames
            .iter()
            .map(|levels| Arc::new(std::array::from_fn(|i| levels[levels.len() - 1][i])))
            .collect();
        Self {
            frames,
            selected: 0,
            undo: Vec::new(),
            harmonic: None,
            name: name.into(),
            own,
            saved: true,
        }
    }

    /// Table à l'utilisateur, d'une seule trame sinus, pas encore enregistrée.
    pub fn sine(name: &str) -> Self {
        let mut table = Wavetable::new();
        table.frames.truncate(1);
        Self {
            saved: false,
            ..Self::new(&table, name, true)
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Sans effet sur une table livrée avec le plugin.
    pub fn rename(&mut self, name: String) {
        if self.own {
            self.name = name;
            self.saved = false;
        }
    }

    pub fn is_own(&self) -> bool {
        self.own
    }

    pub fn is_saved(&self) -> bool {
        self.saved
    }

    pub fn mark_saved(&mut self) {
        self.saved = true;
        self.harmonic = None;
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_full(&self) -> bool {
        self.len() == MAX_FRAMES
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn select(&mut self, frame: usize) {
        self.selected = frame.min(self.len() - 1);
    }

    pub fn frame(&self) -> &Frame {
        &self.frames[self.selected]
    }

    /// Trames bout à bout, comme dans le fichier WAV.
    pub fn samples(&self) -> Vec<f32> {
        self.frames().flatten().copied().collect()
    }

    pub fn frames(&self) -> impl Iterator<Item = &Frame> {
        self.frames.iter().map(|frame| &**frame)
    }

    fn frame_mut(&mut self) -> &mut Frame {
        Arc::make_mut(&mut self.frames[self.selected])
    }

    /// Marque le point où `undo` reviendra. À appeler avant `draw` et `raise`, une fois par geste. La première retouche
    /// d'une table livrée avec le plugin en fait une copie à l'utilisateur.
    pub fn begin(&mut self) {
        if !self.own {
            self.own = true;
            self.name += " (copie)";
        }
        self.saved = false;
        self.harmonic = None;
        if self.undo.len() == MAX_UNDO {
            self.undo.remove(0);
        }
        self.undo.push((self.frames.clone(), self.selected));
    }

    pub fn undo(&mut self) {
        if let Some((frames, selected)) = self.undo.pop() {
            self.frames = frames;
            self.selected = selected;
            self.saved = false;
            self.harmonic = None;
        }
    }

    /// Trace un segment entre deux points `(phase de 0 à 1, amplitude de -1 à 1)`, ramenés dans ces bornes.
    pub fn draw(&mut self, from: (f32, f32), to: (f32, f32)) {
        let point = |(x, y): (f32, f32)| {
            let i = (x.clamp(0.0, 1.0) * TABLE_LEN as f32) as usize;
            (i.min(TABLE_LEN - 1), y.clamp(-1.0, 1.0))
        };
        let (from, to) = (point(from), point(to));
        let (a, b) = if from.0 < to.0 {
            (from, to)
        } else {
            (to, from)
        };
        let width = (b.0 - a.0).max(1) as f32;
        let span = &mut self.frame_mut()[a.0..=b.0];
        for (i, s) in span.iter_mut().enumerate() {
            *s = a.1 + (b.1 - a.1) * i as f32 / width;
        }
    }

    /// Monte ou descend une des `COLUMNS` colonnes de la trame.
    pub fn raise(&mut self, column: usize, delta: f32) {
        let columns = self.frame_mut().as_chunks_mut::<{ TABLE_LEN / COLUMNS }>();
        for s in &mut columns.0[column] {
            *s = (*s + delta).clamp(-1.0, 1.0);
        }
    }

    /// Copie la trame juste après elle, et choisit la copie.
    pub fn duplicate(&mut self) {
        if !self.is_full() {
            self.begin();
            let copy = self.frames[self.selected].clone();
            self.frames.insert(self.selected + 1, copy);
            self.selected += 1;
        }
    }

    pub fn remove(&mut self) {
        if self.len() > 1 {
            self.begin();
            self.frames.remove(self.selected);
            self.selected = self.selected.saturating_sub(1);
        }
    }

    /// Échange la trame avec celle de la place `to`, et la suit.
    pub fn swap_with(&mut self, to: usize) {
        if to < self.len() {
            self.begin();
            self.frames.swap(self.selected, to);
            self.selected = to;
        }
    }

    /// Remplace chaque trame par un fondu régulier de la première à la dernière.
    pub fn morph(&mut self) {
        if self.len() > 2 {
            self.begin();
            let last = self.len() - 1;
            let (a, b) = (self.frames[0].clone(), self.frames[last].clone());
            for (j, frame) in self.frames[..last].iter_mut().enumerate().skip(1) {
                let t = j as f32 / last as f32;
                *frame = Arc::new(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t));
            }
        }
    }

    /// Parties sinus et cosinus de l'harmonique `h` de la trame, 1 étant la fondamentale.
    fn partial(&self, h: usize) -> (f32, f32) {
        let sum = self
            .frame()
            .iter()
            .enumerate()
            .fold((0.0, 0.0), |sum, (i, y)| {
                let (sin, cos) = angle(h, i).sin_cos();
                (sum.0 + y * sin, sum.1 + y * cos)
            });
        let scale = 2.0 / TABLE_LEN as f32;
        (sum.0 * scale, sum.1 * scale)
    }

    pub fn harmonic(&self, h: usize) -> f32 {
        let (sin, cos) = self.partial(h);
        sin.hypot(cos)
    }

    /// Change l'amplitude d'une harmonique sans toucher à sa phase ni aux autres.
    pub fn set_harmonic(&mut self, h: usize, amplitude: f32) {
        let gesture = Some((self.selected, h));
        if self.harmonic != gesture {
            self.begin();
            self.harmonic = gesture;
        }
        let (sin, cos) = self.partial(h);
        let current = sin.hypot(cos);
        // Une harmonique absente n'a pas de phase : elle démarre en sinus.
        let (sin, cos) = if current > 1e-6 {
            (sin / current, cos / current)
        } else {
            (1.0, 0.0)
        };
        for (i, y) in self.frame_mut().iter_mut().enumerate() {
            let (s, c) = angle(h, i).sin_cos();
            *y += (amplitude - current) * (sin * s + cos * c);
        }
    }

    /// Moyenne glissante sur environ 1/50 de cycle, sans couture entre la fin et le début. Elle atténue l'harmonique 16
    /// de 15 %, comme dans la maquette.
    pub fn smooth(&mut self) {
        const HALF: usize = 19;
        self.begin();
        let old = *self.frame();
        *self.frame_mut() = std::array::from_fn(|i| {
            let sum: f32 = (0..=2 * HALF)
                .map(|k| old[(i + TABLE_LEN + k - HALF) % TABLE_LEN])
                .sum();
            sum / (2 * HALF + 1) as f32
        });
    }

    /// Centre la trame sur zéro et porte sa crête à 1. Une trame plate devient silencieuse.
    pub fn normalize(&mut self) {
        self.begin();
        let frame = self.frame_mut();
        let mean = frame.iter().sum::<f32>() / TABLE_LEN as f32;
        let peak = frame.iter().fold(0.0f32, |p, s| p.max((s - mean).abs()));
        // En dessous, il ne reste que l'erreur d'arrondi de la moyenne.
        let gain = if peak > 1e-4 { 1.0 / peak } else { 0.0 };
        for s in frame {
            *s = ((*s - mean) * gain).clamp(-1.0, 1.0);
        }
    }
}

/// Angle de l'harmonique `h` à l'échantillon `i`.
fn angle(h: usize, i: usize) -> f32 {
    TAU * (h * i % TABLE_LEN) as f32 / TABLE_LEN as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Table intégrée : sinus, triangle, dent de scie, carré.
    fn edit() -> WaveEdit {
        WaveEdit::new(&Wavetable::new(), "Test", true)
    }

    #[test]
    fn dessine_dans_les_deux_sens_et_reste_dans_les_bornes() {
        for (from, to) in [((0.25, -1.0), (0.75, 1.0)), ((0.75, 1.0), (0.25, -1.0))] {
            let mut e = edit();
            let before = *e.frame();
            e.draw(from, to);
            assert_eq!(e.frame()[..512], before[..512]);
            assert_eq!(e.frame()[1537..], before[1537..]);
            assert_eq!([512, 1024, 1536].map(|i| e.frame()[i]), [-1.0, 0.0, 1.0]);
        }
        let mut e = edit();
        e.draw((-3.0, 9.0), (4.0, 9.0));
        assert_eq!(*e.frame(), [1.0; TABLE_LEN]);
        // Un simple clic pose un point.
        e.draw((0.5, -0.5), (0.5, -0.5));
        assert_eq!(e.frame()[1024], -0.5);
    }

    #[test]
    fn le_clavier_ne_touche_que_sa_colonne() {
        let mut e = edit();
        e.draw((0.0, 0.0), (1.0, 0.0));
        e.raise(COLUMNS - 1, 0.6);
        e.raise(COLUMNS - 1, 0.6);
        assert_eq!(e.frame()[..2016], [0.0; 2016]);
        assert_eq!(e.frame()[2016..], [1.0; 32]);
    }

    #[test]
    fn trames_dupliquees_deplacees_supprimees() {
        let mut e = edit();
        let saw = {
            e.select(2);
            *e.frame()
        };
        e.duplicate();
        assert_eq!((e.len(), e.selected(), *e.frame() == saw), (5, 3, true));
        e.swap_with(4);
        assert_eq!((e.selected(), *e.frame() == saw), (4, true));
        e.swap_with(5);
        assert_eq!(e.selected(), 4, "pas de place après la dernière");
        for _ in 0..10 {
            e.remove();
        }
        assert_eq!((e.len(), e.selected()), (1, 0));
        for _ in 0..MAX_FRAMES + 5 {
            e.duplicate();
        }
        assert_eq!(e.samples().len(), MAX_FRAMES * TABLE_LEN);
    }

    #[test]
    fn annuler_rend_les_trames_et_la_selection() {
        let mut e = edit();
        let before = e.samples();
        e.select(3);
        e.remove();
        e.begin();
        e.draw((0.0, 0.0), (1.0, 1.0));
        e.undo();
        e.undo();
        assert!(e.samples() == before && e.selected() == 3);
        assert!(!e.can_undo());
        e.undo();
        for _ in 0..MAX_UNDO + 5 {
            e.begin();
        }
        assert_eq!(e.undo.len(), MAX_UNDO);
        // Une retouche ne recopie que sa trame.
        e.begin();
        e.raise(0, 0.1);
        let (previous, _) = e.undo.last().unwrap();
        let shared = |i: usize| Arc::ptr_eq(&previous[i], &e.frames[i]);
        assert_eq!([0, 1, 2, 3].map(shared), [true, true, true, false]);
    }

    #[test]
    fn une_harmonique_se_regle_sans_toucher_aux_autres() {
        let mut e = edit();
        e.select(2);
        let before: Vec<f32> = (1..=HARMONICS).map(|h| e.harmonic(h)).collect();
        assert!((before[2] - before[0] / 3.0).abs() < 1e-3, "dent de scie");
        for a in [0.1, 0.8, 0.5] {
            e.set_harmonic(3, a);
        }
        for h in 1..=HARMONICS {
            let expected = if h == 3 { 0.5 } else { before[h - 1] };
            assert!((e.harmonic(h) - expected).abs() < 1e-3, "{h}");
        }
        // Éteinte puis rallumée : pas de division par zéro.
        e.set_harmonic(3, 0.0);
        e.set_harmonic(3, 0.3);
        assert!((e.harmonic(3) - 0.3).abs() < 1e-3);
        e.set_harmonic(4, 0.2);
        e.undo();
        e.undo();
        assert!(!e.can_undo(), "un geste par harmonique");
        assert!((e.harmonic(3) - before[2]).abs() < 1e-6);
    }

    #[test]
    fn fondre_relie_la_premiere_trame_a_la_derniere() {
        let mut e = edit();
        let (first, last) = (e.frames[0].clone(), e.frames[3].clone());
        e.morph();
        assert!(e.frames[0] == first && e.frames[3] == last);
        for i in [100, 700, 1500] {
            let expected = first[i] + (last[i] - first[i]) / 3.0;
            assert!((e.frames[1][i] - expected).abs() < 1e-6);
        }
        e.remove();
        e.remove();
        let undos = e.undo.len();
        e.morph();
        assert_eq!(e.undo.len(), undos, "rien à fondre entre deux trames");
    }

    #[test]
    fn retoucher_une_table_livree_en_fait_une_copie() {
        let mut e = WaveEdit::new(&Wavetable::new(), "Flûte", false);
        e.rename("Autre".into());
        assert_eq!((e.name(), e.is_own(), e.is_saved()), ("Flûte", false, true));
        e.normalize();
        e.smooth();
        assert_eq!(
            (e.name(), e.is_own(), e.is_saved()),
            ("Flûte (copie)", true, false)
        );
        e.mark_saved();
        assert!(e.is_saved());
        e.undo();
        assert!(!e.is_saved());
        e.mark_saved();
        e.rename("Ma flûte".into());
        assert_eq!((e.name(), e.is_saved()), ("Ma flûte", false));
    }

    #[test]
    fn lisser_et_normaliser() {
        let mut e = edit();
        e.select(3);
        let jump = |f: &Frame| (f[0] - f[TABLE_LEN - 1]).abs();
        let before = jump(e.frame());
        e.smooth();
        assert!(jump(e.frame()) < before / 4.0, "la couture est lissée");

        e.draw((0.0, 0.2), (0.4999, 0.2));
        e.draw((0.5, 0.6), (1.0, 0.6));
        e.normalize();
        assert!((e.frame()[0] + 1.0).abs() < 0.01 && (e.frame()[2047] - 1.0).abs() < 0.01);
        e.draw((0.0, 0.3), (1.0, 0.3));
        e.normalize();
        assert_eq!(*e.frame(), [0.0; TABLE_LEN], "pas de division par zéro");
    }
}
