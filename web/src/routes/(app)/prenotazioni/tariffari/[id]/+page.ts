import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Un tariffario (`nuovo` per crearne uno), e i gruppi e le offerte per le tariffe riservate. */
export const load: PageLoad = async ({ fetch, params }) => {
	const [lists, groups, offers] = await Promise.all([
		api<Schemas['PriceList'][]>('/price-lists', { fetch }),
		api<Schemas['StandingGroup'][]>('/standing-groups', { fetch }),
		api<Schemas['Offer'][]>('/offers', { fetch })
	]);
	const list = params.id === 'nuovo' ? null : lists.find((l) => l.id === params.id);
	if (list === undefined) error(404);
	return { list, groups, offers };
};
