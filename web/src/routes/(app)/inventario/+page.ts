import { api, type Schemas } from '#lib/api.js';
import { emptyParams, pageParams, sortParam } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** L'ordine delle colonne (`?ordine=`) nel parametro `sort` dell'API. */
const SORTS: Record<string, string> = {
	codice: 'code',
	nome: 'name',
	posizione: 'location',
	stato: 'status',
	consegnatario: 'holder'
};

export const load: PageLoad = async ({ fetch, url }) => {
	// i filtri dell'indirizzo nei parametri dell'API
	const p = url.searchParams;
	const bool = (k: string) => (p.get(k) ? String(p.get(k) === '1') : '');
	const query = new URLSearchParams(
		Object.entries({
			q: p.get('q') ?? '',
			location: p.get('location') ?? '',
			category: p.get('category') ?? '',
			status: p.get('status') ?? '',
			condition: p.get('condizione') ?? '',
			section_id: p.get('sezione') ?? '',
			due: p.get('revisione') === '1' ? 'true' : '',
			on_loan: bool('consegnato'),
			disposed: bool('dismesso'),
			sort: sortParam(p, SORTS)
		}).filter(([, v]) => v)
	);
	const [assets, categories, options, stocks, structure, lists, alerts, requests, fieldGroups] =
		await Promise.all([
			api<Schemas['Page_AssetRow']>(`/assets?${emptyParams(query)}${pageParams(url)}`, { fetch }),
			api<Schemas['AssetCategory'][]>('/asset-categories', { fetch }),
			api<Schemas['AssetOptions']>('/asset-options', { fetch }),
			api<Schemas['StockRow'][]>('/asset-stocks', { fetch }),
			api<Schemas['Structure']>('/structure', { fetch }),
			api<Schemas['OptionList'][]>('/option-lists', { fetch }),
			api<Schemas['Loan'][]>('/asset-loans?alerts=true', { fetch }),
			api<Schemas['LoanRequest'][]>('/loan-requests', { fetch }),
			api<Schemas['FieldGroup'][]>('/custom-fields?entity=asset', { fetch })
		]);
	return {
		assets,
		categories,
		options,
		stocks,
		structure,
		lists,
		alerts,
		requests,
		fieldGroups,
		query: Object.fromEntries(emptyParams(query))
	};
};
