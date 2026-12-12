import { api, type Schemas } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** Il registro delle email: filtri dell'indirizzo (`?stato=`, `?tipo=`, `?dal=`, `?al=`, `?cerca=`). */
export const load: PageLoad = async ({ fetch, url }) => {
	const get = (k: string) => url.searchParams.get(k) ?? '';
	const query = new URLSearchParams(
		Object.entries({
			status: get('stato'),
			template: get('tipo'),
			from: get('dal'),
			to: get('al'),
			q: get('cerca')
		}).filter(([, v]) => v)
	);
	const emails = await api<Schemas['SentEmailPage']>(`/sent-emails?${query}${pageParams(url)}`, {
		fetch
	});
	return { emails };
};
