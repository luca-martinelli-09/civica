import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Le serie di ricevute e fatture di un periodo: predefinito l'anno in corso, tutte le entità. */
export const load: PageLoad = async ({ fetch, url }) => {
	const year = new Date().getFullYear();
	const entity = url.searchParams.get('entita') ?? '';
	const from = url.searchParams.get('dal') ?? `${year}-01-01`;
	const to = url.searchParams.get('al') ?? `${year}-12-31`;
	const query = new URLSearchParams({ from, to });
	if (entity) query.set('legal_entity_id', entity);
	const [series, branding] = await Promise.all([
		api<Schemas['FiscalSeries'][]>(`/fiscal/series?${query}`, { fetch }),
		api<Schemas['Branding'][]>('/branding', { fetch })
	]);
	return {
		series,
		entity,
		from,
		to,
		entities: branding.map((e) => ({ id: e.legal_entity_id, name: e.name }))
	};
};
