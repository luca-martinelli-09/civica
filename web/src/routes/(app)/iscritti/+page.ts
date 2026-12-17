import { api, type Schemas } from '#lib/api.js';
import { apiParams, STATUS_GROUPS } from '#lib/components/enrollments/enrollments.js';
import { pageParams, sortParam } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = {
	nome: 'name',
	offerta: 'offer',
	dal: 'since',
	residuo: 'open'
};

export const load: PageLoad = async ({ fetch, url }) => {
	const get = (k: string) => url.searchParams.get(k);
	const stato = get('stato') ?? 'active';
	const query = new URLSearchParams();
	if (get('cerca')) query.set('q', get('cerca')!);
	if (stato in STATUS_GROUPS) query.set('status', STATUS_GROUPS[stato].join(','));
	for (const [k, api] of [
		['offerta', 'offer'],
		['stagione', 'season'],
		['tipo', 'offer_type'],
		['sezione', 'section']
	])
		if (get(k)) query.set(api, get(k)!);
	const filters = apiParams(url.searchParams, query);
	const sort = sortParam(url.searchParams, SORTS);
	if (sort) filters.set('sort', sort);
	const [enrollments, offers, seasons, types, units, facets] = await Promise.all([
		api<Schemas['Page_EnrollmentRow']>(`/enrollments?${filters}${pageParams(url)}`, { fetch }),
		api<Schemas['Offer'][]>('/offers', { fetch }),
		api<Schemas['Season'][]>('/seasons', { fetch }),
		api<Schemas['OfferType'][]>('/offer-types', { fetch }),
		api<Schemas['Unit'][]>('/units', { fetch }),
		api<Schemas['EnrollmentFacets']>('/enrollments/facets', { fetch })
	]);
	return { enrollments, offers, seasons, types, units, facets };
};
