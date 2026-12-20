const PREFIX = 'registro:';
const TTL = 8 * 60 * 60 * 1000;

type Storage = Pick<CacheStorage, 'keys' | 'delete'> & {
	open: (key: string) => Promise<Pick<Cache, 'put' | 'match'>>;
};
export function registerCache(
	caches: Storage,
	ASSETS: string,
	network: (request: Request) => Promise<Response>,
	now = Date.now
) {
	let generation = 0;
	// Serializza le sostituzioni della cache anche con più schede aperte.
	let changes = Promise.resolve();
	function change(work: () => Promise<void>) {
		changes = changes.then(work, work);
		return changes;
	}
	async function clear() {
		generation++;
		for (const key of await caches.keys())
			if (key.startsWith(PREFIX) || key === 'registro') await caches.delete(key);
	}
	async function current() {
		const keys = (await caches.keys()).filter((k) => k.startsWith(PREFIX));
		if (keys.length === 1 && Number(keys[0].split(':').at(-1)) > now()) return keys[0];
		if (keys.length) await clear();
		return null;
	}
	async function requestData(request: Request, url: URL) {
		const me = url.pathname === '/api/me';
		const personal =
			me || url.pathname === '/api/terms' || /^\/api\/occurrences(\/|$)/.test(url.pathname);
		const shell = request.mode === 'navigate';
		const key = shell ? '/registro' : request;
		const shared = shell || url.pathname === '/api/site';
		const start = generation;
		let response: Response;
		try {
			response = await network(request);
		} catch (e) {
			if (request.method === 'GET' && (personal || shared)) {
				let hit: Response | undefined;
				await change(async () => {
					const name = shared ? ASSETS : await current();
					if (name && start === generation) hit = await (await caches.open(name)).match(key);
				});
				if (hit) return hit;
			}
			throw e;
		}
		// Un errore di scrittura nella cache non deve trasformare un successo in un errore di rete.
		await change(async () => {
			if (response.status === 401 || (personal && !response.ok)) return clear();
			if (!response.ok || request.method !== 'GET') return;
			if (shared) {
				if (!shell || url.pathname.startsWith('/registro'))
					await (await caches.open(ASSETS)).put(key, response.clone());
				return;
			}
			if (!personal || generation !== start) return;
			let name = await current();
			if (me) {
				const user = await response
					.clone()
					.json()
					.catch(() => null);
				if (!user?.account_id || !user.tenant_slug || user.two_factor_setup_required)
					return clear();
				const owner = `${PREFIX}${user.tenant_slug}:${user.account_id}:`;
				if (!name?.startsWith(owner)) {
					await clear();
					name = owner + (now() + TTL);
				}
			}
			if (name) await (await caches.open(name)).put(key, response.clone());
		}).catch(() => {});
		return response;
	}

	const invalidate = () => change(clear);
	async function request(request: Request, url: URL) {
		if (
			(request.method !== 'GET' && url.pathname.startsWith('/api/auth/')) ||
			url.pathname === '/api/sso/callback'
		) {
			await invalidate();
			try {
				return await network(request);
			} finally {
				await invalidate();
			}
		}
		return requestData(request, url);
	}
	return { request, invalidate };
}
