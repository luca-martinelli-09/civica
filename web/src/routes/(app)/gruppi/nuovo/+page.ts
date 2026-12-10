import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [units, lists] = await Promise.all([
		api<Schemas['Unit'][]>('/units', { fetch }),
		api<Schemas['OptionList'][]>('/option-lists', { fetch })
	]);
	return { units, lists };
};
