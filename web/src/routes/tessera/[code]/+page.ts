import { api, ApiError, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Verifica pubblica di una tessera dal QR: vale oggi o no. */
export const load: PageLoad = async ({ fetch, params }) => {
	try {
		const card = await api<Schemas['CardCheck']>(
			`/public/cards/${encodeURIComponent(params.code)}`,
			{
				fetch
			}
		);
		return { code: params.code, card };
	} catch (e) {
		if (e instanceof ApiError && e.status === 404) return { code: params.code, card: null };
		throw e;
	}
};
