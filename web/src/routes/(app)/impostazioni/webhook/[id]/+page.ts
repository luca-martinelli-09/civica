import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Un webhook (`nuovo` per crearne uno), con gli eventi del catalogo e gli spazi. */
export const load: PageLoad = async ({ fetch, params }) => {
	const [webhooks, spaces] = await Promise.all([
		api<Schemas['Webhooks']>('/webhooks', { fetch }),
		api<Schemas['Space'][]>('/spaces', { fetch })
	]);
	const webhook =
		params.id === 'nuovo' ? null : webhooks.subscriptions.find((w) => w.id === params.id);
	if (webhook === undefined) error(404);
	return { webhook, catalog: webhooks.catalog, spaces };
};
