// node --test src/lib/dirty.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { changed, snapshot } from './dirty.ts';

test('lo stesso modulo, anche ricostruito con le chiavi in altro ordine, non è cambiato', () => {
	const saved = snapshot({ name: 'Corso', style: { radius: 'm', font: 'sans' }, tags: ['a'] });
	assert.equal(
		changed(saved, { tags: ['a'], style: { font: 'sans', radius: 'm' }, name: 'Corso' }),
		false
	);
});

test('un valore diverso è una modifica, e rimetterlo com’era la toglie', () => {
	const form = { name: 'Corso', price: 1000, active: true };
	const saved = snapshot(form);
	assert.equal(changed(saved, { ...form, price: 1200 }), true);
	assert.equal(changed(saved, { ...form, active: false }), true);
	assert.equal(changed(saved, { ...form, tags: ['nuovo'] }), true);
	assert.equal(changed(saved, { ...form }), false);
});

test('date, insiemi e file si confrontano per valore', () => {
	const file = new File(['x'], 'foto.jpg', { lastModified: 1 });
	const saved = snapshot({ day: new Date(0), ids: new Set([1, 2]), photo: file });
	assert.equal(
		changed(saved, {
			day: new Date(0),
			ids: new Set([1, 2]),
			photo: new File(['x'], 'foto.jpg', { lastModified: 1 })
		}),
		false
	);
	assert.equal(changed(saved, { day: new Date(1), ids: new Set([1, 2]), photo: file }), true);
	assert.equal(changed(saved, { day: new Date(0), ids: new Set([1]), photo: file }), true);
	assert.equal(changed(saved, { day: new Date(0), ids: new Set([1, 2]), photo: null }), true);
});

test('prima della fotografia nulla risulta cambiato', () => {
	assert.equal(changed(null, { name: 'x' }), false);
	assert.equal(snapshot(undefined), 'null');
});
