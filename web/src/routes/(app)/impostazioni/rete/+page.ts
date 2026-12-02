import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [network, memberships] = await Promise.all([
		api<Schemas['Network'] | null>('/network', { fetch }),
		api<Schemas['NetworkMembership'][]>('/network-memberships', { fetch })
	]);
	return { network, memberships };
};
