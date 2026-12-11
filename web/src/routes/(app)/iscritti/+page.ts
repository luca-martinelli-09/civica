import { api, type Schemas } from '#lib/api.js';
import { apiParams, STATUS_GROUPS } from '#lib/components/enrollments/enrollments.js';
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
	const query = apiParams(url.searchParams, new URLSearchParams());
	if (get('cerca')) query.set('q', get('cerca')!);
	if (stato in STATUS_GROUPS) query.set('status', STATUS_GROUPS[stato].join(','));
	for (const [k, api] of [
		['offerta', 'offer'],
		['stagione', 'season'],
		['tipo', 'offer_type'],
		['sezione', 'section']
	])
		if (get(k)) query.set(api, get(k)!);
	const ordine = get('ordine') ?? '';
	const sort = SORTS[ordine.replace(/^-/, '')];
	if (sort) query.set('sort', `${ordine.startsWith('-') ? '-' : ''}${sort}`);
	const n = Number(get('pagina'));
	if (n > 1) query.set('page', String(n));
	const offer = get('offerta');
	const [enrollments, offers, seasons, types, units, facets, detail] = await Promise.all([
		api<Schemas['Page_EnrollmentRow']>(`/enrollments?${query}`, { fetch }),
		api<Schemas['Offer'][]>('/offers', { fetch }),
		api<Schemas['Season'][]>('/seasons', { fetch }),
		api<Schemas['OfferType'][]>('/offer-types', { fetch }),
		api<Schemas['Unit'][]>('/units', { fetch }),
		api<Schemas['EnrollmentFacets']>('/enrollments/facets', { fetch }),
		// le scelte si filtrano dentro un'offerta: le sue opzioni
		offer ? api<Schemas['OfferDetail']>(`/offers/${offer}`, { fetch }) : null
	]);
	return { enrollments, offers, seasons, types, units, facets, options: detail?.options ?? [] };
};
