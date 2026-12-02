import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** I widget configurati, i siti autorizzati, e gli spazi ed eventi da scegliere. */
export const load: PageLoad = async ({ fetch }) => {
	const [widgets, origins, spaces] = await Promise.all([
		api<Schemas['Widget'][]>('/widgets', { fetch }),
		api<Schemas['WidgetOrigins']>('/widget-origins', { fetch }),
		api<Schemas['BookableSpace'][]>('/public/bookable-spaces', { fetch })
	]);
	return { widgets, origins: origins.origins, spaces };
};
