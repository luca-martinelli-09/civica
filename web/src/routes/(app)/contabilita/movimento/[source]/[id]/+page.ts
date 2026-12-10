import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Un movimento della prima nota, con i conti per correggerlo. */
export const load: PageLoad = async ({ fetch, params }) => {
	const [movements, accounts, expenses] = await Promise.all([
		api<Schemas['Movement'][]>(
			`/movements?source=${encodeURIComponent(params.source)}&source_id=${params.id}`,
			{ fetch }
		),
		api<Schemas['CashAccounts']>('/cash-accounts', { fetch }),
		params.source === 'expense'
			? api<Schemas['Expense'][]>('/expenses', { fetch })
			: Promise.resolve([])
	]);
	if (movements.length === 0) error(404);
	return {
		movements,
		accounts,
		expense: expenses.find((e) => e.id === params.id) ?? null
	};
};
