import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [trash, organizations] = await Promise.all([
		api<Schemas['TrashedPerson'][]>('/trash', { fetch }),
		api<Schemas['TrashedOrganization'][]>('/trash/organizations', { fetch })
	]);
	return { trash, organizations };
};
