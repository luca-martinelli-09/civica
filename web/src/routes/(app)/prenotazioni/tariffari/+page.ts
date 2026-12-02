import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** I tariffari, e i gruppi e le offerte per le tariffe riservate. */
export const load: PageLoad = async ({ fetch }) => {
	const [lists, groups, offers] = await Promise.all([
		api<Schemas['PriceList'][]>('/price-lists', { fetch }),
		api<Schemas['StandingGroup'][]>('/standing-groups', { fetch }),
		api<Schemas['Offer'][]>('/offers', { fetch })
	]);
	return { lists, groups, offers };
};
