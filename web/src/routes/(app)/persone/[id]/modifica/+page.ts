import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const [person, custom] = await Promise.all([
		api<Schemas['Person']>(`/persons/${params.id}`, { fetch }),
		api<Schemas['CustomValues']>(`/persons/${params.id}/custom`, { fetch })
	]);
	return { person, custom };
};
