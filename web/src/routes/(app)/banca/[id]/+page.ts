import { error } from '@sveltejs/kit';
import { api, type Schemas, unlessForbidden } from '#lib/api.js';
import type { PageLoad } from './$types';

/** La riga dell'estratto da assegnare; il conto arriva dall'elenco (`?conto=`). */
export const load: PageLoad = async ({ fetch, params, url }) => {
	// etichette e categorie servono solo ad alcuni tipi: senza il permesso restano vuote
	const optional = <T>(path: string) => api<T[]>(path, { fetch }).catch(unlessForbidden([] as T[]));
	const [transaction, accounts, structure, tags, categories] = await Promise.all([
		api<Schemas['BankTransaction']>(`/bank/transactions/${params.id}`, { fetch }),
		api<Schemas['BankAccount'][]>('/bank/accounts', { fetch }),
		api<Schemas['Structure']>('/structure', { fetch }),
		optional<Schemas['Tag']>('/tags'),
		optional<Schemas['RevenueCategory']>('/revenue-categories')
	]);
	const account = accounts.find((a) => a.id === url.searchParams.get('conto') && a.kind === 'bank');
	if (!account) error(404);
	return {
		transaction,
		account,
		accounts,
		units: structure.units.filter((u) => u.active),
		tags,
		categories: categories.filter((c) => c.active)
	};
};
