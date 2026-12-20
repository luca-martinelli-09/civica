import { redirect } from '@sveltejs/kit';
import { api, ApiError, type Me, type Schemas } from '#lib/api.js';
import type { LayoutLoad } from './$types';

/**
 * Portale delle famiglie: serve l'accesso, non un ruolo. Finché c'è qualcosa da rivedere (consensi
 * nuovi o aggiornati, una richiesta della segreteria) si resta sulla pagina della revisione.
 */
export const load: LayoutLoad = async ({ fetch, url }) => {
	let me: Me;
	try {
		me = await api<Me>('/me', { fetch });
	} catch (e) {
		if (e instanceof ApiError && e.status === 401) {
			// dal QR di una lezione, dopo l'accesso si torna lì
			const next = url.pathname === '/portale/presenza' ? url.pathname + url.search : '';
			redirect(307, next ? `/login?next=${encodeURIComponent(next)}` : '/login');
		}
		throw e;
	}
	const [family, review] = await Promise.all([
		api<Schemas['PortalPerson'][]>('/portal/family', { fetch }),
		api<Schemas['PortalReview'][]>('/portal/review', { fetch })
	]);
	// consensi da rivedere o dati da confermare: prima di tutto il resto, a ogni pagina
	if (review.length && url.pathname.replace(/\/$/, '') !== '/portale/revisione')
		redirect(307, '/portale/revisione');
	return { me, family, review };
};
