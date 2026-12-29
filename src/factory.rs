//! Presets d'origine, compilés dans le plugin. Un réglage absent d'un fichier garde sa valeur par défaut.

pub struct Preset {
    pub category: &'static str,
    /// Unique dans la liste.
    pub name: &'static str,
    pub json: &'static str,
}

macro_rules! preset {
    ($category:literal, $name:literal, $file:literal) => {
        Preset {
            category: $category,
            name: $name,
            json: include_str!(concat!("../presets/", $file, ".ripost")),
        }
    };
}

/// Rangés par famille de sons, puis par style de musique.
pub const FACTORY: &[Preset] = &[
    preset!("Départ", "Init", "Init"),
    preset!("Basses", "Basse ronde", "basse_ronde"),
    preset!("Basses", "Basse acide", "basse_acide"),
    preset!("Basses", "Basse FM", "basse_fm"),
    preset!("Basses", "Basse épaisse", "basse_epaisse"),
    preset!("Basses", "Basse électrique", "basse_electrique"),
    preset!("Basses", "Basse rythmique", "basse_rythmique"),
    preset!("Leads", "Lead classique", "lead_classique"),
    preset!("Leads", "Lead sync", "lead_sync"),
    preset!("Leads", "Lead console", "lead_console"),
    preset!("Leads", "Lead supersaw", "lead_supersaw"),
    preset!("Leads", "Lead vocal", "lead_vocal"),
    preset!("Leads", "Lead flûte", "lead_flute"),
    preset!("Nappes", "Nappe chaude", "nappe_chaude"),
    preset!("Nappes", "Nappe cristal", "nappe_cristal"),
    preset!("Nappes", "Nappe chorale", "nappe_chorale"),
    preset!("Nappes", "Nappe souffle", "nappe_souffle"),
    preset!("Nappes", "Cordes d'ensemble", "cordes_ensemble"),
    preset!("Nappes", "Nappe mouvante", "nappe_mouvante"),
    preset!("Plucks", "Pluck simple", "pluck_simple"),
    preset!("Plucks", "Corde pincée", "corde_pincee"),
    preset!("Plucks", "Kalimba", "kalimba"),
    preset!("Plucks", "Pluck trance", "pluck_trance"),
    preset!("Plucks", "Clavinet", "clavinet"),
    preset!("Plucks", "Piano électrique", "piano_electrique"),
    preset!("Percussions", "Grosse caisse", "grosse_caisse"),
    preset!("Percussions", "Caisse claire", "caisse_claire"),
    preset!("Percussions", "Charley fermé", "charley_ferme"),
    preset!("Percussions", "Charley ouvert", "charley_ouvert"),
    preset!("Percussions", "Tom", "tom"),
    preset!("Percussions", "Claquement de mains", "claquement"),
    preset!("Effets", "Montée", "montee"),
    preset!("Effets", "Chute", "chute"),
    preset!("Effets", "Impact", "impact"),
    preset!("Effets", "Vent", "vent"),
    preset!("Effets", "Sirène", "sirene"),
    preset!("Effets", "Robot", "robot"),
    preset!("Techno", "Kick techno", "kick_techno"),
    preset!("Techno", "Grondement techno", "grondement_techno"),
    preset!("Techno", "Basse contretemps", "basse_contretemps"),
    preset!("Techno", "Accord dub (mineur)", "accord_dub"),
    preset!("Techno", "Lead hypnotique", "boucle_hypnotique"),
    preset!("Techno", "Percussion métallique", "percussion_metal"),
    preset!("Hard tech", "Kick hard tech", "kick_hard_tech"),
    preset!("Hard tech", "Basse hard tech", "basse_hard_tech"),
    preset!("Hard tech", "Accord rave (mineur)", "accord_rave"),
    preset!("Hard tech", "Lead hard tech", "lead_hard_tech"),
    preset!("Hard tech", "Caisse hard tech", "caisse_hard_tech"),
    preset!("Hard tech", "Montée hard tech", "montee_hard_tech"),
    preset!("Frenchcore", "Kick frenchcore", "kick_frenchcore"),
    preset!("Frenchcore", "Basse frenchcore", "basse_frenchcore"),
    preset!("Frenchcore", "Screech frenchcore", "screech_frenchcore"),
    preset!("Frenchcore", "Hoover", "hoover"),
    preset!("Frenchcore", "Lead frenchcore", "lead_frenchcore"),
    preset!("Frenchcore", "Alarme de teuf", "alarme"),
    preset!("Acidcore", "Acid scie", "acid_scie"),
    preset!("Acidcore", "Acid carrée", "acid_carree"),
    preset!("Acidcore", "Acid saturée", "acid_saturee"),
    preset!("Acidcore", "Acid hurlante", "acid_hurlante"),
    preset!("Acidcore", "Acid double", "acid_double"),
    preset!("Acidcore", "Kick acidcore", "kick_acidcore"),
    preset!("Tribe", "Kick tribe", "kick_tribe"),
    preset!("Tribe", "Basse tribe", "basse_tribe"),
    preset!("Tribe", "Pouet tribe", "pouet_tribe"),
    preset!("Tribe", "Lead tribe", "lead_tribe"),
    preset!("Tribe", "Percussion tribe", "percussion_tribe"),
    preset!("Tribe", "Séquence tribe", "sequence_tribe"),
    preset!("Mentalcore", "Kick mentalcore", "kick_mentalcore"),
    preset!("Mentalcore", "Bourdon mental", "bourdon_mental"),
    preset!("Mentalcore", "Texture mentale", "texture_mentale"),
    preset!("Mentalcore", "Séquence mentale", "sequence_mentale"),
    preset!("Mentalcore", "Cri mental", "cri_mental"),
    preset!("Mentalcore", "Impact mental", "impact_mental"),
];

#[cfg(test)]
mod tests {
    use nice_plug::midi::{Channel, Key, VoiceID};
    use nice_plug::params::internals::ParamPtr;
    use nice_plug::plugin::{ParamValue, PluginState};
    use nice_plug::prelude::*;

    use super::*;
    use crate::filter::{Coeffs, Filter, FilterType};
    use crate::params::SynthParams;
    use crate::{RipOst, banks, presets};

    const SAMPLE_RATE: f32 = 44_100.0;

    /// Plugin prêt à jouer le preset, comme après un chargement par l'hôte.
    fn plugin(state: &PluginState) -> RipOst {
        let mut plugin = RipOst::default();
        let params = plugin.params.clone();
        params.deserialize_fields(&state.fields);
        for (id, ptr, _) in params.param_map() {
            let plain = match state.params[&id] {
                ParamValue::F32(v) => v,
                ParamValue::I32(v) => v as f32,
                ParamValue::Bool(v) => f32::from(v),
                ref other => panic!("{id} : {other:?}"),
            };
            // SAFETY: `params` vit plus longtemps que ses pointeurs.
            unsafe {
                ptr._internal_set_normalized_value(ptr.preview_normalized(plain));
                ptr._internal_update_smoother(SAMPLE_RATE, true);
            }
        }
        plugin.engine.set_sample_rate(SAMPLE_RATE);
        plugin.effects = crate::effects::Effects::new(SAMPLE_RATE);
        for (o, osc) in params.osc.iter().enumerate() {
            osc.wavetable.load();
            assert_eq!(osc.wavetable.error(), None);
            plugin
                .engine
                .swap_table(o, osc.wavetable.take_ready().unwrap());
        }
        plugin.engine.modulation.set_transport(Some(120.0), None);
        plugin
    }

    fn note(key: u8, velocity: f32, on: bool) -> NoteEvent<()> {
        let (timing, voice_id) = (0, VoiceID::Wildcard);
        let (channel, key) = (Channel::Number(0), Key::Number(key));
        if on {
            NoteEvent::NoteOn {
                timing,
                voice_id,
                channel,
                key,
                velocity,
            }
        } else {
            NoteEvent::NoteOff {
                timing,
                voice_id,
                channel,
                key,
                velocity,
            }
        }
    }

    /// Crête et niveau moyen de la seconde la plus forte.
    fn play(state: &PluginState, keys: &[u8], hold: f32, full: bool) -> (f32, f32) {
        let mut plugin = plugin(state);
        if full {
            plugin.engine.modulation.wheel = 1.0;
            plugin.engine.modulation.pressure = 1.0;
        }
        let velocity = if full { 1.0 } else { 0.8 };
        plugin.prepare();
        for &key in keys {
            plugin.handle(note(key, velocity, true));
        }
        plugin.prepare();
        plugin
            .effects
            .prepare(&plugin.params.effects.settings(120.0));
        let (hold, second) = ((hold * SAMPLE_RATE) as usize, SAMPLE_RATE as usize);
        let (mut peak, mut loudest, mut energy) = (0.0f32, 0.0f32, 0.0f32);
        for i in 0.. {
            if i == hold {
                keys.iter()
                    .for_each(|&k| plugin.handle(note(k, 0.0, false)));
                plugin.prepare();
            }
            // Encore une demi-seconde de queue d'effets une fois les voix finies.
            if i > hold + second / 2 && plugin.engine.active_voices() == 0 {
                break;
            }
            assert!(i < hold + 15 * second, "une voix ne s'éteint pas");
            for x in plugin.tick() {
                assert!(x.is_finite());
                peak = peak.max(x.abs());
                energy += x * x / 2.0;
            }
            if (i + 1) % second == 0 {
                loudest = loudest.max(energy);
                energy = 0.0;
            }
        }
        (peak, (loudest.max(energy) / SAMPLE_RATE).sqrt())
    }

    /// Chaque preset de la catégorie s'entend et ne dépasse pas 0 dB, même macros, molette et pression à fond.
    fn check(category: &str, hold: f32) {
        let mut count = 0;
        for preset in FACTORY.iter().filter(|p| p.category == category) {
            count += 1;
            let mut state = presets::parse(preset.json.as_bytes()).unwrap();
            let chord = [48, 55, 60, 64];
            let results = [&[36][..], &chord].map(|keys| play(&state, keys, hold, false));
            for n in 1..=4 {
                state
                    .params
                    .insert(format!("macro_{n}"), ParamValue::F32(1.0));
            }
            let (full, _) = play(&state, &chord, hold, true);
            println!("MESURE {} {results:?} {full}", preset.name);
            for (peak, level) in results {
                assert!(level > 0.01, "{} trop faible : {level}", preset.name);
                assert!(peak < 1.0, "{} sature : {peak}", preset.name);
            }
            assert!(full < 1.0, "{} sature à fond : {full}", preset.name);
        }
        assert!(count > 0);
    }

    #[test]
    fn les_basses_sonnent() {
        check("Départ", 1.0);
        check("Basses", 1.0);
    }

    #[test]
    fn les_leads_sonnent() {
        check("Leads", 1.0);
    }

    #[test]
    fn les_nappes_sonnent() {
        check("Nappes", 2.5);
    }

    #[test]
    fn les_plucks_sonnent() {
        check("Plucks", 1.0);
    }

    #[test]
    fn les_percussions_sonnent() {
        check("Percussions", 0.5);
    }

    #[test]
    fn les_effets_sonnent() {
        check("Effets", 5.5);
    }

    #[test]
    fn la_techno_sonne() {
        check("Techno", 1.0);
    }

    #[test]
    fn la_hard_tech_sonne() {
        check("Hard tech", 4.5);
    }

    #[test]
    fn la_frenchcore_sonne() {
        check("Frenchcore", 1.0);
    }

    #[test]
    fn l_acidcore_sonne() {
        check("Acidcore", 1.0);
    }

    #[test]
    fn la_tribe_sonne() {
        check("Tribe", 1.0);
    }

    #[test]
    fn la_mentalcore_sonne() {
        check("Mentalcore", 4.0);
    }

    /// Énergie au-dessus de 500 Hz par rapport au total, en dB, pour un do 1. Sans l'attaque, dont le claquement et la chute
    /// de hauteur sont déjà aigus.
    fn bright(state: &PluginState) -> f32 {
        let mut plugin = plugin(state);
        plugin.prepare();
        plugin.handle(note(36, 0.8, true));
        plugin.prepare();
        plugin
            .effects
            .prepare(&plugin.params.effects.settings(120.0));
        let coeffs = Coeffs::new(500.0 / SAMPLE_RATE, 0.0);
        let mut filter = Filter::default();
        let (mut high, mut total) = (0.0, 0.0);
        for i in 0..SAMPLE_RATE as usize {
            let x = plugin.tick();
            let [l, r] = filter.process(FilterType::High, &coeffs, x);
            if i > SAMPLE_RATE as usize / 10 {
                total += x[0] * x[0] + x[1] * x[1];
                high += l * l + r * r;
            }
        }
        10.0 * (high / total).log10()
    }

    /// Les sons les plus durs embarquent une chaîne complète, qui ajoute de vraies harmoniques.
    #[test]
    fn les_effets_saturent_les_styles_durs() {
        const CHAIN: [&str; 4] = ["dist", "fxfilter", "eq", "comp"];
        let styles = ["Frenchcore", "Hard tech", "Acidcore"];
        for preset in FACTORY.iter().filter(|p| styles.contains(&p.category)) {
            let mut state = presets::parse(preset.json.as_bytes()).unwrap();
            for kind in CHAIN {
                let placed = matches!(state.params[&format!("{kind}_position_1")], ParamValue::I32(n) if n > 0);
                assert!(placed, "{} : {kind} absent", preset.name);
            }
            let wet = bright(&state);
            for (id, value) in &mut state.params {
                if id.contains("_position_") && matches!(value, ParamValue::I32(_)) {
                    *value = ParamValue::I32(0);
                }
            }
            let dry = bright(&state);
            // Un son déjà aigu à sec, comme une sirène, n'a rien à gagner de plus.
            let saturated = wet > -16.0 && wet > dry - 2.0;
            assert!(
                saturated,
                "{} : {dry} dB à sec, {wet} avec effets",
                preset.name
            );
        }
    }

    /// La lecture ignore un réglage inconnu et ramène une valeur dans ses limites : ici, ce serait une faute de frappe.
    #[test]
    fn les_fichiers_ne_contiennent_que_des_reglages_valides() {
        let defaults = SynthParams::default();
        let known = defaults.param_map();
        for (i, preset) in FACTORY.iter().enumerate() {
            let name = preset.name;
            assert!(FACTORY[..i].iter().all(|p| p.name != name), "{name}");
            let raw: PluginState = serde_json::from_str(preset.json).unwrap();
            let read = presets::parse(preset.json.as_bytes()).unwrap();
            for (id, value) in &raw.params {
                let Some((_, ptr, _)) = known.iter().find(|(k, _, _)| k == id) else {
                    panic!("{name} : {id} n'existe pas");
                };
                let same = match (value, &read.params[id]) {
                    (ParamValue::F32(a), ParamValue::F32(b)) => a == b,
                    (ParamValue::I32(a), ParamValue::I32(b)) => a == b,
                    (ParamValue::Bool(a), ParamValue::Bool(b)) => a == b,
                    (ParamValue::String(a), ParamValue::I32(_)) => match ptr {
                        // SAFETY: `defaults` vit plus longtemps que ses pointeurs.
                        ParamPtr::EnumParam(p) => unsafe { (**p).set_from_id(a) },
                        _ => false,
                    },
                    _ => false,
                };
                assert!(same, "{name} : {id} vaut {value:?}");
            }
            for (key, value) in &raw.fields {
                assert_eq!(read.fields.get(key), Some(value), "{name} : {key}");
                let table: String = serde_json::from_str(value).unwrap();
                assert!(banks::find(&table).is_some(), "{name} : {table}");
            }
        }
    }
}
