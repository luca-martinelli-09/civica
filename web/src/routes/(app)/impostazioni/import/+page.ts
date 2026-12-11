import { api, type Schemas } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => ({
	runs: await api<Schemas['Page_ImportRunSummary']>(`/imports?${pageParams(url).slice(1)}`, {
		fetch
	})
});
