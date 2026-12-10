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
			? api<Schemas['Movement'][]>(`/movements?source=expense&source_id=${id}`, { fetch })
			: Promise.resolve([]),
		id ? api<Schemas['Expense'][]>('/expenses', { fetch }) : Promise.resolve([])
	]);
	const movement = movements[0] ?? null;
	const expense = expenses.find((e) => e.id === id) ?? null;
	if (id && (!movement || !expense)) error(404);
	return { accounts, tags, centers, editing: movement && expense ? { movement, expense } : null };
};
