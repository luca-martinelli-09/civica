import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** La stessa registrazione, coi testi del tesseramento: la domanda si fa poi dall'area personale. */
export const load: PageLoad = async ({ fetch, parent }) => {
	const { site } = await parent();
	return {
		steps: site.family_signup
			? (await api<Schemas['PublicSignup']>('/public/family-signup', { fetch })).steps
			: []
	};
};
