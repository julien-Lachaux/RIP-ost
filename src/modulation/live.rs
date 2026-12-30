//! Modulation de la dernière note, donnée par le son à la fenêtre pour l'animer. Ni verrou ni allocation.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use super::{DESTS, Dest};

/// Décalage de chaque destination, dans l'unité du moteur : voir `Dest::moved`.
pub type Offsets = [f32; DESTS];

pub struct Live {
    playing: AtomicBool,
    offsets: [AtomicU32; DESTS],
}

impl Default for Live {
    fn default() -> Self {
        Self {
            playing: AtomicBool::new(false),
            offsets: [const { AtomicU32::new(0) }; DESTS],
        }
    }
}

impl Live {
    /// Depuis le son. `None` quand aucune note ne joue. Vrai quand le jeu commence ou s'arrête : il faut alors réveiller
    /// la fenêtre, qui au repos ne se redessine presque pas.
    pub fn publish(&self, offsets: Option<&Offsets>) -> bool {
        for (slot, offset) in self.offsets.iter().zip(offsets.into_iter().flatten()) {
            slot.store(offset.to_bits(), Ordering::Relaxed);
        }
        self.playing.swap(offsets.is_some(), Ordering::Relaxed) != offsets.is_some()
    }

    fn read(&self) -> Option<Offsets> {
        let playing = self.playing.load(Ordering::Relaxed);
        playing.then(|| {
            let read = |i: usize| f32::from_bits(self.offsets[i].load(Ordering::Relaxed));
            std::array::from_fn(read)
        })
    }
}

/// Modulation montrée par la fenêtre : celle du son, lissée.
pub struct Motion {
    offsets: Offsets,
    /// Quelque chose bouge : la fenêtre doit continuer à se redessiner.
    pub moving: bool,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            offsets: [0.0; DESTS],
            moving: false,
        }
    }
}

impl Motion {
    /// Coupe-bas de l'œil : au-delà de 2,5 Hz, l'éclat d'un réglage modulé faiblit au lieu de clignoter (WCAG 2.3.1).
    const TIME: f32 = 1.0 / (std::f32::consts::TAU * 2.5);

    /// Suit le son pendant `dt` secondes. Sans animation, tout revient à la valeur réglée.
    pub fn follow(&mut self, live: &Live, animated: bool, dt: f32) {
        let target = animated.then(|| live.read()).flatten();
        let k = if animated {
            1.0 - (-dt / Self::TIME).exp()
        } else {
            1.0
        };
        self.moving = false;
        for (i, shown) in self.offsets.iter_mut().enumerate() {
            let goal = target.map_or(0.0, |t| t[i]);
            *shown += (goal - *shown) * k;
            if goal == 0.0 && shown.abs() < 1e-3 {
                *shown = 0.0;
            }
            self.moving |= *shown != 0.0 || goal != 0.0;
        }
    }

    pub fn offset(&self, dest: Dest) -> f32 {
        self.offsets[dest as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_fenetre_suit_la_note_puis_se_repose() {
        let (live, mut motion) = (Live::default(), Motion::default());
        motion.follow(&live, true, 0.033);
        assert!(!motion.moving, "rien ne joue");
        let mut offsets = [0.0; DESTS];
        assert!(live.publish(Some(&offsets)), "la note commence");
        assert!(!live.publish(Some(&offsets)));
        motion.follow(&live, true, 0.033);
        assert!(!motion.moving, "une note sans modulation ne demande rien");
        offsets[Dest::Osc1Level as usize] = 0.5;
        live.publish(Some(&offsets));
        for _ in 0..30 {
            motion.follow(&live, true, 0.033);
        }
        assert!(motion.moving);
        assert!((motion.offset(Dest::Osc1Level) - 0.5).abs() < 1e-3);
        live.publish(None);
        for _ in 0..60 {
            motion.follow(&live, true, 0.033);
        }
        assert!(!motion.moving);
        assert_eq!(motion.offset(Dest::Osc1Level), 0.0);
        live.publish(Some(&offsets));
        motion.follow(&live, false, 0.033);
        assert!(!motion.moving, "animation coupée");
    }

    #[test]
    fn une_modulation_rapide_ne_clignote_pas() {
        let (live, mut motion) = (Live::default(), Motion::default());
        let mut seen = [f32::MAX, f32::MIN];
        for i in 0..300 {
            // LFO à 12 Hz, de -0,5 à 0,5, à 30 images par seconde.
            let t = i as f32 / 30.0;
            let mut offsets = [0.0; DESTS];
            offsets[0] = 0.5 * (std::f32::consts::TAU * 12.0 * t).sin();
            live.publish(Some(&offsets));
            motion.follow(&live, true, 1.0 / 30.0);
            if i > 30 {
                let x = motion.offset(Dest::Osc1Position);
                seen = [seen[0].min(x), seen[1].max(x)];
            }
        }
        assert!(seen[1] - seen[0] < 0.4, "{seen:?}");
    }
}
