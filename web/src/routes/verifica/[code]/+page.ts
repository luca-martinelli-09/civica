import { api, ApiError, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Verifica pubblica di un documento dal QR: senza accesso, nessun dato delle persone. */
export const load: PageLoad = async ({ fetch, params }) => {
	try {
		const found = await api<Schemas['Verification']>(
			`/public/documents/${encodeURIComponent(params.code)}`,
			{ fetch }
		);
		return { code: params.code, found };
	} catch (e) {
		if (e instanceof ApiError && e.status === 404) return { code: params.code, found: null };
		throw e;
	}
};
