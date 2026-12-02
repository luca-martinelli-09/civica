import { api, ApiError, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Opposizione al recupero dell'accesso dal link dell'avviso: pubblica, senza accesso. */
export const load: PageLoad = async ({ fetch, params }) => {
	try {
		const info = await api<Schemas['RecoveryNotice']>(
			`/public/access-recovery/${encodeURIComponent(params.token)}`,
			{ fetch }
		);
		return { token: params.token, info };
	} catch (e) {
		if (e instanceof ApiError && e.status === 404) return { token: params.token, info: null };
		throw e;
	}
};
