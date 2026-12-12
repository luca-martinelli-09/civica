// node --test src/lib/attendance.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { filterLessons, initials, kindOf, summarize } from './attendance.ts';

const states = [
	{ code: 'present', label: 'Presente', counts_as_present: true, counts_as_absence: false },
	{ code: 'absent', label: 'Assente', counts_as_present: false, counts_as_absence: true },
	{
		code: 'justified',
		label: 'Assente giustificato',
		counts_as_present: false,
		counts_as_absence: false
	},
	{ code: 'late', label: 'In ritardo', counts_as_present: true, counts_as_absence: false }
];
const now = new Date('2026-12-12T12:00:00Z');
const lessons = [
	{ id: '1', starts_at: '2026-12-01T16:00:00Z', active: true, status: 'present' },
	{ id: '2', starts_at: '2026-12-03T16:00:00Z', active: true, status: 'absent' },
	{ id: '3', starts_at: '2026-12-08T16:00:00Z', active: false, status: null },
	{ id: '4', starts_at: '2026-12-10T16:00:00Z', active: true, status: null },
	{ id: '5', starts_at: '2026-12-15T16:00:00Z', active: true, status: null },
	{ id: '6', starts_at: '2026-12-11T16:00:00Z', active: true, status: 'vecchio' }
];

test('ogni lezione ha la sua situazione', () => {
	assert.deepEqual(
		lessons.map((l) => kindOf(l, now)),
		['marked', 'marked', 'cancelled', 'unmarked', 'planned', 'marked']
	);
});

test('il riepilogo conta sulle lezioni svolte finora, anche i codici che il tipo non ha più', () => {
	const s = summarize(lessons, states, now);
	assert.equal(s.held, 4);
	assert.deepEqual(
		s.states.map((x) => [x.code, x.count, x.percent]),
		[
			['present', 1, 25],
			['absent', 1, 25],
			['justified', 0, 0],
			['late', 0, 0],
			['vecchio', 1, 25]
		]
	);
	assert.deepEqual([s.unmarked, s.planned, s.cancelled], [1, 1, 1]);
	assert.equal(
		summarize([], states, now).states[0].percent,
		0,
		'senza lezioni niente divisioni per zero'
	);
});

test('le sigle non si ripetono', () => {
	assert.deepEqual(initials(states), { present: 'P', absent: 'A', justified: 'AG', late: 'IR' });
	const de = initials([
		{ ...states[0], label: 'Anwesend' },
		{ ...states[1], label: 'Abwesend' },
		{ ...states[2], label: 'Abwesend' }
	]);
	assert.deepEqual(de, { present: 'A', absent: 'AB', justified: 'A2' });
});

test('i filtri per periodo e stato', () => {
	const ids = (f: Parameters<typeof filterLessons>[1]) =>
		filterLessons(lessons, f, now).map((l) => l.id);
	assert.deepEqual(ids({ from: '2026-12-03', to: '2026-12-10' }), ['2', '3', '4']);
	assert.deepEqual(ids({ state: 'present' }), ['1']);
	assert.deepEqual(ids({ state: 'da-segnare' }), ['4']);
	assert.deepEqual(ids({ state: 'in-programma' }), ['5']);
	assert.deepEqual(ids({ state: 'non-svolta' }), ['3']);
});
