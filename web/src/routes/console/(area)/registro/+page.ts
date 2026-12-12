import { api, type Schemas } from '#lib/api.js';
import { pageParams } from '#lib/filters.js';
import type { PageLoad } from './$types';

/** I filtri dall'indirizzo nei nomi dell'API. */
const FILTERS: [string, string][] = [
	['operatore', 'operator'],
	['azione', 'action'],
	['oggetto', 'target_type'],
	['id', 'target_id'],
	['dal', 'from'],
	['al', 'to']
];

/** Il registro delle azioni degli operatori, dalle più recenti. */
export const load: PageLoad = async ({ fetch, url }) => {
	const query = new URLSearchParams();
	for (const [k, name] of FILTERS) {
		const v = url.searchParams.get(k);
		if (v) query.set(name, v);
	}
	return {
		log: await api<Schemas['OperatorActionPage']>(
			`/platform/operator-actions?${query}${pageParams(url)}`,
			{ fetch }
		)
	};
};
