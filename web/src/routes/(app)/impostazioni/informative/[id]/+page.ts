import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const [notices, kinds] = await Promise.all([
		api<Schemas['Notice'][]>('/notices', { fetch }),
		api<Schemas['ConsentKind'][]>('/consent-kinds', { fetch })
	]);
	const notice = notices.find((n) => n.id === params.id);
	if (!notice) error(404);
	return { notice, kinds };
};
