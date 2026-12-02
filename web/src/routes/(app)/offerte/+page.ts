import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [offers, types, units, seasons] = await Promise.all([
		api<Schemas['Offer'][]>('/offers', { fetch }),
		api<Schemas['OfferType'][]>('/offer-types', { fetch }),
		api<Schemas['Unit'][]>('/units', { fetch }),
		api<Schemas['Season'][]>('/seasons', { fetch })
	]);
	return { offers, types, units, seasons };
};
