import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, url }) => {
	const query = new URLSearchParams(
		[...url.searchParams].filter(([k]) =>
			['q', 'location', 'category', 'status', 'due'].includes(k)
		)
	);
	const [assets, categories, options, stocks, structure, lists, alerts, requests, fieldGroups] =
		await Promise.all([
			api<Schemas['AssetRow'][]>(`/assets?${query}`, { fetch }),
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
		query: Object.fromEntries(query)
	};
};
