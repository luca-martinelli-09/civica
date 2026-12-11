import { api, type Schemas } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = {
	data: 'date',
	movimento: 'description',
	importo: 'amount',
	abbinamento: 'match'
};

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
	const get = (k: string) => url.searchParams.get(k) ?? '';
	const cents = (v: string) => String(Math.round(Number(v) * 100));
	const ordine = get('ordine');
	const sort = SORTS[ordine.replace(/^-/, '')];
	const query = new URLSearchParams(
		Object.entries({
			cash_account_id: account?.id ?? '',
			from: get('dal'),
			to: get('al'),
			amount_min: get('importo_da') && cents(get('importo_da')),
			amount_max: get('importo_a') && cents(get('importo_a')),
			direction: get('verso'),
			assigned: get('abbinata') && String(get('abbinata') === '1'),
			q: get('cerca'),
			sort: sort ? `${ordine.startsWith('-') ? '-' : ''}${sort}` : ''
		}).filter(([, v]) => v)
	);
	const transactions = account
		? await api<Schemas['BankTransactionPage']>(`/bank/transactions?${query}${pageParams(url)}`, {
				fetch
			})
		: null;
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
