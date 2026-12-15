import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Il rendiconto del 5 per mille di un anno (`?anno=`, `?entita=`), o uno nuovo. */
export const load: PageLoad = async ({ fetch, url }) => {
	const entity = url.searchParams.get('entita');
	const year = url.searchParams.get('anno');
	const path =
		entity && year ? `/legal-entities/${entity}/five-per-thousand-statements/${year}` : null;
	const [statement, list, branding] = await Promise.all([
		path ? api<Schemas['FivePerThousandStatement']>(path, { fetch }) : null,
		api<Schemas['FivePerThousandList']>('/five-per-thousand-statements', { fetch }),
		api<Schemas['Branding'][]>('/branding', { fetch })
	]);
	return {
		path,
		statement,
		// gli incassi che nessun rendiconto ha ancora preso
		receipts: list.receipts.filter(
			(r) =>
				!list.statements.some(
					(s) => s.legal_entity_id === r.legal_entity_id && s.received_on === r.received_on
				)
		),
		entities: branding.map((e) => ({ id: e.legal_entity_id, name: e.name }))
	};
};
