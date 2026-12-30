// @ts-check
import { auPas } from './lib.js';

/** Façade de sono du bas de page. Le fichier contient la boucle, puis chaque son seul, joués par RIP-ost. */

/** Début et durée de chaque son dans le fichier, en secondes. @type {Record<string, [number, number]>} */
const SONS = {
  kick: [12.0363, 0.8],
  caisse: [12.9363, 0.8],
  basse: [13.8363, 0.9],
  grondement: [14.8363, 1.4],
  acid: [16.3363, 0.9],
  lead: [17.3363, 1.0],
  accord: [18.4363, 1.0],
  charley: [19.5363, 0.6],
  sirene: [20.2363, 1.5],
  impact: [21.8363, 1.6],
};
const DEBUT = 0.1, DUREE = 513163 / 44100; // la boucle
const PAS = DUREE / 128;
const NIVEAU = 2; // ramène le kick vers 1

/** @type {AudioContext | undefined} */
let ctx;
/** @type {AudioNode} */
let sortie;
/** @type {AnalyserNode} */
let mesure;
/** @type {Promise<AudioBuffer> | undefined} */
let fichier;

/** Le navigateur n'autorise le son qu'après un geste : tout se crée, et se télécharge, au premier clic. */
async function allume() {
  if (!ctx) {
    ctx = new AudioContext();
    const volume = new GainNode(ctx, { gain: 0.35 });
    // Le slogan ment : un limiteur protège les oreilles et les enceintes.
    sortie = new DynamicsCompressorNode(ctx, { threshold: -6, ratio: 16, attack: 0.002, release: 0.08 });
    // Les graves seuls, pour que l'image suive le kick.
    const graves = new BiquadFilterNode(ctx, { type: 'lowpass', frequency: 110 });
    mesure = new AnalyserNode(ctx, { fftSize: 1024 });
    sortie.connect(volume).connect(ctx.destination);
    sortie.connect(graves).connect(mesure);
  }
  const c = ctx;
  if (c.state === 'suspended') c.resume();
  fichier ??= fetch('son/hardtech.mp3')
    .then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(new Error(String(r.status)))))
    .then((octets) => c.decodeAudioData(octets));
  try {
    return { c, buffer: await fichier };
  } catch (e) {
    fichier = undefined; // le prochain clic réessaie
    throw e;
  }
}

/**
 * Relie la façade à la page.
 * @param {MediaQueryList} calme animations réduites demandées par le système
 * @param {(niveau: number, temps: number) => void} ondule reçoit le niveau des graves, de 0 à 1, à chaque image tant que la boucle joue ; 0 à l'arrêt
 */
export function branche(calme, ondule) {
  const mur = /** @type {HTMLElement} */ (document.querySelector('.sono'));
  const bouton = /** @type {HTMLButtonElement} */ (document.getElementById('boucle'));
  const danseur = /** @type {HTMLElement} */ (mur.querySelector('.danseur'));
  /** @type {Map<string, HTMLElement>} */
  const caissons = new Map([...mur.querySelectorAll('.hp')].map((b) => [/** @type {HTMLElement} */ (b).dataset.son ?? '', /** @type {HTMLElement} */ (b)]));

  /** @param {string} son */
  const bouge = (son) => {
    if (calme.matches) return;
    caissons.get(son)?.querySelector('.cone')?.animate([{ transform: 'scale(1.12)' }, { transform: 'scale(1)' }], { duration: 170, easing: 'ease-out' });
    if (son === 'kick') danseur.animate([{ transform: 'translateY(0)' }, { transform: 'translateY(-7%)' }, { transform: 'translateY(0)' }], { duration: 300, easing: 'ease-out' });
  };

  const panne = () => (bouton.textContent = 'Son indisponible, réessaie');
  for (const [son, b] of caissons) {
    b.addEventListener('click', async () => {
      try {
        const { c, buffer } = await allume();
        const source = new AudioBufferSourceNode(c, { buffer });
        source.connect(sortie);
        source.start(0, ...SONS[son]);
        bouge(son);
      } catch {
        panne();
      }
    });
  }

  /** Arrête la boucle, ou annule celle qui se charge. @type {(() => void) | undefined} */
  let coupe;
  bouton.addEventListener('click', async () => {
    if (coupe) return coupe();
    let voulu = true;
    /** @type {AudioBufferSourceNode | undefined} */
    let source;
    coupe = () => {
      voulu = false;
      coupe = undefined;
      source?.stop();
      ondule(0, 0);
      bouton.textContent = 'Lancer la boucle';
    };
    bouton.textContent = 'Couper le son';
    try {
      const { c, buffer } = await allume();
      if (!voulu) return;
      source = new AudioBufferSourceNode(c, { buffer, loop: true, loopStart: DEBUT, loopEnd: DEBUT + DUREE });
      source.connect(sortie);
      const depart = c.currentTime + 0.03;
      source.start(depart, DEBUT);
      const onde = new Float32Array(mesure.fftSize);
      let dernier = -1, niveau = 0;
      requestAnimationFrame(function image() {
        if (!voulu) return;
        const pas = Math.floor((c.currentTime - depart) / PAS);
        if (pas > dernier) auPas(pas).forEach(bouge);
        dernier = pas;
        mesure.getFloatTimeDomainData(onde);
        // Monte d'un coup, redescend en douceur.
        niveau = Math.max(Math.min(1, Math.sqrt(onde.reduce((t, v) => t + v * v, 0) / onde.length) * NIVEAU), niveau * 0.9);
        ondule(calme.matches ? 0 : niveau, c.currentTime);
        requestAnimationFrame(image);
      });
    } catch {
      if (!voulu) return;
      coupe();
      panne();
    }
  });
  // Pas de musique sans bouton visible pour l'arrêter.
  new IntersectionObserver(([e]) => e.isIntersecting || coupe?.()).observe(mur);
  document.addEventListener('visibilitychange', () => document.hidden && coupe?.());
}
