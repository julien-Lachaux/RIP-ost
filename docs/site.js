// @ts-check
import { bord, borne, cran, onde, P, part, repos, systeme, trajet, zoom } from './lib.js';
import { branche } from './son.js';

/** @template {Element} T @param {string} s @returns {T[]} */
const tous = (s) => /** @type {T[]} */ ([...document.querySelectorAll(s)]);
/** Voir final(). */
const RAYON = 34;
const calme = matchMedia('(prefers-reduced-motion: reduce)');
/** Écrans et drapeaux défilent sur place : même condition que « scénique » dans site.css. */
const scenique = matchMedia('(min-height: 560px) and (prefers-reduced-motion: no-preference)');

// Téléchargement : le système reconnu passe en avant, les autres restent visibles.
const sys = systeme(navigator.userAgent, navigator.maxTouchPoints);
if (sys) {
  const carte = document.getElementById(sys);
  const lien = /** @type {HTMLAnchorElement} */ (carte?.querySelector('a.bouton'));
  const principal = /** @type {HTMLAnchorElement} */ (document.getElementById('principal'));
  carte?.classList.add('choisi');
  principal.href = lien.href;
  principal.textContent = lien.textContent;
}

for (const b of tous('button[data-copie]')) {
  b.addEventListener('click', async () => {
    const texte = document.getElementById(/** @type {HTMLElement} */ (b).dataset.copie ?? '')?.textContent ?? '';
    const avant = 'Copier les commandes';
    try {
      await navigator.clipboard.writeText(texte);
      b.textContent = 'Copié';
    } catch {
      b.textContent = 'Copie refusée : sélectionne le texte';
    }
    setTimeout(() => (b.textContent = avant), 2500);
  });
}

/**
 * Table d'ondes en perspective, comme dans le plugin : trames en rouge, onde jouée en blanc.
 * @param {HTMLCanvasElement} c @param {number} pos @param {Parameters<typeof onde>[1]} [r]
 */
function dessine(c, pos, r) {
  const dpr = Math.min(devicePixelRatio, 2);
  const l = c.clientWidth, h = c.clientHeight;
  if (c.width !== Math.round(l * dpr) || c.height !== Math.round(h * dpr)) {
    c.width = Math.round(l * dpr);
    c.height = Math.round(h * dpr);
  }
  const g = /** @type {CanvasRenderingContext2D} */ (c.getContext('2d'));
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  g.clearRect(0, 0, l, h);
  g.lineJoin = 'round';
  const K = 20;
  /** @param {number} p @param {string} couleur @param {number} trait */
  const ligne = (p, couleur, trait) => {
    const o = onde(p, r);
    const larg = l * (0.74 - 0.1 * p), x0 = l * (0.02 + 0.32 * p), y0 = h * (0.7 - 0.36 * p), amp = h * 0.24;
    g.beginPath();
    for (let k = 0; k <= P; k++) g.lineTo(x0 + (larg * k) / P, y0 - amp * o[k % P]);
    g.strokeStyle = couleur;
    g.lineWidth = trait;
    g.stroke();
  };
  for (let k = K - 1; k >= 0; k--) ligne(k / (K - 1), k % 2 ? '#d90d1e' : '#ff4d4d', 1.5);
  ligne(pos, '#ffffff', Math.max(3, l / 180));
}

const [heros, atelier] = /** @type {HTMLCanvasElement[]} */ (tous('canvas'));
const etapes = tous('.etape');
const ecrans = /** @type {HTMLElement} */ (document.querySelector('.ecrans'));
const [rail, vinyle, bras] = /** @type {(HTMLElement | SVGElement)[]} */ (['.rail', '.vinyle', '.bras g'].map((q) => ecrans.querySelector(q)));
const legendes = /** @type {HTMLElement[]} */ (tous('.legendes li'));
const vues = /** @type {HTMLElement[]} */ (tous('.rail img'));
const themes = /** @type {HTMLElement} */ (document.querySelector('.themes'));
const liste = /** @type {HTMLElement} */ (themes.querySelector('.liste'));
const apercu = /** @type {HTMLImageElement} */ (themes.querySelector('.apercu'));
/** Hauteur de la liste de drapeaux qui dépasse de sa fenêtre. */
const surplus = () => Math.max(0, liste.offsetHeight - /** @type {HTMLElement} */ (liste.parentElement).clientHeight);

// Un drapeau choisi change l'interface montrée en dessous.
liste.addEventListener('change', async (e) => {
  const choix = /** @type {HTMLInputElement} */ (e.target);
  /** @type {HTMLElement} */ (themes.querySelector('.nom')).textContent = choix.labels?.[0].textContent?.trim() ?? '';
  const image = new Image();
  image.src = `img/themes/${choix.value}.webp`;
  await image.decode().catch(() => {});
  if (choix.checked) apercu.src = image.src;
});
// Au clavier, la page avance jusqu'au rang du drapeau qui a le focus.
liste.addEventListener('focusin', (e) => {
  if (!scenique.matches) return;
  const rang = /** @type {HTMLElement} */ (/** @type {HTMLElement} */ (e.target).parentElement);
  const cadre = /** @type {HTMLElement} */ (liste.parentElement).getBoundingClientRect(), r = rang.getBoundingClientRect();
  if (r.top >= cadre.top && r.bottom <= cadre.bottom) return;
  const p = borne((rang.offsetTop - r.height * 0.6) / surplus());
  scrollTo({ top: scrollY + themes.getBoundingClientRect().top + innerHeight * 0.1 + p * (themes.offsetHeight - innerHeight * 1.2), behavior: 'instant' });
});
const scene = /** @type {HTMLElement} */ (document.querySelector('.scene'));
const estrade = /** @type {HTMLElement} */ (scene.querySelector('.estrade'));
const [teuf, crs] = /** @type {HTMLElement[]} */ (tous('.estrade > img'));
const cercles = /** @type {SVGCircleElement[]} */ (tous('.basses circle'));
const foule = /** @type {HTMLElement} */ (document.querySelector('.foule'));
const danse = /** @type {HTMLElement} */ (document.querySelector('.danse'));
const fin = /** @type {HTMLElement} */ (document.querySelector('.fin'));
const pied = /** @type {HTMLElement} */ (document.querySelector('footer'));
const tissu = /** @type {SVGGElement} */ (document.querySelector('#tissu'));
const jonction = /** @type {SVGGElement} */ (document.querySelector('#jonction'));
const [cx, cy, pente] = ['x', 'y', 'pente'].map((k) => Number(tissu.dataset[k]));
const danseurs = /** @type {HTMLElement[]} */ (tous('.foule img'));
const defilants = /** @type {HTMLElement[]} */ (tous('[data-sens]'));

/** Qui lance, quand, et jusqu'où : parts de la scène. */
const objets = /** @type {SVGElement[]} */ (tous('.jet')).map((el, i) => ({
  el,
  debut: 0.12 + i * 0.075,
  tours: (i % 2 ? -1 : 1) * (1 + (i % 3) * 0.5),
  x0: [0.2, 0.42, 0.3, 0.48, 0.24][i % 5],
  y0: 0.62,
  x1: 0.6 + (i % 4) * 0.07,
  y1: 0.66 + (i % 3) * 0.05,
  h: 0.26 + (i % 4) * 0.05,
}));

/** Avancée d'un bloc dans la fenêtre : 0 quand il entre par le bas, 1 quand il sort par le haut. @param {Element} el */
const avancee = (el) => {
  const r = el.getBoundingClientRect();
  return { r, vu: r.bottom > 0 && r.top < innerHeight, p: part(innerHeight - r.top, 0, innerHeight + r.height) };
};

/** Où passe la limite entre le rouge et le noir à la fin du zoom, et son angle. @param {number} l @param {number} h */
const jointure = (l, h) => (l / h <= 0.9 ? { centre: [l * 0.5, h * 0.26], angle: 8 } : { centre: [l * 0.37, h * 0.5], angle: 74 });

/** Quand la boucle joue, cette limite ondule avec les graves. @param {number} niveau @param {number} temps */
function ondule(niveau, temps) {
  jonction.style.display = niveau ? 'inline' : 'none';
  if (!niveau) return;
  const l = danse.clientWidth, h = danse.clientHeight;
  const [noir, rouge] = jonction.children;
  noir.setAttribute('d', `M0 0H${l}V${h}H0z`);
  rouge.setAttribute('d', bord({ ...jointure(l, h), rayon: Math.hypot(l, h), force: niveau * Math.min(34, l * 0.045), temps }));
}

/** La foule saute en deux groupes, puis la page zoome dans le bord rouge et noir du drapeau, qui devient le fond de la fin. */
function final() {
  pied.classList.toggle('zoome', !calme.matches);
  const r = pied.getBoundingClientRect();
  if (r.top > innerHeight) return;
  const l = danse.clientWidth, h = danse.clientHeight;
  const k = foule.offsetWidth / 1600;
  const px = foule.offsetLeft + cx * k, py = foule.offsetTop + cy * k;
  const { centre, angle } = jointure(l, h);
  const z = zoom(calme.matches ? 0 : part(-r.top, h * 0.15, h * 1.2), {
    depart: [px, py],
    arrivee: centre,
    angle: angle - pente,
    // Rayon, en unités du dessin, où il n'y a que du rouge et du noir autour du point visé.
    echelle: Math.hypot(l, h) / (RAYON * k),
  });
  const sauts = [0.8, 2.4, 3.2].map((a, i) => (calme.matches ? 0 : -Math.abs(Math.sin((r.top / h) * 7 + (i * Math.PI) / 2)) * a * (1 - z.u)));
  danseurs.forEach((el, i) => (el.style.transform = `translateY(${sauts[i]}%)`));
  foule.style.transformOrigin = `${cx * k}px ${cy * k}px`;
  foule.style.transform = `translate(${z.x - px}px, ${z.y - py}px) rotate(${z.angle}deg) scale(${z.echelle})`;
  foule.style.visibility = z.echelle > 9 ? 'hidden' : 'visible';
  fin.style.opacity = String(1 - part(z.u, 0.05, 0.3));
  // La personne qui porte le drapeau est dans le deuxième dessin : le tissu saute avec lui.
  tissu.setAttribute('transform', `translate(${z.x} ${z.y}) rotate(${z.angle}) scale(${z.echelle * k}) translate(${-cx} ${-cy + sauts[1] * 7.2})`);
}

function peins(/** @type {number} */ intro) {
  let a = avancee(heros);
  const haut = part(scrollY, 0, innerHeight);
  if (a.vu) dessine(heros, calme.matches ? 0.45 : borne(0.45 * intro + 0.55 * haut));

  a = avancee(atelier);
  if (a.vu) {
    // Chaque étape agit quand son texte passe au milieu de la fenêtre, puis reste en place.
    const [t, d, f, s] = etapes.map((e) => {
      const r = e.getBoundingClientRect();
      return part(innerHeight * 0.85 - r.top, 0, r.height * 0.8);
    });
    dessine(atelier, calme.matches ? 1 : t, { sync: d * (1 - f), filtre: f * 0.8 * (1 - s), gain: 1 + 5 * s });
  }

  a = avancee(ecrans);
  if (!scenique.matches) for (const el of [rail, ...vues, ...legendes, liste, apercu]) el.removeAttribute('style');
  else if (a.vu) {
    const p = part(-a.r.top, 0, a.r.height - innerHeight);
    const n = legendes.length, i = cran(p, n);
    rail.style.transform = `translateY(${(-100 * i) / n}%)`;
    // Ne se voit que debout, où l'image dépasse de son cadre.
    vues.forEach((el, k) => (el.style.objectPosition = `${part(p * n - k, 0.08, 0.6) * 100}% 50%`));
    // Le vinyle sort de derrière la fenêtre, comme d'une pochette, puis tourne avec le défilement.
    const sorti = 1 - (1 - part(-a.r.top, -innerHeight * 0.45, innerHeight * 0.35)) ** 3;
    vinyle.style.transform = `translateX(${sorti * (innerWidth > innerHeight ? 62 : 34)}%) rotate(${p * 3.5 + sorti * 0.4}turn)`;
    bras.style.transform = `rotate(${-14 + 14 * sorti + 16 * p}deg)`;
    legendes.forEach((el, k) => {
      el.style.opacity = String(1 - part(Math.abs(i - k), 0, 0.5));
      el.style.transform = `translateY(${(k - i) * 24}px)`;
    });
  }

  a = avancee(themes);
  if (scenique.matches && a.vu) {
    const p = part(-a.r.top, innerHeight * 0.1, a.r.height - innerHeight * 1.1);
    liste.style.transform = `translateY(${-p * surplus()}px)`;
    apercu.style.objectPosition = `${p * 100}% 50%`;
  }

  for (const el of defilants) {
    const v = avancee(el);
    const course = Math.max(0, el.scrollWidth - innerWidth);
    if (v.vu) el.style.transform = calme.matches ? '' : `translateX(${-course * (el.dataset.sens === '-' ? 1 - v.p : v.p)}px)`;
  }

  final();

  const v = avancee(scene);
  if (v.vu) {
    const p = calme.matches ? 0.62 : part(-v.r.top, -innerHeight * 0.5, v.r.height - innerHeight);
    const l = estrade.clientWidth, h = estrade.clientHeight;
    teuf.style.transform = `translateX(${(p - 0.5) * l * 0.05}px)`;
    crs.style.transform = `translateX(${(p - 0.4) * l * 0.1}px)`;
    cercles.forEach((c, i) => {
      const u = (p * 2.2 + i / cercles.length) % 1;
      c.setAttribute('r', String(60 + u * 1100));
      c.style.opacity = String((1 - u) * 0.8);
    });
    for (const o of objets) {
      const t = (p - o.debut) / 0.24;
      const { x, y } = trajet(borne(t, 0, 2), o);
      o.el.style.transform = `translate(${x * l}px, ${y * h}px) translate(-50%, -50%) rotate(${t * o.tours}turn)`;
      o.el.style.visibility = t > 0 && t < 1.7 ? 'visible' : 'hidden';
    }
  }
}

branche(calme, ondule);

let prevu = false;
const demande = () => {
  if (prevu) return;
  prevu = true;
  requestAnimationFrame(() => {
    prevu = false;
    peins(1);
  });
};
addEventListener('scroll', demande, { passive: true });
addEventListener('resize', demande);
// Quand un geste s'arrête à cheval sur deux sections, la page finit le mouvement. Elle n'intercepte ni la molette ni les
// touches. Tab, les liens et la barre de défilement gardent leur position. Un navigateur sans « scrollend » défile librement.
const limites = tous('main > section + section, footer, .bout');
let depart = scrollY, geste = false;
for (const type of ['wheel', 'touchmove']) addEventListener(type, () => (geste = true), { passive: true });
addEventListener('keydown', (e) => (geste = ['ArrowDown', 'ArrowUp', 'PageDown', 'PageUp', ' '].includes(e.key) && !(/** @type {Element} */ (e.target).matches('input, button, summary'))));
document.addEventListener('scrollend', () => {
  const y = scrollY, h = innerHeight;
  const bord = limites.map((el) => y + el.getBoundingClientRect().top).find((b) => b > y + 1 && b < y + h - 1);
  const but = bord && geste && scenique.matches ? repos(depart, y, Math.round(bord), h) : y;
  geste = false;
  depart = but;
  if (Math.abs(but - y) > 1) scrollTo({ top: but, behavior: 'smooth' });
});
scenique.addEventListener('change', demande);
calme.addEventListener('change', demande);

if (calme.matches || scrollY > innerHeight) peins(1);
else {
  const debut = performance.now();
  requestAnimationFrame(function entree(t) {
    const u = borne((t - debut) / 1600);
    peins(1 - (1 - u) ** 3);
    if (u < 1) requestAnimationFrame(entree);
  });
}
