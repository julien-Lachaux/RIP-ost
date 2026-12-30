// @ts-check
import { auPas } from './lib.js';

/** Mur de son du bas de page : six sons fabriqués par le navigateur, sans fichier. */

/** @typedef {'kick' | 'basse' | 'clap' | 'charley' | 'acid' | 'sirene'} Son */

const PAS = 60 / 160 / 4; // seizième de temps, en secondes
const NOTES = [55, 55, 110, 55, 65.4, 55, 82.4, 98]; // la mineur

/** @type {AudioContext | undefined} */
let ctx;
/** @type {AudioNode} */
let sortie;
/** @type {AudioBuffer} */
let bruit;

/** Le navigateur n'autorise le son qu'après un geste : tout se crée au premier clic. */
function allume() {
  if (!ctx) {
    ctx = new AudioContext();
    const volume = new GainNode(ctx, { gain: 0.45 });
    // Le slogan ment : un limiteur protège les oreilles et les enceintes.
    sortie = new DynamicsCompressorNode(ctx, { threshold: -10, ratio: 16, attack: 0.002, release: 0.08 });
    sortie.connect(volume).connect(ctx.destination);
    bruit = new AudioBuffer({ length: ctx.sampleRate, sampleRate: ctx.sampleRate });
    bruit.getChannelData(0).forEach((_, i, d) => (d[i] = Math.random() * 2 - 1));
  }
  if (ctx.state === 'suspended') ctx.resume();
  return ctx;
}

/** Volume qui part de v et s'éteint en d secondes. @param {AudioContext} c @param {number} t @param {number} v @param {number} d */
function chute(c, t, v, d) {
  const g = new GainNode(c, { gain: 0 });
  g.gain.setValueAtTime(v, t);
  g.gain.exponentialRampToValueAtTime(0.001, t + d);
  g.connect(sortie);
  return g;
}

/** @param {AudioContext} c @param {number} gain */
function sature(c, gain) {
  const curve = Float32Array.from({ length: 1025 }, (_, i) => Math.tanh((i / 512 - 1) * gain));
  return new WaveShaperNode(c, { curve, oversample: '4x' });
}

/** @param {AudioContext} c @param {number} t @param {number} d @param {BiquadFilterOptions} filtre @param {number} v */
function souffle(c, t, d, filtre, v) {
  const s = new AudioBufferSourceNode(c, { buffer: bruit });
  s.connect(new BiquadFilterNode(c, filtre)).connect(chute(c, t, v, d));
  s.start(t, Math.random() * 0.5, d);
}

/** @type {Record<Son, (c: AudioContext, t: number, pas: number) => void>} */
const SONS = {
  kick(c, t) {
    const o = new OscillatorNode(c);
    o.frequency.setValueAtTime(320, t);
    o.frequency.exponentialRampToValueAtTime(48, t + 0.09);
    o.connect(sature(c, 5)).connect(chute(c, t, 0.9, 0.3));
    o.start(t);
    o.stop(t + 0.32);
  },
  basse(c, t) {
    const o = new OscillatorNode(c, { type: 'sawtooth', frequency: 55 });
    o.connect(new BiquadFilterNode(c, { type: 'lowpass', frequency: 260, Q: 4 })).connect(chute(c, t, 0.6, 0.13));
    o.start(t);
    o.stop(t + 0.15);
  },
  clap(c, t) {
    for (const d of [0, 0.012, 0.024]) souffle(c, t + d, 0.16, { type: 'bandpass', frequency: 1700, Q: 1.2 }, 0.5);
  },
  charley: (c, t) => souffle(c, t, 0.07, { type: 'highpass', frequency: 7500 }, 0.35),
  acid(c, t, pas) {
    const o = new OscillatorNode(c, { type: 'sawtooth', frequency: NOTES[pas % NOTES.length] * 2 });
    const f = new BiquadFilterNode(c, { type: 'lowpass', Q: 17 });
    f.frequency.setValueAtTime(2600, t);
    f.frequency.exponentialRampToValueAtTime(240, t + 0.17);
    o.connect(f).connect(sature(c, 3)).connect(chute(c, t, 0.28, 0.2));
    o.start(t);
    o.stop(t + 0.22);
  },
  sirene(c, t) {
    const o = new OscillatorNode(c, { type: 'square', frequency: 700 });
    const lfo = new OscillatorNode(c, { type: 'triangle', frequency: 2.5 });
    lfo.connect(new GainNode(c, { gain: 320 })).connect(o.frequency);
    o.connect(new BiquadFilterNode(c, { type: 'lowpass', frequency: 2400 })).connect(chute(c, t, 0.16, 1.5));
    for (const n of [o, lfo]) {
      n.start(t);
      n.stop(t + 1.5);
    }
  },
};

/** Relie le mur de son à la page. @param {MediaQueryList} calme animations réduites demandées par le système */
export function branche(calme) {
  const mur = /** @type {HTMLElement} */ (document.querySelector('.sono'));
  const bouton = /** @type {HTMLButtonElement} */ (document.getElementById('boucle'));
  const danseur = /** @type {HTMLElement} */ (mur.querySelector('.danseur'));
  /** @type {Map<string, HTMLElement>} */
  const caissons = new Map([...mur.querySelectorAll('.hp')].map((b) => [/** @type {HTMLElement} */ (b).dataset.son ?? '', /** @type {HTMLElement} */ (b)]));

  /** @param {Son} son */
  const bouge = (son) => {
    if (calme.matches) return;
    caissons.get(son)?.querySelector('.cone')?.animate([{ transform: 'scale(1.18)' }, { transform: 'scale(1)' }], { duration: 170, easing: 'ease-out' });
    if (son === 'kick') danseur.animate([{ transform: 'translateY(0)' }, { transform: 'translateY(-7%)' }, { transform: 'translateY(0)' }], { duration: 300, easing: 'ease-out' });
  };

  let pas = 0;
  for (const [son, b] of caissons) {
    b.addEventListener('click', () => {
      const c = allume();
      SONS[/** @type {Son} */ (son)](c, c.currentTime + 0.01, pas++);
      bouge(/** @type {Son} */ (son));
    });
  }

  /** @type {ReturnType<typeof setInterval> | undefined} */
  let horloge;
  const coupe = () => {
    clearInterval(horloge);
    horloge = undefined;
    bouton.textContent = 'Lancer la boucle';
  };
  bouton.addEventListener('click', () => {
    if (horloge) return coupe();
    const c = allume();
    let prochain = c.currentTime + 0.06;
    let n = 0;
    // Les notes sont posées un peu en avance sur l'horloge audio, plus précise que les minuteries.
    horloge = setInterval(() => {
      while (prochain < c.currentTime + 0.12) {
        for (const son of auPas(n)) {
          SONS[son](c, prochain, n);
          setTimeout(bouge, (prochain - c.currentTime) * 1000, son);
        }
        prochain += PAS;
        n++;
      }
    }, 25);
    bouton.textContent = 'Couper le son';
  });
  // Pas de musique sans bouton visible pour l'arrêter.
  new IntersectionObserver(([e]) => e.isIntersecting || coupe()).observe(mur);
  document.addEventListener('visibilitychange', () => document.hidden && coupe());
}
