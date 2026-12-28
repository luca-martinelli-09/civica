// node --test src/lib/selection-order.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { inListOrder } from './selection-order.ts';

test('le righe scelte seguono l’elenco, non i clic', () => {
	assert.deepEqual(inListOrder(['c', 'a', 'd'], ['a', 'b', 'c', 'd']), ['a', 'c', 'd']);
	assert.deepEqual(inListOrder([], ['a']), []);
});

test('le righe delle altre pagine restano al loro posto', () => {
	assert.deepEqual(inListOrder(['x', 'c', 'y', 'a'], ['a', 'b', 'c']), ['x', 'a', 'y', 'c']);
	assert.deepEqual(inListOrder(['x', 'y'], ['a', 'b']), ['x', 'y']);
});
