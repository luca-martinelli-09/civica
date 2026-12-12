import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [pairs, organizations] = await Promise.all([
		api<Schemas['DuplicatePair'][]>('/persons/duplicates', { fetch }),
		api<Schemas['OrganizationDuplicatePair'][]>('/organizations/duplicates', { fetch })
	]);
	return { pairs, organizations };
};
