//! Liaisons de la matrice, vues par l'interface. Un emplacement sans source est libre.

use nice_plug::prelude::*;

use super::params::RouteParams;
use super::{Dest, ROUTES, Source};
use crate::dsp::{FILTERS, OSCS, SOURCES};
use crate::effects::COPIES;

type Routes = [RouteParams; ROUTES];

/// Change un réglage en un seul geste pour l'hôte.
fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

/// Emplacements occupés, dans l'ordre de la matrice.
pub fn used(routes: &Routes) -> impl Iterator<Item = (usize, &RouteParams)> {
    let routes = routes.iter().enumerate();
    routes.filter(|(_, r)| r.source.value() != Source::None)
}

/// Liaisons qui modulent un réglage.
pub fn onto(routes: &Routes, dest: Dest) -> impl Iterator<Item = (usize, &RouteParams)> {
    used(routes).filter(move |(_, r)| r.dest.value() == dest)
}

/// Relie une source à un réglage et rend l'emplacement, `None` si la matrice est pleine. Une liaison qui existe garde
/// sa quantité, sauf si elle est nulle.
pub fn connect(
    routes: &Routes,
    setter: &ParamSetter,
    source: Source,
    dest: Dest,
    amount: f32,
) -> Option<usize> {
    if source == Source::None {
        return None;
    }
    let existing = onto(routes, dest).find(|(_, r)| r.source.value() == source);
    if let Some((i, r)) = existing {
        if r.amount.value() == 0.0 {
            set(setter, &r.amount, amount);
        }
        return Some(i);
    }
    let i = routes
        .iter()
        .position(|r| r.source.value() == Source::None)?;
    let r = &routes[i];
    // La source en dernier : la liaison n'agit qu'une fois complète.
    set(setter, &r.dest, dest);
    set(setter, &r.amount, amount);
    set(setter, &r.source, source);
    Some(i)
}

/// Libère un emplacement.
pub fn remove(routes: &Routes, setter: &ParamSetter, i: usize) {
    let r = &routes[i];
    set(setter, &r.source, r.source.default_plain_value());
    set(setter, &r.dest, r.dest.default_plain_value());
    set(setter, &r.amount, r.amount.default_plain_value());
}

/// Retire une source d'un réglage, doublons compris.
pub fn disconnect(routes: &Routes, setter: &ParamSetter, source: Source, dest: Dest) {
    for (i, _) in onto(routes, dest).filter(|(_, r)| r.source.value() == source) {
        remove(routes, setter, i);
    }
}

/// Destinations à proposer, groupées par source sonore puis par filtre présent, ceux des voix avant ceux des effets.
pub fn dests(present: [bool; FILTERS], effects: [bool; COPIES]) -> impl Iterator<Item = Dest> {
    let at = |first: Dest, i: usize| Dest::from_index(first as usize + i);
    let sources = (0..SOURCES).flat_map(move |s| {
        let position = (s < OSCS).then(|| at(Dest::Osc1Position, s));
        position
            .into_iter()
            .chain([at(Dest::Osc1Level, s), at(Dest::Osc1Pitch, s)])
    });
    let filters = (0..FILTERS)
        .filter(move |&f| present[f])
        .flat_map(move |f| [at(Dest::Filter1Cutoff, f), at(Dest::Filter1Resonance, f)]);
    let effects = (0..COPIES)
        .filter(move |&n| effects[n])
        .map(move |n| at(Dest::EffectFilter1Cutoff, n));
    sources.chain(filters).chain(effects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulation::params::ModParams;

    /// Hôte factice qui applique tout de suite les réglages.
    struct Host;

    impl GuiContextInner for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
        unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, value: f32) {
            // Comme un vrai hôte : la valeur est appliquée.
            unsafe { param._internal_set_normalized_value(value) };
        }
        unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
        fn get_state(&self) -> PluginState {
            unimplemented!()
        }
        fn set_state(&self, _: PluginState) {}
        fn request_restart(&self) {}
    }

    fn slots<'a>(links: impl Iterator<Item = (usize, &'a RouteParams)>) -> Vec<usize> {
        links.map(|(i, _)| i).collect()
    }

    #[test]
    fn une_liaison_se_cree_se_retrouve_et_se_retire() {
        let p = ModParams::default();
        let (r, s) = (&p.routes, &ParamSetter::new(&Host));
        assert_eq!(used(r).count(), 0);
        assert_eq!(connect(r, s, Source::Lfo1, Dest::Osc1Level, 0.25), Some(0));
        assert_eq!(connect(r, s, Source::Env2, Dest::Osc1Pitch, -0.5), Some(1));
        assert_eq!(connect(r, s, Source::Env2, Dest::Osc1Level, 0.1), Some(2));
        assert_eq!(slots(onto(r, Dest::Osc1Level)), [0, 2]);
        assert_eq!(onto(r, Dest::Osc2Level).count(), 0);
        assert_eq!(r[1].amount.value(), -0.5);

        // Déjà reliée : la quantité dosée reste, une quantité nulle est remplacée.
        assert_eq!(connect(r, s, Source::Lfo1, Dest::Osc1Level, 0.9), Some(0));
        assert_eq!(r[0].amount.value(), 0.25);
        set(s, &r[0].amount, 0.0);
        assert_eq!(connect(r, s, Source::Lfo1, Dest::Osc1Level, 0.9), Some(0));
        assert_eq!(r[0].amount.value(), 0.9);

        // Un doublon peut venir de la matrice ou de l'hôte.
        set(s, &r[5].dest, Dest::Osc1Level);
        set(s, &r[5].source, Source::Lfo1);
        disconnect(r, s, Source::Lfo1, Dest::Osc1Level);
        assert_eq!(slots(used(r)), [1, 2]);
        assert_eq!(r[0].amount.value(), 0.0);
        // La place libérée resert.
        assert_eq!(connect(r, s, Source::Wheel, Dest::SubLevel, 0.2), Some(0));
    }

    #[test]
    fn la_matrice_pleine_refuse_une_liaison_de_plus() {
        let p = ModParams::default();
        let (r, s) = (&p.routes, &ParamSetter::new(&Host));
        assert_eq!(connect(r, s, Source::None, Dest::Osc1Level, 0.2), None);
        for (i, dest) in dests([true; FILTERS], [true; COPIES])
            .take(ROUTES)
            .enumerate()
        {
            assert_eq!(connect(r, s, Source::Macro1, dest, 0.2), Some(i));
        }
        assert_eq!(connect(r, s, Source::Macro2, Dest::Osc1Level, 0.2), None);
        assert!(connect(r, s, Source::Macro1, Dest::Osc1Level, 0.2).is_some());
        assert_eq!(used(r).count(), ROUTES);
    }

    #[test]
    fn seuls_les_filtres_presents_sont_proposes() {
        let names = |present, effects| -> Vec<&str> {
            dests(present, effects)
                .map(|d| Dest::variants()[d.to_index()])
                .collect()
        };
        let mut present = [false; FILTERS];
        present[2] = true;
        let some = names(present, std::array::from_fn(|n| n == 1));
        assert_eq!(
            some[..4],
            [
                "Osc 1 Position",
                "Osc 1 Niveau",
                "Osc 1 Hauteur",
                "Osc 2 Position"
            ]
        );
        let filters: Vec<_> = some.iter().filter(|n| n.starts_with("Filtre")).collect();
        assert_eq!(
            filters,
            [
                &"Filtre 3 Coupure",
                &"Filtre 3 Résonance",
                &"Filtre effet 2 Coupure"
            ]
        );
        // Tous présents : chaque destination une seule fois.
        let mut all = names([true; FILTERS], [true; COPIES]);
        all.sort();
        let mut want = Dest::variants().to_vec();
        want.sort();
        assert_eq!(all, want);
    }
}
