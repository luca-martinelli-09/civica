import { redirect } from '@sveltejs/kit';
import { api, ApiError, type Me, type Schemas } from '#lib/api.js';
import type { LayoutLoad } from './$types';

/** Portale delle famiglie: serve l'accesso, non un ruolo. */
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
	return { me, family: await api<Schemas['PortalPerson'][]>('/portal/family', { fetch }) };
};
