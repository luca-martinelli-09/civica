import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Le comunicazioni ricevute da chi accede, le stesse del campanello. */
export const load: PageLoad = async ({ fetch }) => ({
	center: await api<Schemas['NotificationCenter']>('/notifications', { fetch }),
	wide: true
});
