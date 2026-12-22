import { toCents } from '#lib/revenue.js';
import { api, type Schemas } from '#lib/api.js';
import { emptyParams, pageParams, sortParam } from '#lib/filters.js';
import { today } from '#lib/format.js';
import type { PageLoad } from './$types';

/** L'ordine delle colonne (`?ordine=`, i nomi di MoneyTable) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = {
	data: 'date',
	soggetto: 'subject',
	movimento: 'description',
	conto: 'account',
	importo: 'amount'
};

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
		q: p.get('cerca') ?? '',
		direction: p.get('verso') ?? '',
		party: p.get('soggetto') ?? '',
		category: p.get('categoria') ?? '',
		min: p.get('importo_da') ?? '',
		max: p.get('importo_a') ?? '',
		matched: p.get('abbinato') ?? '',
		document: p.get('documento') ?? '',
		sort: sortParam(p, SORTS)
	};
	const cents = (v: string) => String(toCents(v));
	const bool = (v: string) => String(v === '1');
	const query = new URLSearchParams({ from: filters.from, to: filters.to });
	if (filters.account) query.set('cash_account_id', filters.account);
	if (filters.tag) query.set('tag_id', filters.tag);
	if (filters.center) query.set('cost_center_id', filters.center);
	if (filters.source) query.set('source', filters.source);
	if (filters.method) query.set('method', filters.method);
	if (filters.q) query.set('q', filters.q);
	if (filters.direction) query.set('direction', filters.direction);
	if (filters.party) query.set('party_id', filters.party);
	if (filters.category) query.set('category', filters.category);
	if (filters.min) query.set('amount_min', cents(filters.min));
	if (filters.max) query.set('amount_max', cents(filters.max));
	if (filters.matched) query.set('matched', bool(filters.matched));
	if (filters.document) query.set('has_document', bool(filters.document));
	// in pagina i più recenti in alto; l'esportazione senza un ordine scelto resta cronologica
	query.set('sort', filters.sort || '-date');
	const list = emptyParams(query);
	const [accounts, movements, tags, centers, entities, expenses, payments, categories] =
		await Promise.all([
			// i saldi a fine periodo, ma non oltre oggi: a metà anno «al 31 dic» non è un saldo vero
			api<Schemas['CashAccounts']>(
				`/cash-accounts?on=${filters.to < today() ? filters.to : today()}`,
				{
					fetch
				}
			),
			api<Schemas['MovementPage']>(`/movements?${list}${pageParams(url)}`, { fetch }),
			api<Schemas['Tag'][]>('/tags', { fetch }),
			api<Schemas['CostCenter'][]>('/cost-centers', { fetch }),
			api<Schemas['Branding'][]>('/branding', { fetch }),
			api<Schemas['Expense'][]>('/expenses', { fetch }),
			api<Schemas['PersonPayment'][]>(`/payments?from=${filters.from}&to=${filters.to}`, { fetch }),
			// le voci d'entrata servono solo al filtro: senza il permesso il filtro non c'è
			api<Schemas['RevenueCategory'][]>('/revenue-categories', { fetch }).catch(
				() => [] as Schemas['RevenueCategory'][]
			)
		]);
	return {
		filters,
		query: list.toString(),
		accounts,
		movements,
		tags,
		centers,
		expenses,
		payments,
		categories,
		entities: entities.map((e) => ({ id: e.legal_entity_id, name: e.name }))
	};
};
