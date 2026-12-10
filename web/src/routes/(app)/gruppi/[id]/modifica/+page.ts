import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	const [groups, units, lists] = await Promise.all([
		api<Schemas['StandingGroup'][]>('/standing-groups', { fetch }),
		api<Schemas['Unit'][]>('/units', { fetch }),
		api<Schemas['OptionList'][]>('/option-lists', { fetch })
	]);
	const group = groups.find((g) => g.id === params.id);
	if (!group) throw new Error('not_found');
	return { group, units, lists };
};
