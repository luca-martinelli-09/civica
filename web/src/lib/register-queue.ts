import { api, type Me } from '#lib/api.js';
import { outbox, StorageError } from './register-outbox.js';
export { StorageError } from './register-outbox.js';

export function queue(me: Me) {
	let store: Storage;
	try {
		store = localStorage;
	} catch {
		throw new StorageError();
	}
	return outbox(store, me, (id, body) => api(`/occurrences/${id}/record`, { method: 'PUT', body }));
}

// La coda non confermata resta associata all'autore, anche se il logout avviene senza rete.
export async function leaveDevice(me?: Me | null) {
	try {
		if (me) await queue(me).flush();
	} catch {
		// Un problema di archiviazione non deve impedire l'uscita.
	} finally {
		try {
			navigator.serviceWorker?.controller?.postMessage('clear-register');
			if ('caches' in window) {
				const keys = await caches.keys();
				await Promise.all(
					keys
						.filter((k) => k === 'registro' || k.startsWith('registro:'))
						.map((k) => caches.delete(k))
				);
			}
		} catch {
			// Il service worker invalida a sua volta la sessione al logout.
		}
	}
}
