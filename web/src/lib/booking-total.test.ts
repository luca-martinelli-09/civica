// node --test src/lib/booking-total.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bookingTotal } from './booking-total.ts';

test('senza tariffario conta il prezzo dei turni, null finché non si sceglie', () => {
	assert.equal(bookingTotal([], [], null), null);
	assert.equal(bookingTotal([], [], 0), 0);
	assert.equal(bookingTotal([], [], 1500), 1500);
});

test('col tariffario somma le tariffe scelte', () => {
	const prices = [
		{ code: 'intero', amount_cents: 1000 },
		{ code: 'bimbi', amount_cents: 0 }
	];
	const two = [
		{ code: 'intero', quantity: 2 },
		{ code: 'bimbi', quantity: 3 }
	];
	assert.equal(bookingTotal(prices, two, 999), 2000);
	assert.equal(bookingTotal(prices, [{ code: 'bimbi', quantity: 2 }], 999), 0);
});
