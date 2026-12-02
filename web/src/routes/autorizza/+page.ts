import { redirect } from '@sveltejs/kit';
import { api, ApiError, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Richiesta di un client MCP (OAuth): senza accesso si passa dal login e si torna qui. */
export const load: PageLoad = async ({ fetch, url }) => {
	try {
		return {
			preview: await api<Schemas['AuthorizePreview']>(`/oauth/authorize${url.search}`, { fetch }),
			error: null
		};
	} catch (e) {
		if (e instanceof ApiError && e.status === 401)
			redirect(307, `/login?next=${encodeURIComponent(url.pathname + url.search)}`);
		return { preview: null, error: e instanceof ApiError ? e.message : null };
	}
};
