import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Un movimento della prima nota, con i conti per correggerlo. */
export const load: PageLoad = async ({ fetch, params }) => {
	const [movements, accounts, expenses] = await Promise.all([
		api<Schemas['MovementPage']>(
			`/movements?source=${encodeURIComponent(params.source)}&source_id=${params.id}`,
			{ fetch }
		).then((p) => p.items),
		api<Schemas['CashAccounts']>('/cash-accounts', { fetch }),
		params.source === 'expense'
			? api<Schemas['Expense'][]>('/expenses', { fetch })
			: Promise.resolve([])
	]);
	if (movements.length === 0) error(404);
	// l'incasso con ricevuta e azioni, per correggerlo da qui come dalla scheda
	const day = movements[0].day;
	const payment =
		params.source === 'payment'
			? ((await api<Schemas['PersonPayment'][]>(`/payments?from=${day}&to=${day}`, { fetch })).find(
					(p) => p.id === params.id
				) ?? null)
			: null;
	return {
		payment,
		movements,
		accounts,
		expense: expenses.find((e) => e.id === params.id) ?? null
	};
};
