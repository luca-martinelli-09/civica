import { registerCache } from './lib/register-cache.js';
import { version } from '$app/env';
import { assets, immutable } from '$app/manifest';
import { self as sw } from '$app/service-worker';

// La conchiglia è pubblica. Il registro è privato e ha una sola identità attiva per origine.
const files = [...immutable, ...assets].map((f) => `/${f.path}`);
const ASSETS = `assets-${version}`;
const PREFIX = 'registro:';
const registry = registerCache(caches, ASSETS, (request) => fetch(request));

sw.addEventListener('install', (event) => {
	event.waitUntil(caches.open(ASSETS).then((c) => c.addAll(files)));
});

sw.addEventListener('activate', (event) => {
	event.waitUntil(
		caches
			.keys()
			.then((keys) =>
				Promise.all(
					keys
						.filter(
							(k) =>
								k !== ASSETS &&
								(k.startsWith('assets-') || k === 'registro' || k.startsWith(PREFIX))
						)
						.map((k) => caches.delete(k))
				)
			)
	);
});

sw.addEventListener('message', (event) => {
	if (event.data === 'clear-register') event.waitUntil(registry.invalidate());
});

sw.addEventListener('fetch', (event) => {
	const { request } = event;
	const url = new URL(request.url);
	if (url.origin !== location.origin) return;
	if (request.method === 'GET' && files.includes(url.pathname)) {
		event.respondWith(
			caches.match(request, { ignoreVary: true }).then((hit) => hit ?? fetch(request))
		);
		return;
	}
	if (!url.pathname.startsWith('/api/') && request.mode !== 'navigate') return;
	event.respondWith(registry.request(request, url));
});
