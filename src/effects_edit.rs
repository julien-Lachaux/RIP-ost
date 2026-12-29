//! Actions de la vue Effets sur les chaînes, et courbes d'aperçu des effets.
//!
//! Les chaînes sont numérotées à partir de 1, comme les paramètres. L'hôte peut appliquer un changement après l'image en
//! cours : chaque action lit donc tout ce qu'il lui faut avant d'écrire.

use nice_plug::prelude::*;

use crate::curves;
use crate::effects::{CHAINS, COPIES, Kind, SLOTS};
use crate::effects_params::EffectsParams;
use crate::filter::FilterType;
use crate::modulation::{Dest, links};
use crate::params::SynthParams;

/// Un type et le numéro de l'exemplaire, à partir de zéro.
pub type Copy = (Kind, usize);

pub fn name(kind: Kind) -> &'static str {
    match kind {
        Kind::Distortion => "Distorsion",
        Kind::Chorus => "Chorus",
        Kind::Delay => "Delay",
        Kind::Reverb => "Réverbération",
        Kind::Equalizer => "Égaliseur",
        Kind::Compressor => "Compresseur",
        Kind::Filter => "Filtre",
    }
}

/// Nom d'un effet, numéroté s'il y en a plusieurs du même type dans sa chaîne.
pub fn name_in(list: &[Copy], (kind, n): Copy) -> String {
    let same = |m: &&Copy| m.0 == kind;
    if list.iter().filter(same).count() < 2 {
        return name(kind).into();
    }
    let rank = list.iter().filter(same).filter(|m| m.1 <= n).count();
    format!("{} {rank}", name(kind))
}

/// Effets d'une chaîne, dans l'ordre du son.
pub fn in_chain(effects: &EffectsParams, chain: i32) -> Vec<Copy> {
    let mut list: Vec<_> = (0..SLOTS)
        .filter_map(|slot| {
            let (kind, n) = Kind::of(slot);
            let p = effects.get(kind, n);
            let position = p.position.value();
            (position > 0 && p.chain.value() == chain).then_some((position, slot))
        })
        .collect();
    list.sort_unstable();
    list.into_iter().map(|(_, slot)| Kind::of(slot)).collect()
}

/// Exemplaire libre, toutes chaînes confondues. Sans exemplaire libre, le bouton d'ajout est désactivé.
pub fn free(effects: &EffectsParams, kind: Kind) -> Option<usize> {
    (0..COPIES).find(|&n| effects.get(kind, n).position.value() == 0)
}

/// Ajoute un effet à la fin, actif et avec ses réglages par défaut.
pub fn add(effects: &EffectsParams, setter: &ParamSetter, chain: i32, kind: Kind) -> Option<Copy> {
    let n = free(effects, kind)?;
    let list = in_chain(effects, chain);
    let last = list
        .last()
        .map_or(0, |&(kind, n)| effects.get(kind, n).position.value());
    let position = if last < SLOTS as i32 {
        last + 1
    } else {
        arrange(effects, setter, &list);
        list.len() as i32 + 1
    };
    let p = effects.get(kind, n);
    for (_, knob) in &p.knobs {
        set(setter, *knob, knob.default_plain_value());
    }
    if kind == Kind::Filter {
        set(setter, &effects.filter[n].kind, FilterType::Low);
    }
    set(setter, p.on, true);
    set(setter, p.chain, chain);
    // En dernier : l'effet ne sonne qu'une fois réglé.
    set(setter, p.position, position);
    Some((kind, n))
}

/// Retire un effet et ses liaisons de modulation, qui agiraient sinon sur le prochain effet du même type.
pub fn remove(params: &SynthParams, setter: &ParamSetter, (kind, n): Copy) {
    set(setter, params.effects.get(kind, n).position, 0);
    if kind == Kind::Filter {
        let routes = &params.modulation.routes;
        for (i, _) in links::onto(routes, Dest::EffectFilter1Cutoff.nth(n)) {
            links::remove(routes, setter, i);
        }
    }
}

/// Amène un effet au rang `to` de sa chaîne, à partir de zéro.
pub fn move_to(effects: &EffectsParams, setter: &ParamSetter, copy: Copy, to: usize) {
    let mut list = in_chain(effects, effects.get(copy.0, copy.1).chain.value());
    let Some(from) = list.iter().position(|c| *c == copy) else {
        return;
    };
    list.remove(from);
    list.insert(to.min(list.len()), copy);
    arrange(effects, setter, &list);
}

/// Numérote les effets de 1 en 1, dans l'ordre donné.
fn arrange(effects: &EffectsParams, setter: &ParamSetter, list: &[Copy]) {
    for (position, &(kind, n)) in (1..).zip(list) {
        set(setter, effects.get(kind, n).position, position);
    }
}

/// Chaînes à afficher. Une chaîne utilisée compte toujours, même si l'hôte ou un preset ne l'a pas déclarée : aucun son
/// ne passe par une chaîne invisible.
pub fn chains(params: &SynthParams) -> Vec<i32> {
    let sources = params.sources().map(|s| s.chain.value());
    (1..=CHAINS as i32)
        .filter(|&c| {
            params.effects.chains[c as usize - 1].present.value()
                || sources.contains(&c)
                || !in_chain(&params.effects, c).is_empty()
        })
        .collect()
}

/// Ajoute une chaîne vide au premier numéro libre.
pub fn add_chain(params: &SynthParams, setter: &ParamSetter) -> Option<i32> {
    let used = chains(params);
    let chain = (1..=CHAINS as i32).find(|c| !used.contains(c))?;
    let p = &params.effects.chains[chain as usize - 1];
    set(setter, &p.volume, p.volume.default_plain_value());
    set(setter, &p.present, true);
    Some(chain)
}

/// Supprime une chaîne et ses effets. Ses sources vont dans la chaîne rendue : la précédente, sinon la première restante.
/// La dernière chaîne ne se supprime pas.
pub fn remove_chain(params: &SynthParams, setter: &ParamSetter, chain: i32) -> Option<i32> {
    let used = chains(params);
    let i = used.iter().position(|c| *c == chain)?;
    let next = *used.get(if i > 0 { i - 1 } else { 1 })?;
    let list = in_chain(&params.effects, chain);
    // La chaîne d'arrivée peut n'exister que par ses effets : elle doit rester après leur retrait.
    set(
        setter,
        &params.effects.chains[next as usize - 1].present,
        true,
    );
    for source in params.sources() {
        if source.chain.value() == chain {
            set(setter, source.chain, next);
        }
    }
    for copy in list {
        remove(params, setter, copy);
    }
    let p = &params.effects.chains[chain as usize - 1];
    set(setter, &p.volume, p.volume.default_plain_value());
    set(setter, &p.present, false);
    Some(next)
}

/// Change un réglage en un seul geste pour l'hôte, sauf s'il a déjà cette valeur.
fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    if param.unmodulated_plain_value() == value {
        return;
    }
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

/// Lignes de l'aperçu d'un effet. Les points vont de 0 à 1, de gauche à droite et de haut en bas.
pub fn curve(effects: &EffectsParams, (kind, n): Copy) -> Vec<Vec<[f32; 2]>> {
    use std::f32::consts::TAU;
    /// Demi-hauteur du tracé.
    const HALF: f32 = 0.42;
    let line = |points: usize, y: &dyn Fn(f32) -> f32| {
        (0..=points)
            .map(|i| {
                let x = i as f32 / points as f32;
                [x, y(x).clamp(0.03, 0.97)]
            })
            .collect::<Vec<_>>()
    };
    match kind {
        // Niveau de sortie selon l'entrée.
        Kind::Distortion => {
            let p = &effects.distortion[n];
            let (drive, mix) = (util::db_to_gain(p.drive.value()), p.mix.value());
            vec![line(96, &|x| {
                let x = 2.0 * x - 1.0;
                0.5 - HALF * (x + ((drive * x).tanh() - x) * mix)
            })]
        }
        // Trois ondes décalées : leur hauteur suit la profondeur, leur nombre la vitesse.
        Kind::Chorus => {
            let p = &effects.chorus[n];
            let height = 0.04 + 0.36 * p.depth.value();
            let cycles = 1.0 + 5.0 * p.rate.unmodulated_normalized_value();
            [0.0, 0.33, 0.66]
                .map(|offset| line(96, &|x| 0.5 - height * (TAU * (x * cycles + offset)).sin()))
                .into()
        }
        // Un trait par écho.
        Kind::Delay => {
            let p = &effects.delay[n];
            let gap = (p.time.value() * 0.47).max(0.016);
            (0..40)
                .map(|i| {
                    let height = match i {
                        0 => 1.0,
                        _ => p.mix.value().powf(0.4) * p.feedback.value().powi(i - 1),
                    };
                    (0.04 + i as f32 * gap, HALF * height, i % 2 == 0)
                })
                .take_while(|(x, height, _)| *x <= 0.98 && *height >= 0.01)
                .map(|(x, height, up)| vec![[x, 0.5], [x, 0.5 + if up { -height } else { height }]])
                .collect()
        }
        Kind::Reverb => {
            let p = &effects.reverb[n];
            let height = HALF * (0.25 + 0.75 * p.mix.value());
            let pitch = 330.0 * (1.15 - 0.6 * p.damping.value());
            vec![line(190, &|x| {
                0.5 - height * (-14.0 * x / p.decay.value()).exp() * (x * pitch).sin()
            })]
        }
        // Gain réel du filtre, de 20 Hz à 20 kHz.
        Kind::Equalizer => {
            let settings = effects.settings().eq[n];
            vec![line(96, &|x| {
                let db = settings.response_db(20.0 * 1000f32.powf(x), 48_000.0);
                0.5 - HALF * db / 18.0
            })]
        }
        Kind::Filter => {
            let p = &effects.filter[n];
            let (kind, cutoff, resonance) = (p.kind.value(), p.cutoff.value(), p.resonance.value());
            vec![line(96, &|x| {
                curves::filter_y(kind, cutoff, resonance, curves::x_to_hz(x))
            })]
        }
        // Niveau de sortie selon l'entrée, de -60 à 0 dB.
        Kind::Compressor => {
            let p = &effects.comp[n];
            let threshold = p.threshold.value();
            vec![line(96, &|x| {
                let input = 60.0 * x - 60.0;
                let over = (input - threshold).max(0.0);
                let output = input - over * (1.0 - 1.0 / p.ratio.value()) + p.makeup.value();
                0.93 - 0.87 * (output + 60.0) / 66.0
            })]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hôte factice qui applique tout de suite les changements.
    struct Host;

    impl GuiContextInner for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
        unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, value: f32) {
            unsafe { param._internal_set_normalized_value(value) };
        }
        unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
        fn get_state(&self) -> PluginState {
            unimplemented!()
        }
        fn set_state(&self, _: PluginState) {}
        fn request_restart(&self) {}
    }

    fn setup() -> (SynthParams, ParamSetter<'static>) {
        (SynthParams::default(), ParamSetter::new(&Host))
    }

    const DIST: Kind = Kind::Distortion;
    const DELAY: Kind = Kind::Delay;

    #[test]
    fn ajouter_met_a_la_fin_avec_les_reglages_par_defaut() {
        let (p, s) = setup();
        let fx = &p.effects;
        assert_eq!(add(fx, &s, 1, DIST), Some((DIST, 0)));
        set(&s, &fx.distortion[0].drive, 30.0);
        set(&s, &fx.distortion[0].on, false);
        assert_eq!(add(fx, &s, 1, DELAY), Some((DELAY, 0)));
        assert_eq!(add(fx, &s, 2, DIST), Some((DIST, 1)));
        assert_eq!(in_chain(fx, 1), [(DIST, 0), (DELAY, 0)]);
        assert_eq!(in_chain(fx, 2), [(DIST, 1)]);

        // Un exemplaire repris ne garde rien de l'effet supprimé.
        remove(&p, &s, (DIST, 0));
        assert_eq!(in_chain(fx, 1), [(DELAY, 0)]);
        add(fx, &s, 1, DIST);
        assert_eq!(in_chain(fx, 1), [(DELAY, 0), (DIST, 0)]);
        assert_eq!(fx.distortion[0].drive.value(), 12.0);
        assert!(fx.distortion[0].on.value());
    }

    #[test]
    fn huit_exemplaires_au_plus_toutes_chaines_confondues() {
        let (p, s) = setup();
        let fx = &p.effects;
        for i in 0..COPIES as i32 {
            assert!(add(fx, &s, 1 + i % 3, DELAY).is_some());
        }
        assert_eq!(free(fx, DELAY), None);
        assert_eq!(add(fx, &s, 1, DELAY), None);
        assert!(add(fx, &s, 1, DIST).is_some(), "les autres types restent");
        remove(&p, &s, (DELAY, 4));
        assert_eq!(free(fx, DELAY), Some(4));
    }

    #[test]
    fn deplacer_garde_l_ordre_des_autres() {
        let (p, s) = setup();
        let fx = &p.effects;
        let [a, b, c] = [DIST, DELAY, Kind::Reverb].map(|k| add(fx, &s, 1, k).unwrap());
        let other = add(fx, &s, 2, DIST).unwrap();
        for (copy, to, expected) in [
            (c, 0, [c, a, b]),
            (c, 1, [a, c, b]),
            (a, 9, [c, b, a]),
            (b, 1, [c, b, a]),
        ] {
            move_to(fx, &s, copy, to);
            assert_eq!(in_chain(fx, 1), expected);
        }
        assert_eq!(in_chain(fx, 2), [other]);
    }

    #[test]
    fn la_derniere_place_atteinte_la_chaine_est_renumerotee() {
        let (p, s) = setup();
        let fx = &p.effects;
        let a = add(fx, &s, 1, DIST).unwrap();
        let mut last = add(fx, &s, 1, DELAY).unwrap();
        // Ajouter puis retirer sans cesse fait monter les positions.
        for _ in 0..3 * SLOTS {
            let next = add(fx, &s, 1, DELAY).unwrap();
            assert_eq!(in_chain(fx, 1), [a, last, next]);
            remove(&p, &s, last);
            last = next;
        }
    }

    #[test]
    fn les_noms_sont_numerotes_seulement_en_cas_de_doublon() {
        let list = [(DIST, 5), (DELAY, 3), (DIST, 2)];
        let names = list.map(|c| name_in(&list, c));
        assert_eq!(names, ["Distorsion 2", "Delay", "Distorsion 1"]);
    }

    #[test]
    fn une_chaine_vide_est_retenue() {
        let (p, s) = setup();
        assert_eq!(chains(&p), [1]);
        assert_eq!(add_chain(&p, &s), Some(2));
        assert_eq!(chains(&p), [1, 2]);
        // Enregistrée avec le projet : c'est un paramètre.
        assert!(p.param_map().iter().any(|(id, ..)| id == "chain_present_2"));
        for c in 3..=CHAINS as i32 {
            assert_eq!(add_chain(&p, &s), Some(c));
        }
        assert_eq!(add_chain(&p, &s), None);
    }

    #[test]
    fn supprimer_une_chaine_deplace_ses_sources_et_remet_son_volume() {
        let (p, s) = setup();
        add_chain(&p, &s);
        add_chain(&p, &s);
        add(&p.effects, &s, 2, DIST);
        add(&p.effects, &s, 3, DELAY);
        set(&s, &p.effects.chains[1].volume, 0.25);
        set(&s, p.sources()[1].chain, 2);
        set(&s, p.sources()[4].chain, 3);

        assert_eq!(remove_chain(&p, &s, 2), Some(1));
        assert_eq!(chains(&p), [1, 3], "les numéros ne changent pas");
        assert_eq!(p.sources().map(|s| s.chain.value()), [1, 1, 1, 1, 3, 1]);
        assert_eq!(in_chain(&p.effects, 2), []);
        assert_eq!(p.effects.chains[1].volume.value(), 1.0);

        // La première va dans la suivante, la dernière restante ne se supprime pas.
        assert_eq!(remove_chain(&p, &s, 1), Some(3));
        assert_eq!(p.sources().map(|s| s.chain.value()), [3; 6]);
        assert_eq!(in_chain(&p.effects, 3), [(DELAY, 0)]);
        assert_eq!(remove_chain(&p, &s, 3), None);
        assert_eq!(chains(&p), [3]);
        assert_eq!(add_chain(&p, &s), Some(1), "le numéro libre est repris");
    }

    #[test]
    fn une_chaine_utilisee_est_toujours_visible() {
        let (p, s) = setup();
        set(&s, p.sources()[0].chain, 5);
        assert_eq!(chains(&p), [1, 5]);
        set(&s, p.sources()[0].chain, 1);
        add(&p.effects, &s, 7, DIST);
        assert_eq!(chains(&p), [1, 7]);
    }

    #[test]
    fn les_courbes_restent_dans_le_cadre_et_suivent_les_reglages() {
        let (p, s) = setup();
        let fx = &p.effects;
        for value in [0.0, 0.5, 1.0] {
            for kind in Kind::ALL {
                for (_, knob) in fx.get(kind, 0).knobs {
                    set(&s, knob, knob.preview_plain(value));
                }
                let lines = curve(fx, (kind, 0));
                assert!(!lines.is_empty());
                let inside = |v: &f32| (0.0..=1.0).contains(v);
                assert!(
                    lines.iter().flatten().flatten().all(inside),
                    "{kind:?} {value}"
                );
            }
        }
        // À plat par défaut, puis +18 dB dans le grave.
        let eq = |x: usize| curve(fx, (Kind::Equalizer, 1))[0][x][1];
        assert!((eq(0) - 0.5).abs() < 1e-3 && (eq(96) - 0.5).abs() < 1e-3);
        set(&s, &fx.eq[1].low, 18.0);
        assert!((eq(0) - 0.08).abs() < 0.01 && (eq(96) - 0.5).abs() < 0.01);
    }
}
