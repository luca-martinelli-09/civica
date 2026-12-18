import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Informativa pubblica: pubblica, senza accesso. Predefinita la versione in vigore. */
export const load: PageLoad = async ({ fetch, params, url }) => {
	const query = new URLSearchParams();
	for (const [from, to] of [
		['versione', 'version'],
		['lingua', 'locale']
	]) {
		const v = url.searchParams.get(from);
		if (v) query.set(to, v);
	}
	const notice = await api<Schemas['PublicNotice']>(
		`/public/notices/${encodeURIComponent(params.slug)}${query.size ? `?${query}` : ''}`,
		{ fetch }
	);
	return { notice };
};
