import { api, ApiError, type Me } from '#lib/api.js';
import type { PageLoad } from './$types';

/** La pagina d'arrivo si vede anche senza accesso. */
export const load: PageLoad = async ({ fetch }) => {
	try {
		return { me: await api<Me>('/me', { fetch }) };
	} catch (e) {
		if (e instanceof ApiError && e.status === 401) return { me: null };
		throw e;
	}
};
