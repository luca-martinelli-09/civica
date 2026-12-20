import { test } from 'node:test';
import assert from 'node:assert/strict';
import { registerCache } from './register-cache.ts';

function memory() {
	const buckets = new Map<string, Map<string, Response>>();
	const key = (req: RequestInfo | URL) => (req instanceof Request ? req.url : String(req));
	return {
		keys: async () => [...buckets.keys()],
		delete: async (name: string) => buckets.delete(name),
		open: async (name: string) => {
			const entries = buckets.get(name) ?? new Map<string, Response>();
			buckets.set(name, entries);
			return {
				put: async (req: RequestInfo | URL, response: Response) => {
					entries.set(key(req), response);
				},
				match: async (req: RequestInfo | URL) => entries.get(key(req))?.clone()
			};
		}
	};
}

test('registro sullo stesso dispositivo, cambio account, scadenza e perdita della sessione', async () => {
	let now = 1;
	let account = 'anna';
	let status = 200;
	const cache = registerCache(
		memory(),
		'shell',
		async (request) => {
			if (!status) throw new Error('offline');
			return Response.json(
				request.url.endsWith('/me') ? { tenant_slug: 'ente', account_id: account } : [account],
				{ status }
			);
		},
		() => now
	);
	const get = (path: string) => {
		const url = new URL('/api/' + path, 'https://ente.example');
		return cache.request(new Request(url), url);
	};
	await get('me');
	await get('occurrences/1');
	status = 0;
	assert.deepEqual(await (await get('occurrences/1')).json(), ['anna']);
	account = 'carla';
	status = 200;
	await get('me');
	status = 0;
	await assert.rejects(get('occurrences/1'), /offline/);
	assert.equal((await (await get('me')).json()).account_id, 'carla');
	now += 8 * 3600000;
	await assert.rejects(get('me'), /offline/);
	status = 200;
	await get('me');
	await get('occurrences/2');
	status = 401;
	await get('other');
	status = 0;
	await assert.rejects(get('me'), /offline/);
	await assert.rejects(get('occurrences/2'), /offline/);
});
