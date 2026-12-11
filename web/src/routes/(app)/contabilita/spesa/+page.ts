import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Nuova spesa, o con `?modifica=<id>` una spesa già registrata. */
export const load: PageLoad = async ({ fetch, url }) => {
	const id = url.searchParams.get('modifica');
	const [accounts, tags, centers, movements, expenses] = await Promise.all([
		api<Schemas['CashAccounts']>('/cash-accounts', { fetch }),
		api<Schemas['Tag'][]>('/tags', { fetch }),
		api<Schemas['CostCenter'][]>('/cost-centers', { fetch }),
		id
			? api<Schemas['MovementPage']>(`/movements?source=expense&source_id=${id}`, { fetch }).then(
					(p) => p.items
				)
			: Promise.resolve([]),
		id ? api<Schemas['Expense'][]>('/expenses', { fetch }) : Promise.resolve([])
	]);
	const movement = movements[0] ?? null;
	const expense = expenses.find((e) => e.id === id) ?? null;
	if (id && (!movement || !expense)) error(404);
	// cosa tocca correggerla: la riga della banca che si scollega
	const impact = movement
		? (
				await api<Schemas['MovementImpact'][]>('/movements/impact', {
					fetch,
					method: 'POST',
					body: { movements: [{ source: 'expense', source_id: movement.source_id }] }
				})
			)[0]
		: null;
	return {
		accounts,
		tags,
		centers,
		impact,
		editing: movement && expense ? { movement, expense } : null
	};
};
