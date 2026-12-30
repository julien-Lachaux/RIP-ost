// node --test docs/lib.test.js
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { auPas, BOUCLE, onde, P, part, systeme, trajet, zoom } from './lib.js';

test('reconnaît le système, sans proposer de plugin à un téléphone', () => {
  const cas = /** @type {const} */ ([
    ['Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0', 0, 'linux'],
    ['Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36', 10, 'windows'],
    ['Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15', 0, 'macos'],
    ['Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15', 5, null],
    ['Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)', 5, null],
    ['Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36', 5, null],
    ['', 0, null],
  ]);
  for (const [ua, doigts, attendu] of cas) assert.equal(systeme(ua, doigts), attendu, ua);
});

test("l'onde reste entre -1 et 1 et part d'un sinus", () => {
  for (const pos of [-1, 0, 0.3, 0.5, 1, 2])
    for (const r of [{}, { sync: 1 }, { filtre: 1 }, { gain: 8 }]) {
      const o = onde(pos, r);
      assert.equal(o.length, P);
      assert.ok(o.every((v) => Math.abs(v) <= 1), `${pos} ${JSON.stringify(r)}`);
    }
  assert.ok(Math.abs(onde(0)[P / 4] - 1) < 1e-6);
});

test("un objet lancé part de la main, touche le bouclier, puis tombe", () => {
  const o = { x0: 0.2, y0: 0.6, x1: 0.7, y1: 0.7, h: 0.4 };
  assert.deepEqual(trajet(0, o), { x: 0.2, y: 0.6 });
  assert.ok(trajet(0.5, o).y < 0.3);
  assert.ok(Math.abs(trajet(1, o).y - trajet(1.0001, o).y) < 1e-3);
  assert.ok(trajet(1.5, o).y > 1);
});

test('part est bornée', () => assert.deepEqual([part(-1, 0, 2), part(1, 0, 2), part(9, 0, 2)], [0, 0.5, 1]));

test('le zoom part de la scène et finit sur le point voulu', () => {
  const o = { depart: [900, 300], arrivee: [500, 450], angle: 40, echelle: 50 };
  assert.deepEqual(zoom(0, o), { u: 0, x: 900, y: 300, angle: 0, echelle: 1 });
  assert.deepEqual(zoom(2, o), { u: 1, x: 500, y: 450, angle: 40, echelle: 50 });
});

test('la boucle fait seize pas, avec un kick sur chaque temps', () => {
  for (const motif of Object.values(BOUCLE)) assert.match(motif, /^[x.]{16}$/);
  for (let pas = 0; pas < 32; pas++) assert.equal(auPas(pas).includes('kick'), pas % 4 === 0);
});
