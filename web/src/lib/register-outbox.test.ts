import { test } from 'node:test';
import assert from 'node:assert/strict';
import { outbox, StorageError } from './register-outbox.ts';

function memory(): Storage {
	const map = new Map<string, string>();
	return {
		get length() {
			return map.size;
		},
		key: (i) => [...map.keys()][i] ?? null,
		getItem: (k) => map.get(k) ?? null,
		setItem: (k, v) => map.set(k, v),
		removeItem: (k) => map.delete(k),
		clear: () => map.clear()
	};
}
const anna = { tenant_slug: 'a', account_id: 'anna' };
const body = { state: 'held', attendances: [] };
for (const status of [0, 401, 429, 503, 422]) {
	test(`registro in attesa dopo errore ${status}`, async () => {
		const storage = memory();
		const offline = outbox(storage, anna, async () => {
			throw new Error();
		});
		await offline.record('1', body);
		const q = outbox(storage, anna, async () => {
			throw Object.assign(new Error(), { status });
		});
		const r = await q.flush();
		assert.equal(r.waiting, 1);
		assert.equal(r.paused, status === 401);
		assert.deepEqual(r.rejected, status === 422 ? ['1'] : []);
		assert.equal(q.pending(), 1);
	});
}
test('conferma tardiva e cambio di account o ente', async () => {
	const store = memory();
	const offline = outbox(store, anna, async () => {
		throw new Error();
	});
	await offline.record('1', body);
	const sent: string[] = [];
	const deliver = async (_id: string, b: typeof body | { state: string }) => {
		sent.push(b.state);
	};
	await outbox(store, { ...anna, account_id: 'bob' }, deliver).flush();
	await outbox(store, { ...anna, tenant_slug: 'b' }, deliver).flush();
	assert.deepEqual(sent, []);
	await outbox(store, anna, async () => {
		await offline.record('1', { ...body, state: 'cancelled' });
	}).flush();
	assert.equal(offline.pending(), 1);
	await outbox(store, anna, deliver).flush();
	assert.deepEqual(sent, ['cancelled']);
	assert.equal(offline.pending(), 0);
});
test('spazio esaurito segnalato', async () => {
	const store = memory();
	store.setItem = () => {
		throw new Error();
	};
	await assert.rejects(outbox(store, anna, async () => {}).record('1', body), StorageError);
});
