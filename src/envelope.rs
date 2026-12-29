//! Enveloppe ADSR, partagée par l'amplitude et les enveloppes de modulation.

/// En dessous (-80 dB), l'enveloppe est terminée.
const SILENCE: f32 = 1e-4;

/// Durées en secondes, maintien de 0 à 1.
#[derive(Clone, Copy)]
pub struct Adsr {
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
}

/// Coefficients par pas de calcul.
#[derive(Clone, Copy, Default)]
pub struct Rates {
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
}

impl Rates {
    /// `rate` : nombre d'appels à `Envelope::advance` par seconde.
    pub fn new(p: Adsr, rate: f32) -> Self {
        // En décroissance exponentielle, la durée affichée correspond à environ -43 dB.
        let decay_rate = |seconds: f32| 1.0 - (-5.0 / (seconds * rate)).exp();
        Self {
            attack: 1.0 / (p.attack * rate),
            decay: decay_rate(p.decay),
            sustain: p.sustain,
            release: decay_rate(p.release),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Stage {
    #[default]
    Attack,
    Decay,
    Release,
}

#[derive(Clone, Copy, Default)]
pub struct Envelope {
    stage: Stage,
    value: f32,
}

impl Envelope {
    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn release(&mut self) {
        self.stage = Stage::Release;
    }

    pub fn released(&self) -> bool {
        self.stage == Stage::Release
    }

    /// Avance d'un pas ; `false` quand l'enveloppe est terminée, sa valeur est alors nulle.
    pub fn advance(&mut self, r: &Rates) -> bool {
        let floor = match self.stage {
            Stage::Attack => {
                self.value += r.attack;
                if self.value >= 1.0 {
                    self.value = 1.0;
                    self.stage = Stage::Decay;
                }
                return true;
            }
            Stage::Decay => {
                self.value += (r.sustain - self.value) * r.decay;
                r.sustain
            }
            Stage::Release => {
                self.value -= self.value * r.release;
                0.0
            }
        };
        // Sans cette fin, l'enveloppe descend jusqu'aux nombres dénormaux.
        let alive = self.value.max(floor) > SILENCE;
        if !alive {
            self.value = 0.0;
        }
        alive
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monte_se_maintient_puis_s_eteint() {
        let r = Rates::new(
            Adsr {
                attack: 0.1,
                decay: 0.1,
                sustain: 0.5,
                release: 0.1,
            },
            1000.0,
        );
        let mut e = Envelope::default();
        for _ in 0..50 {
            assert!(e.advance(&r));
        }
        assert!((e.value() - 0.5).abs() < 0.02, "mi-attaque");
        for _ in 0..1000 {
            assert!(e.advance(&r));
        }
        assert!((e.value() - 0.5).abs() < 0.001, "maintien");
        e.release();
        assert!((0..1000).any(|_| !e.advance(&r)));
        assert_eq!(e.value(), 0.0);
    }
}
