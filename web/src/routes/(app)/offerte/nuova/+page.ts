import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [types, units, seasons] = await Promise.all([
		api<Schemas['OfferType'][]>('/offer-types', { fetch }),
		api<Schemas['Unit'][]>('/units', { fetch }),
		api<Schemas['Season'][]>('/seasons', { fetch })
	]);
	return { types, units, seasons };
};
