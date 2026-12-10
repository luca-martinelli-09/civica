import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Un piano rate, oppure uno nuovo (`nuovo`). */
export const load: PageLoad = async ({ fetch, params }) => {
	if (params.code === 'nuovo') return { plan: null };
	const plans = await api<Schemas['InstallmentPlan'][]>('/installment-plans', { fetch });
	const plan = plans.find((p) => p.code === params.code);
	if (!plan) error(404);
	return { plan };
};
