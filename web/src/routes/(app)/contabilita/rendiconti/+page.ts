import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Gli esercizi, le raccolte fondi e gli anni del 5 per mille da rendicontare. */
export const load: PageLoad = async ({ fetch }) => {
	const [years, fundraisers, five, branding] = await Promise.all([
		api<Schemas['CashStatementYear'][]>('/cash-statements', { fetch }),
		api<Schemas['FundraisingSummary'][]>('/fundraising-statements', { fetch }),
		api<Schemas['FivePerThousandList']>('/five-per-thousand-statements', { fetch }),
		api<Schemas['Branding'][]>('/branding', { fetch })
	]);
	return {
		years,
		fundraisers,
		five: five.statements,
		entities: branding.map((e) => ({ id: e.legal_entity_id, name: e.name }))
	};
};
