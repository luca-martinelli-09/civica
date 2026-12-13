import { version } from '$app/env';
import { assets, immutable } from '$app/manifest';
import { self as sw } from '$app/service-worker';

/**
 * Il registro senza rete: la conchiglia delle pagine e i dati del registro già visti restano
 * disponibili. Prima la rete, poi la copia; tutto il resto dell'applicazione passa come sempre.
 */
// file della build e di static (in sviluppo la build è vuota)
const files = [...immutable, ...assets].map((f) => `/${f.path}`);
const ASSETS = `assets-${version}`;
const PAGES = 'registro';

sw.addEventListener('install', (event) => {
	event.waitUntil(caches.open(ASSETS).then((c) => c.addAll(files)));
});

sw.addEventListener('activate', (event) => {
	event.waitUntil(
		caches
			.keys()
			.then((keys) =>
				Promise.all(keys.filter((k) => k !== ASSETS && k !== PAGES).map((k) => caches.delete(k)))
			)
	);
});

// dell'API si tengono solo i dati del registro e quelli che servono ad aprire l'applicazione
const kept = (url: URL) =>
	url.pathname.startsWith('/api/occurrences') ||
	['/api/me', '/api/terms', '/api/site'].includes(url.pathname);

sw.addEventListener('fetch', (event) => {
	const { request } = event;
	if (request.method !== 'GET') return;
	const url = new URL(request.url);
	if (url.origin !== location.origin) return;
	if (files.includes(url.pathname)) {
		// file con l'impronta nel nome: il Vary (Origin) del server non conta
		event.respondWith(
			caches.match(request, { ignoreVary: true }).then((hit) => hit ?? fetch(request))
		);
		return;
	}
	const navigate = request.mode === 'navigate';
	if (url.pathname.startsWith('/api/') ? !kept(url) : !navigate) return;
	// le pagine sono tutte la stessa conchiglia: se ne tiene una sola copia (quella del registro),
	// non una per ogni indirizzo visitato con la sua query, che farebbe crescere la cache senza fine
	const key = navigate ? '/registro' : request;
	event.respondWith(
		(async () => {
			const cache = await caches.open(PAGES);
			try {
				const res = await fetch(request);
				if (res.ok) cache.put(key, res.clone());
				return res;
			} catch (e) {
				const hit = await cache.match(key, { ignoreSearch: navigate });
				if (hit) return hit;
				throw e;
			}
		})()
	);
});
