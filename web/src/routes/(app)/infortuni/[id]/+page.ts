import { api, type Schemas, unlessForbidden } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const [injury, files, offers, policies] = await Promise.all([
		api<Schemas['InjuryRow']>(`/injuries/${params.id}`, { fetch }),
		api<Schemas['AssetFile'][]>(`/injuries/${params.id}/files`, { fetch }),
		api<Schemas['Offer'][]>('/offers', { fetch }),
		api<Schemas['InsurancePolicy'][]>('/insurance-policies', { fetch }).catch(
			unlessForbidden<Schemas['InsurancePolicy'][]>([])
		)
	]);
	return { injury, files, offers, policies };
};
