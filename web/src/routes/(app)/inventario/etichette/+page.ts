import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const location = url.searchParams.get('location') ?? '';
	return {
		location,
		labels: await api<Schemas['AssetLabel'][]>(
			`/asset-labels?${new URLSearchParams(location ? { location } : {})}`,
			{ fetch }
		)
	};
};
