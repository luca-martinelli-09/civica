// node --test src/lib/booking-pick.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { availability, byDayPart, commonPrice, dayPart, stretch } from './booking-pick.ts';

// orari nell'ora locale di chi esegue il test, come li vede il browser
const at = (h: number) => new Date(2026, 11, 19, h).toISOString();
const slot = (h: number, free = true) => ({ starts_at: at(h), ends_at: at(h + 1), free });

test('parti del giorno: mattina fino alle 12, pomeriggio fino alle 18, poi sera', () => {
	assert.equal(dayPart(at(9)), 'morning');
	assert.equal(dayPart(at(11)), 'morning');
	assert.equal(dayPart(at(12)), 'afternoon');
	assert.equal(dayPart(at(17)), 'afternoon');
	assert.equal(dayPart(at(18)), 'evening');
});

test('raggruppa solo le parti con orari, tenendo la posizione', () => {
	const groups = byDayPart([slot(16), slot(17), slot(18), slot(21)]);
	assert.deepEqual(
		groups.map((g) => [g.part, g.items.map((x) => x.index)]),
		[
			['afternoon', [0, 1]],
			['evening', [2, 3]]
		]
	);
	assert.deepEqual(byDayPart([]), []);
});

test('il prezzo si mostra una volta sola se è lo stesso per tutti', () => {
	assert.equal(commonPrice([500, 500, 500]), 500);
	assert.equal(commonPrice([0, 0]), 0);
	assert.equal(commonPrice([500, 700]), null);
	assert.equal(commonPrice([]), null);
});

test('disponibilità del giorno', () => {
	assert.equal(availability({ free: 0, slots: 6 }), 'full');
	assert.equal(availability({ free: 6, slots: 6 }), 'open');
	assert.equal(availability({ free: 1, slots: 6 }), 'few');
	assert.equal(availability({ free: 1, slots: 1 }), 'open');
	assert.equal(availability({ free: 1, slots: 1, places_left: 2 }), 'few');
	assert.equal(availability({ free: 1, slots: 1, places_left: 40 }), 'open');
});

test('turni di fila: liberi, attaccati e al più max', () => {
	const day = [slot(16), slot(17), slot(18), slot(19, false), slot(20)];
	assert.equal(stretch(day, 0, 2, 3), 3);
	assert.equal(stretch(day, 0, 1, 1), null, 'oltre il massimo');
	assert.equal(stretch(day, 2, 4, 4), null, 'in mezzo uno pieno');
	assert.equal(stretch(day, 2, 1, 4), null, 'prima dell inizio');
	assert.equal(stretch(day, -1, 1, 4), null, 'senza inizio');
	const gap = [slot(16), slot(18)];
	assert.equal(stretch(gap, 0, 1, 2), null, 'non attaccati');
});
