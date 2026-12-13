// node --test src/lib/booking-calendar.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
	capacityAt,
	hourWindow,
	itemsOf,
	lanes,
	slotStarts,
	type Hours
} from './booking-calendar.ts';
import { range } from './calendar.ts';

const iso = (d: Date) => d.toLocaleDateString('sv');

test('il periodo del mese va da lunedì a domenica, per righe intere', () => {
	const { from, to } = range('mese', new Date(2026, 11, 13));
	assert.deepEqual([iso(from), iso(to)], ['2026-11-30', '2027-01-04']);
	const week = range('settimana', new Date(2026, 11, 13));
	assert.deepEqual([iso(week.from), iso(week.to)], ['2026-12-07', '2026-12-14']);
	const day = range('giorno', new Date(2026, 11, 13));
	assert.deepEqual([iso(day.from), iso(day.to)], ['2026-12-13', '2026-12-14']);
});

test('le voci che si sovrappongono si affiancano, le altre prendono tutta la larghezza', () => {
	// 9-10, 9:30-11, 10-10:30 (torna nella prima colonna), 12-13 (da sola)
	const spans = [
		{ start: 540, end: 600 },
		{ start: 570, end: 660 },
		{ start: 600, end: 630 },
		{ start: 720, end: 780 }
	];
	assert.deepEqual(lanes(spans), [
		{ lane: 0, lanes: 2 },
		{ lane: 1, lanes: 2 },
		{ lane: 0, lanes: 2 },
		{ lane: 0, lanes: 1 }
	]);
});

const band: Hours = {
	space_id: 'sala',
	day: '2026-12-14',
	from: '18:00',
	to: '21:00',
	slot_minutes: 90,
	capacity: 30,
	all_day: false
};

test('i turni di una fascia, e la giornata intera in un turno solo', () => {
	assert.deepEqual(slotStarts(band), [1080, 1170]);
	assert.deepEqual(slotStarts({ ...band, all_day: true }), [0]);
});

test('nello spazio coi posti le prenotazioni dello stesso turno sono una voce sola', () => {
	const at = new Date(2026, 11, 14, 18, 0).toISOString();
	const end = new Date(2026, 11, 14, 19, 30).toISOString();
	const b = (status: string, party_size: number, space_id = 'sala') => ({
		space_id,
		starts_at: at,
		ends_at: end,
		status,
		party_size
	});
	const sala = { id: 'sala', shared_capacity: 50 };
	assert.equal(capacityAt([band], sala, at), 30, 'i posti della fascia');
	assert.equal(capacityAt([], sala, at), 50, 'fuori dalle fasce, quelli dello spazio');
	assert.equal(capacityAt([band], { id: 'campo' }, at), null);
	const items = itemsOf(
		[
			b('confirmed', 2),
			b('held', 3),
			b('waitlist', 1),
			b('cancelled', 4),
			b('confirmed', 4, 'campo')
		],
		(x) => (x.space_id === 'sala' ? 30 : null)
	);
	assert.equal(items.length, 2);
	const slot = items.find((i) => i.slot)!.slot!;
	assert.deepEqual([slot.seats, slot.capacity, slot.waitlist, slot.bookings.length], [5, 30, 1, 4]);
});

test('le ore da mostrare allargano le 8-20 quanto serve', () => {
	assert.deepEqual(hourWindow([], []), { from: 8, to: 20 });
	assert.deepEqual(hourWindow([band], [{ start: 410, end: 450 }]), { from: 6, to: 21 });
});
