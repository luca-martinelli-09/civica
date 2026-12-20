import { test } from 'node:test';
import assert from 'node:assert/strict';
import { check, day, retained, synced, type Offline } from './checkin-offline.ts';

const at = new Date('2026-12-19T22:59:00Z');
const state: Offline = {
	access: 'code',
	day: day(at),
	desk: {
		space_name: 'A',
		list_name: 'L',
		allow_offline: true,
		valid_until: '2026-12-20T01:00:00Z',
		passed: 0
	},
	bookings: { ABC: { holder: 'A', people: 1, detail: 'x', passed: false } },
	queue: []
};
test('nessuna copia se disabilitato, elenco solo nel giorno italiano e prima della scadenza', () => {
	const online = { ...state, desk: { ...state.desk, allow_offline: false } };
	assert.equal(retained(online, at), null);
	assert.equal(check(online, 'ABC', at).result.result, 'unknown');
	const tomorrow = new Date('2026-12-19T23:00:00Z');
	assert.equal(check(state, 'ABC', tomorrow).result.result, 'unknown');
	const expired = new Date(state.desk.valid_until);
	assert.equal(retained(state, expired), null);
	const local = check(state, 'ABC', at);
	assert.equal(local.result.result, 'ok');
	assert.deepEqual(retained(local.state, expired)?.bookings, {});
	assert.equal(retained(local.state, expired)?.queue.length, 1);
	assert.equal(retained(local.state, new Date(+expired + 86400000)), null);
});
test('la sincronizzazione non perde i rifiuti e le scansioni arrivate nel frattempo', () => {
	const scan = { code: 'ABC', at: at.toISOString() };
	const next = { ...state, queue: [scan, scan, { ...scan, code: 'DEF' }] };
	const result = synced(next, [scan, scan], ['recorded', 'rejected']);
	assert.deepEqual(result.rejected, ['ABC']);
	assert.deepEqual(
		result.queue.map((s) => s.code),
		['DEF']
	);
	assert.equal(synced(next, [scan], []), next);
});
