import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	// etichette e categorie servono solo ad «Assegna come…»: senza il permesso restano vuote
	const optional = <T>(path: string) => api<T[]>(path, { fetch }).catch(() => [] as T[]);
	const [accounts, entities, structure, tags, categories] = await Promise.all([
		api<Schemas['BankAccount'][]>('/bank/accounts', { fetch }),
		api<Schemas['Branding'][]>('/branding', { fetch }),
		api<Schemas['Structure']>('/structure', { fetch }),
		optional<Schemas['Tag']>('/tags'),
		optional<Schemas['RevenueCategory']>('/revenue-categories')
	]);
	const banks = accounts.filter((a) => a.kind === 'bank');
	const account = banks.find((a) => a.id === url.searchParams.get('conto')) ?? banks[0];
	const transactions = account
		? await api<Schemas['BankTransaction'][]>(`/bank/transactions?cash_account_id=${account.id}`, {
				fetch
			})
		: [];
	return {
		account,
		accounts,
		banks,
		entities: entities.map((e) => ({ id: e.legal_entity_id, name: e.name })),
		units: structure.units.filter((u) => u.active),
		tags,
		categories: categories.filter((c) => c.active),
		transactions
	};
};
