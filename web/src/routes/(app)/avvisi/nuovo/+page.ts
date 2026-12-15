import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [units, offers, groups] = await Promise.all([
		api<Schemas['Unit'][]>('/units', { fetch }),
		api<Schemas['Offer'][]>('/offers', { fetch }),
		api<Schemas['StandingGroup'][]>('/standing-groups', { fetch })
	]);
	return { units, offers, groups };
};
