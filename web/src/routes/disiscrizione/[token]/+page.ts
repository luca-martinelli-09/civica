import { api, ApiError, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Disiscrizione da una categoria facoltativa dal link dell'email: pubblica, senza accesso. */
export const load: PageLoad = async ({ fetch, params }) => {
	try {
		const info = await api<Schemas['Unsubscribe']>(
			`/public/unsubscribe/${encodeURIComponent(params.token)}`,
			{ fetch }
		);
		return { token: params.token, info };
	} catch (e) {
		if (e instanceof ApiError && e.status === 404) return { token: params.token, info: null };
		throw e;
	}
};
