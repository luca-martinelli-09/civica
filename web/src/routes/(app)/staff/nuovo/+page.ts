import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [structure, roles] = await Promise.all([
		api<Schemas['Structure']>('/structure', { fetch }),
		api<Schemas['StaffRole'][]>('/staff-roles', { fetch })
	]);
	return { structure, roles };
};
