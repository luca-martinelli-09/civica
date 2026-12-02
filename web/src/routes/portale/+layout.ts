import { redirect } from '@sveltejs/kit';
import { api, ApiError, type Me, type Schemas } from '#lib/api.js';
import type { LayoutLoad } from './$types';

/** Portale delle famiglie: serve l'accesso, non un ruolo. */
export const load: LayoutLoad = async ({ fetch }) => {
	let me: Me;
	try {
		me = await api<Me>('/me', { fetch });
	} catch (e) {
		if (e instanceof ApiError && e.status === 401) redirect(307, '/login');
		throw e;
	}
	return { me, family: await api<Schemas['PortalPerson'][]>('/portal/family', { fetch }) };
};
