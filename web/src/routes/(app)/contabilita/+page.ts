import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Prima nota di un periodo (predefinito l'anno in corso) con i saldi dei conti alla fine. */
export const load: PageLoad = async ({ fetch, url }) => {
	const year = new Date().getFullYear();
	const p = url.searchParams;
	const filters = {
		from: p.get('dal') ?? `${year}-01-01`,
		to: p.get('al') ?? `${year}-12-31`,
		account: p.get('conto') ?? '',
		tag: p.get('tag') ?? '',
		center: p.get('centro') ?? '',
		source: p.get('tipo') ?? '',
		method: p.get('metodo') ?? '',
		q: p.get('cerca') ?? ''
	};
	const query = new URLSearchParams({ from: filters.from, to: filters.to });
	if (filters.account) query.set('cash_account_id', filters.account);
	if (filters.tag) query.set('tag_id', filters.tag);
	if (filters.center) query.set('cost_center_id', filters.center);
	if (filters.source) query.set('source', filters.source);
	if (filters.method) query.set('method', filters.method);
	if (filters.q) query.set('q', filters.q);
	const [accounts, movements, tags, centers, entities, expenses, payments] = await Promise.all([
		api<Schemas['CashAccounts']>(`/cash-accounts?on=${filters.to}`, { fetch }),
		api<Schemas['Movement'][]>(`/movements?${query}`, { fetch }),
		api<Schemas['Tag'][]>('/tags', { fetch }),
		api<Schemas['CostCenter'][]>('/cost-centers', { fetch }),
		api<Schemas['Branding'][]>('/branding', { fetch }),
		api<Schemas['Expense'][]>('/expenses', { fetch }),
		api<Schemas['PersonPayment'][]>(`/payments?from=${filters.from}&to=${filters.to}`, { fetch })
	]);
	return {
		filters,
		query: query.toString(),
		accounts,
		movements,
		tags,
		centers,
		expenses,
		payments,
		entities: entities.map((e) => ({ id: e.legal_entity_id, name: e.name }))
	};
};
