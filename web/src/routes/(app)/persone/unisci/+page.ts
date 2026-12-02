import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const [a, b] = [url.searchParams.get('a'), url.searchParams.get('b')];
	if (!a || !b || a === b) error(400);
	const [first, second] = await Promise.all([
		api<Schemas['Person']>(`/persons/${a}`, { fetch }),
		api<Schemas['Person']>(`/persons/${b}`, { fetch })
	]);
	return { first, second };
};
