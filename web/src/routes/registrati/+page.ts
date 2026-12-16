import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Gli step scelti dall'ente; nessuno se non accetta registrazioni. */
export const load: PageLoad = async ({ fetch, parent }) => {
	const { site } = await parent();
	return {
		steps: site.family_signup
			? (await api<Schemas['PublicSignup']>('/public/family-signup', { fetch })).steps
			: []
	};
};
