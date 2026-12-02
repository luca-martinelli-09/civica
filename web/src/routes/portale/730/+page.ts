import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const year = Number(url.searchParams.get('anno')) || new Date().getFullYear() - 1;
	return {
		year,
		rows: await api<Schemas['DeductionSummary'][]>(`/portal/tax-summary?year=${year}`, { fetch })
	};
};
