import { api, type Schemas, unlessForbidden } from '#lib/api.js';
import type { PageLoad } from './$types';

/** `?persona=` quando si apre dalla scheda di una persona. */
export const load: PageLoad = async ({ fetch, url }) => {
	const id = url.searchParams.get('persona');
	const [offers, policies, person] = await Promise.all([
		api<Schemas['Offer'][]>('/offers', { fetch }),
		api<Schemas['InsurancePolicy'][]>('/insurance-policies', { fetch }).catch(
			unlessForbidden<Schemas['InsurancePolicy'][]>([])
		),
		id ? api<Schemas['PersonRow']>(`/persons/${id}`, { fetch }) : null
	]);
	return { offers, policies, person };
};
