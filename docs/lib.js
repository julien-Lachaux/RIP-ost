// @ts-check
/** Fonctions sans page web, testées par lib.test.js. */

/** @typedef {'linux' | 'windows' | 'macos'} Systeme */

/**
 * Système de la personne qui visite, ou null si RIP-ost n'existe pas pour lui (téléphone, tablette) ou s'il est inconnu.
 * @param {string} ua navigator.userAgent
 * @param {number} doigts navigator.maxTouchPoints : un iPad se présente comme un Mac, mais tactile
 * @returns {Systeme | null}
 */
export function systeme(ua, doigts = 0) {
  if (/android|iphone|ipad|ipod|cros/i.test(ua)) return null;
  if (/windows/i.test(ua)) return 'windows';
  if (/macintosh|mac os x/i.test(ua)) return doigts > 1 ? null : 'macos';
  return /linux|x11/i.test(ua) ? 'linux' : null;
}

/** @param {number} v @param {number} a @param {number} b */
export const borne = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));

/** Part de v entre a et b, de 0 à 1. @param {number} v @param {number} a @param {number} b */
export const part = (v, a, b) => borne((v - a) / (b - a));

const H = 28; // harmoniques
export const P = 192; // points par cycle
const SINUS = Float32Array.from({ length: P }, (_, i) => Math.sin((2 * Math.PI * i) / P));

/** Niveau de l'harmonique h dans chaque forme : sinus, triangle, dent de scie, carré. @param {number} h */
const formes = (h) => {
  const impair = h % 2;
  return [
    h === 1 ? 1 : 0,
    impair ? ((h % 4 === 1 ? 1 : -1) * 0.81) / (h * h) : 0,
    0.6 * ((impair ? 1 : -1) / h),
    impair ? 1.1 / h : 0,
  ];
};
// Facteur de Lanczos : sans lui, les bords de la dent de scie et du carré ondulent.
const NIVEAUX = Array.from({ length: H }, (_, i) => {
  const a = (Math.PI * (i + 1)) / (H + 1);
  return formes(i + 1).map((n) => (i ? (n * Math.sin(a)) / a : n));
});

/**
 * Un cycle de l'onde, entre -1 et 1.
 * @param {number} pos position dans la table, de 0 à 1
 * @param {{ sync?: number, filtre?: number, gain?: number }} [r] sync et filtre de 0 à 1, gain d'au moins 1
 */
export function onde(pos, { sync = 0, filtre = 0, gain = 1 } = {}) {
  const x = borne(pos) * 3;
  const i = Math.min(2, Math.floor(x));
  const coupure = H * (1 - filtre) + 1.6 * filtre;
  const cycle = new Float32Array(P);
  for (let h = 1; h <= H; h++) {
    const n = NIVEAUX[h - 1];
    const niveau = (n[i] + (n[i + 1] - n[i]) * (x - i)) / (filtre ? 1 + (h / coupure) ** 4 : 1);
    if (niveau) for (let k = 0; k < P; k++) cycle[k] += niveau * SINUS[(h * k) % P];
  }
  const rapport = 1 + 1.6 * sync;
  return Float32Array.from(cycle, (_, k) => {
    const v = cycle[Math.floor(k * rapport) % P];
    return borne(gain > 1 ? Math.tanh(v * gain) : v, -1, 1);
  });
}

/**
 * Trajet d'un objet lancé : arc jusqu'au bouclier (t de 0 à 1), puis chute (t au-delà de 1).
 * Positions en parts de la scène, y vers le bas.
 * @param {number} t @param {{ x0: number, y0: number, x1: number, y1: number, h: number }} o
 */
export function trajet(t, { x0, y0, x1, y1, h }) {
  if (t <= 1) return { x: x0 + (x1 - x0) * t, y: y0 + (y1 - y0) * t - 4 * h * t * (1 - t) };
  const u = t - 1;
  return { x: x1 - 0.06 * u, y: y1 + 1.4 * u * u };
}

/**
 * Zoom vers un point, à vitesse apparente constante.
 * @param {number} t de 0 à 1
 * @param {{ depart: number[], arrivee: number[], angle: number, echelle: number }} o le point visé passe de depart à arrivee
 */
export function zoom(t, { depart, arrivee, angle, echelle }) {
  const v = borne(t);
  const u = v * v * (3 - 2 * v);
  /** @param {number} a @param {number} b */
  const entre = (a, b) => a + (b - a) * u;
  return { u, x: entre(depart[0], arrivee[0]), y: entre(depart[1], arrivee[1]), angle: angle * u, echelle: echelle ** u };
}

/**
 * Écran affiché, de 0 à n - 1 : chacun reste en place, puis laisse vite passer le suivant.
 * @param {number} t avancée dans la section, de 0 à 1 @param {number} n
 */
export function cran(t, n) {
  const x = borne(t) * n;
  const i = Math.min(n - 1, Math.floor(x));
  const u = i === n - 1 ? 0 : part(x - i, 0.62, 1);
  return i + u * u * (3 - 2 * u);
}

/** Partition de docs/son/hardtech.mp3, huit mesures à 165 à la noire : elle ne sert qu'à faire bouger la façade. */
export const BOUCLE = {
  kick: 'x...x...x...x...x...x...x...x...x...x...x...x...x...x...x..xx.xxx...x...x...x...x...x...x...x...x...x...x...x...x...x...xxxxxxxx',
  caisse: '....x.......x.......x.......x..x....x.......x.......x.......x.xx....x.......x.......x.......x..x....x.......x.......x...x.x.xxxx',
  basse: '..xx..xx..xx..xx..xx..xx..xx..xx..xx..xx..xx..xx..xx..xx..xx......xx..xx..xx..xx..xx..xx..xx..xx..xx..xx..xx..xx..xx..xx........',
  grondement: 'x...............x...............x...............x...............x...............x...............x.......x.......x...............',
  acid: 'x.xx.x.xx.xx.x.xx.xx.x.xx.x.x.x.x.xx.x.xx.xx.x.xx.xx.x.xx.x.x.x.........................................................xxxxxxxx',
  lead: '............................................................x.x.x..x..x.x..x..x.x..x..x.x..x..x.x..x..x.x..x..x.x..x..x.x.......',
  accord: '..x..x....x.......x..x....x..x....x..x....x.......x..x....x..x....x.......x.......x.......x..x....x.......x.....................',
  charley: '..x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x...x.',
  sirene: '................................................x...............................................................x...............',
  impact: 'x...............................................................x...............................................................',
};

/** Sons joués au pas donné. @param {number} pas */
export const auPas = (pas) => /** @type {(keyof typeof BOUCLE)[]} */ (Object.keys(BOUCLE)).filter((s) => BOUCLE[s][pas % 128] === 'x');

/**
 * Bord ondulé entre le rouge et le noir : tracé SVG du côté rouge, assez grand pour couvrir la fenêtre.
 * @param {{ centre: number[], angle: number, rayon: number, force: number, temps: number }} o angle en degrés, force en pixels, temps en secondes
 */
export function bord({ centre: [x, y], angle, rayon, force, temps }) {
  const a = (angle * Math.PI) / 180, dx = Math.cos(a), dy = Math.sin(a);
  /** @param {number} s le long du bord @param {number} n vers le rouge */
  const point = (s, n) => `${(x + dx * s - dy * n).toFixed(1)} ${(y + dy * s + dx * n).toFixed(1)}`;
  const points = [point(-rayon, rayon)];
  for (let s = -rayon; s <= rayon; s += 12) points.push(point(s, force * (0.7 * Math.sin(s / 58 - temps * 9) + 0.3 * Math.sin(s / 23 + temps * 13))));
  return `M${points.join('L')}L${point(rayon, rayon)}z`;
}

/**
 * Où finir un défilement qui s'arrête à cheval sur deux sections, pour qu'une seule remplisse la fenêtre.
 * Un geste parti du bord d'une section passe toujours à la suivante : même un petit cran de molette fait avancer.
 * @param {number} depart position avant le geste @param {number} y position d'arrêt
 * @param {number} limite début de la section du dessous @param {number} h hauteur de la fenêtre
 */
export function repos(depart, y, limite, h) {
  const fin = limite - h;
  if (y <= fin || y >= limite) return y;
  if (y > depart) return depart < fin - h * 0.05 && y - fin < h * 0.2 ? fin : limite;
  return depart > limite + h * 0.05 && limite - y < h * 0.2 ? limite : fin;
}
