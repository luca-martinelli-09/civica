import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const [spaces, settings, offers, lists] = await Promise.all([
		api<Schemas['Space'][]>('/spaces', { fetch }),
		api<Schemas['BookingSettings']>(`/spaces/${params.id}/booking-settings`, { fetch }),
		api<Schemas['Offer'][]>('/offers', { fetch }),
		api<Schemas['PriceList'][]>('/price-lists', { fetch })
	]);
	const space = spaces.find((s) => s.id === params.id);
	if (!space) error(404);
	// i tag degli altri spazi, suggeriti nel campo dei tag
	const tags = [...new Set(spaces.flatMap((s) => s.tags))].sort();
	return { space, settings, offers, lists, tags };
};
