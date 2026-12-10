import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => ({
	spaces: await api<Schemas['BookableSpace'][]>('/bookable-spaces', { fetch }),
	day: url.searchParams.get('giorno') ?? undefined
});
