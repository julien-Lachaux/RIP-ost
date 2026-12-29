//! Enveloppe ADSR, sans allocation ni dépendance au framework.

/// En dessous (-80 dB), une enveloppe qui s'éteint est terminée.
const SILENCE: f32 = 1e-4;

/// Durées en secondes, maintien de 0 à 1.
#[derive(Clone, Copy)]
pub struct Adsr {
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
}

/// Coefficients par échantillon.
#[derive(Clone, Copy, Default)]
pub struct Rates {
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
}

impl Rates {
    pub fn new(p: &Adsr, sample_rate: f32) -> Self {
        // En décroissance exponentielle, la durée affichée correspond à environ -43 dB.
        let decay_rate = |seconds: f32| 1.0 - (-5.0 / (seconds * sample_rate)).exp();
        Self {
            attack: 1.0 / (p.attack * sample_rate),
            decay: decay_rate(p.decay),
            sustain: p.sustain,
            release: decay_rate(p.release),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Attack,
    Decay,
    Release,
}

#[derive(Clone, Copy)]
pub struct Envelope {
    stage: Stage,
    pub level: f32,
}

impl Envelope {
    pub fn new() -> Self {
        Self {
            stage: Stage::Attack,
            level: 0.0,
        }
    }

    pub fn release(&mut self) {
        self.stage = Stage::Release;
    }

    pub fn is_released(&self) -> bool {
        self.stage == Stage::Release
    }

    /// Avance d'un échantillon ; `false` quand l'enveloppe est terminée.
    pub fn advance(&mut self, r: &Rates) -> bool {
        match self.stage {
            Stage::Attack => {
                self.level += r.attack;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level += (r.sustain - self.level) * r.decay;
                // Maintien nul : sans cette fin, l'enveloppe descend jusqu'aux nombres dénormaux.
                return self.level.max(r.sustain) > SILENCE;
            }
            Stage::Release => {
                self.level -= self.level * r.release;
                return self.level > SILENCE;
            }
        }
        true
    }
}
