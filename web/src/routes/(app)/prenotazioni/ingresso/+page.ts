import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Le liste d'ingresso degli spazi attivi, con passati e attesi di oggi. */
export const load: PageLoad = async ({ fetch }) => ({
	lists: await api<Schemas['CheckinList'][]>('/checkin-lists', { fetch })
});
