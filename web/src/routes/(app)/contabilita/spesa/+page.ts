import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const [accounts, tags, centers] = await Promise.all([
		api<Schemas['CashAccounts']>('/cash-accounts', { fetch }),
		api<Schemas['Tag'][]>('/tags', { fetch }),
		api<Schemas['CostCenter'][]>('/cost-centers', { fetch })
	]);
	return { accounts, tags, centers };
};
