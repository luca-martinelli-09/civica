// node --test src/lib/booking-calendar.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
	capacityAt,
	dropProblem,
	hourWindow,
	instantAt,
	itemsOf,
	landingAt,
	lanes,
	movable,
	dragOf,
	moveTo,
	resizeTo,
	runLength,
	slotsOf,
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

test('trascinata: inizio sul turno più vicino, stessa durata, chiusa fuori dalle fasce', () => {
	// 9-12 a turni di un'ora, 15-17 a turni di mezz'ora
	const bands: Hours[] = [
		{
			space_id: 's',
			day: '2026-12-14',
			from: '09:00',
			to: '12:00',
			slot_minutes: 60,
			all_day: false
		},
		{
			space_id: 's',
			day: '2026-12-14',
			from: '15:00',
			to: '17:00',
			slot_minutes: 30,
			all_day: false
		}
	];
	const slots = slotsOf(bands);
	assert.equal(slots.length, 7);
	assert.deepEqual(moveTo(slots, 615, 60), { start: 600, end: 660, slots: 1 });
	assert.deepEqual(moveTo(slots, 935, 60), { start: 930, end: 990, slots: 2 });
	// due ore dalle 11 escono dalla fascia
	assert.equal(moveTo(slots, 660, 120).slots, null);
	assert.equal(runLength(slots, 540, 720), 3);
	assert.equal(runLength(slots, 570, 630), null);
	// senza fasce: al quarto d'ora, chiusa
	assert.deepEqual(moveTo([], 607, 60), { start: 600, end: 660, slots: null });
});

test('allungata dal fondo: la fine sui turni di fila, almeno uno', () => {
	const slots = slotsOf([
		{ space_id: 's', day: 'd', from: '09:00', to: '12:00', slot_minutes: 60, all_day: false }
	]);
	assert.deepEqual(resizeTo(slots, 540, 700, 600), { start: 540, end: 720, slots: 3 });
	assert.deepEqual(resizeTo(slots, 540, 500, 600), { start: 540, end: 600, slots: 1 });
	assert.deepEqual(resizeTo(slots, 545, 700, 600), { start: 545, end: 600, slots: null });
});

test("posto d'arrivo: passato, chiuso, occupato o oltre i posti", () => {
	const target = { start: 600, end: 660, slots: 1, past: false };
	const other = { start: 630, end: 690, party: 3 };
	assert.equal(dropProblem(target, [], 1, null), null);
	assert.equal(dropProblem({ ...target, past: true }, [], 1, null), 'past');
	assert.equal(dropProblem({ ...target, slots: null }, [], 1, null), 'closed');
	assert.equal(dropProblem(target, [other], 1, null), 'busy');
	assert.equal(dropProblem(target, [{ ...other, start: 660 }], 1, null), null, 'si toccano');
	assert.equal(dropProblem(target, [other], 2, 5), null);
	assert.equal(dropProblem(target, [other], 3, 5), 'busy');
});

test('si spostano solo le aperte non ancora iniziate', () => {
	const now = new Date(2026, 11, 13, 12);
	const at = instantAt('2026-12-13', 13 * 60).toISOString();
	assert.equal(movable({ status: 'confirmed', starts_at: at }, now), true);
	assert.equal(movable({ status: 'waitlist', starts_at: at }, now), true);
	assert.equal(movable({ status: 'cancelled', starts_at: at }, now), false);
	assert.equal(
		movable({ status: 'confirmed', starts_at: instantAt('2026-12-13', 600).toISOString() }, now),
		false
	);
});

test('si trascina la prenotazione, anche la sola di un turno coi posti, o si dice perché no', () => {
	const now = new Date(2026, 11, 13, 12);
	const at = (min: number) => instantAt('2026-12-13', min).toISOString();
	const b = (id: string, status = 'confirmed', start = 13 * 60) => ({
		id,
		status,
		starts_at: at(start),
		ends_at: at(start + 60)
	});
	const whole = () => false;
	const slot = (bookings: ReturnType<typeof b>[]) => ({
		slot: {
			space_id: 's',
			starts_at: at(780),
			ends_at: at(840),
			seats: 1,
			capacity: 2,
			waitlist: 0,
			bookings
		}
	});
	assert.equal(dragOf({ booking: b('a') }, whole, now).booking?.id, 'a');
	assert.equal(dragOf(slot([b('a'), b('x', 'cancelled')]), whole, now).booking?.id, 'a');
	assert.equal(dragOf(slot([b('a'), b('c')]), whole, now).reason, 'shared');
	assert.equal(dragOf({ booking: b('a', 'confirmed', 600) }, whole, now).reason, 'started');
	assert.equal(dragOf({ booking: b('a', 'cancelled') }, whole, now).reason, 'closed');
	assert.equal(dragOf({ booking: b('a') }, () => true, now).reason, 'all_day');
});

test('un altro giorno allo stesso orario: chiuso, occupato, passato o libero', () => {
	const now = new Date(2026, 11, 13, 12);
	const at = (day: string, min: number) => instantAt(day, min).toISOString();
	const b = {
		id: 'b',
		space_id: 's',
		starts_at: at('2026-12-14', 600),
		ends_at: at('2026-12-14', 660),
		status: 'confirmed',
		party_size: 1
	};
	const open = (day: string): Hours => ({
		space_id: 's',
		day,
		from: '09:00',
		to: '12:00',
		slot_minutes: 60,
		all_day: false
	});
	const hours = [open('2026-12-14'), open('2026-12-16'), open('2026-12-12')];
	const other = { ...b, id: 'o', starts_at: at('2026-12-16', 630), ends_at: at('2026-12-16', 690) };
	const items = [{ booking: b }, { booking: other }];
	const land = (day: string, list = items) => landingAt(b, 's', day, hours, list, null, now);
	assert.deepEqual(land('2026-12-14'), {
		space_id: 's',
		starts_at: b.starts_at,
		ends_at: b.ends_at,
		slots: 1,
		problem: null
	});
	assert.equal(land('2026-12-15').problem, 'closed');
	assert.equal(land('2026-12-16').problem, 'busy');
	assert.equal(land('2026-12-16', [{ booking: b }]).problem, null);
	assert.equal(land('2026-12-12').problem, 'past');
	// in lista d'attesa non prende il posto: le altre non contano
	const waiting = { ...b, status: 'waitlist' };
	assert.equal(landingAt(waiting, 's', '2026-12-16', hours, items, null, now).problem, null);
	// coi posti: c'è posto finché la somma non supera
	assert.equal(landingAt(b, 's', '2026-12-16', hours, items, 2, now).problem, null);
});
