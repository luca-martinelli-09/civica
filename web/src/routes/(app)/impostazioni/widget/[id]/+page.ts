import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Un widget (`nuovo` per crearne uno) e gli spazi ed eventi da scegliere. */
export const load: PageLoad = async ({ fetch, params }) => {
	const [widgets, spaces] = await Promise.all([
		api<Schemas['Widget'][]>('/widgets', { fetch }),
		api<Schemas['BookableSpace'][]>('/public/bookable-spaces', { fetch })
	]);
	const widget = params.id === 'nuovo' ? null : widgets.find((w) => w.id === params.id);
	if (widget === undefined) error(404);
	return { widget, spaces };
};
