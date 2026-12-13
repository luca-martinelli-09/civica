import { invalidate } from '$app/navigation';

/** Le risposte dei layout: ente del dominio, sessione e vocabolario. */
const shared = new Set(['/api/site', '/api/me', '/api/terms']);

/**
 * Dopo una modifica ricarica i dati della pagina, non quelli dei layout: ente, sessione e
 * vocabolario restano come sono (con `invalidateAll` si richiederebbero ogni volta). Chi cambia
 * proprio quelli (moduli, lingua, vocabolario, sicurezza dell'account) usa `invalidateAll`.
 */
export const reload = () =>
	invalidate(
		(url) =>
			url.origin === location.origin &&
			url.pathname.startsWith('/api/') &&
			!shared.has(url.pathname)
	);
