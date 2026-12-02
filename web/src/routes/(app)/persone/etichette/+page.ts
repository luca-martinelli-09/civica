import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const query = new URLSearchParams(
		['q', 'sort'].flatMap((k) => {
			const v = url.searchParams.get(k);
			return v ? [[k, v]] : [];
		})
	);
	return {
		q: url.searchParams.get('q') ?? '',
		labels: await api<Schemas['AddressLabel'][]>(`/persons/labels?${query}`, { fetch })
	};
};
