import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [natures, categories, plans, rules, catalog] = await Promise.all([
		api<Schemas['RevenueNature'][]>('/revenue-natures', { fetch }),
		api<Schemas['RevenueCategory'][]>('/revenue-categories', { fetch }),
		api<Schemas['InstallmentPlan'][]>('/installment-plans', { fetch }),
		api<Schemas['PriceRule'][]>('/price-rules', { fetch }),
		api<Schemas['CatalogField'][]>('/price-rules/catalog', { fetch })
	]);
	return { natures, categories, plans, rules, catalog };
};
