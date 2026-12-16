import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const engagement = await api<Schemas['Engagement']>(`/engagements/${params.id}`, { fetch });
	const [structure, roles, person] = await Promise.all([
		api<Schemas['Structure']>('/structure', { fetch }),
		api<Schemas['StaffRole'][]>('/staff-roles', { fetch }),
		api<Schemas['PersonRow']>(`/persons/${engagement.person_id}`, { fetch })
	]);
	return { engagement, structure, roles, person };
};
