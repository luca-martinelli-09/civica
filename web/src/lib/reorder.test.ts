// node --test src/lib/reorder.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { dropIndex, moveItem } from './reorder.ts';

test('moveItem sposta senza toccare l’originale', () => {
	const list = ['a', 'b', 'c', 'd'];
	assert.deepEqual(moveItem(list, 0, 2), ['b', 'c', 'a', 'd']);
	assert.deepEqual(moveItem(list, 3, 0), ['d', 'a', 'b', 'c']);
	assert.deepEqual(moveItem(list, 1, 1), list);
	assert.deepEqual(moveItem(list, 0, 4), list);
	assert.deepEqual(moveItem(list, -1, 0), list);
	assert.deepEqual(list, ['a', 'b', 'c', 'd']);
});

test('dropIndex conta le metà sopra il puntatore, esclusa la riga trascinata', () => {
	// righe alte 20 a partire da 0: metà a 10, 30, 50
	const mids = [10, 30, 50];
	assert.equal(dropIndex(mids, 0, 5), 0);
	assert.equal(dropIndex(mids, 0, 35), 1);
	assert.equal(dropIndex(mids, 0, 60), 2);
	assert.equal(dropIndex(mids, 2, 0), 0);
	assert.equal(dropIndex(mids, 2, 31), 2);
	assert.equal(dropIndex(mids, 2, 29), 1);
});
