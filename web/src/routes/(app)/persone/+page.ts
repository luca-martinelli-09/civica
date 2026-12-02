import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const query = new URLSearchParams();
	for (const key of ['q', 'sort', 'page']) {
		const value = url.searchParams.get(key);
		if (value) query.set(key, value);
	}
	return { people: await api<Schemas['Page_PersonRow']>(`/persons?${query}`, { fetch }) };
};
