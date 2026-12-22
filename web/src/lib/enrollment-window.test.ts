// node --test src/lib/enrollment-window.test.ts (npm run test:unit)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isSimple, windowDays, withDays } from './enrollment-window.ts';

test('i giorni valgono in ora italiana, l’ultimo compreso', () => {
	const w = withDays([], '2026-06-01', '2026-12-31');
	assert.deepEqual(w, [{ from: '2026-05-31T22:00:00.000Z', to: '2026-12-31T22:59:59.000Z' }]);
	assert.deepEqual(windowDays(w), { opens_on: '2026-06-01', closes_on: '2026-12-31' });
});

test('una data sola, e nessuna', () => {
	const w = withDays([], '', '2026-12-31');
	assert.deepEqual(w, [{ from: null, to: '2026-12-31T22:59:59.000Z' }]);
	assert.deepEqual(windowDays(w), { opens_on: '', closes_on: '2026-12-31' });
	assert.deepEqual(withDays(w, '', ''), []);
	assert.deepEqual(windowDays([]), { opens_on: '', closes_on: '' });
});

test('un giorno non toccato tiene la sua ora', () => {
	const w = [{ from: '2026-06-01T18:00:00Z', to: '2026-06-30T10:00:00Z' }];
	assert.equal(withDays(w, '2026-06-01', '2026-06-30'), w);
	assert.deepEqual(withDays(w, '2026-06-01', '2026-07-01'), [
		{ from: '2026-06-01T18:00:00Z', to: '2026-07-01T21:59:59.000Z' }
	]);
});

test('più finestre o una condizione restano come sono', () => {
	const one = { from: '2026-06-01T18:00:00Z', to: '2026-06-30T10:00:00Z' };
	for (const w of [[one, one], [{ ...one, condition: { field: 'person.is_member' } }]]) {
		assert.equal(isSimple(w), false);
		assert.equal(withDays(w, '', ''), w);
	}
});
