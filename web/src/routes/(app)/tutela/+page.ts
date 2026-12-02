import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => {
	const entities = await api<Schemas['EntitySafeguarding'][]>('/safeguarding', { fetch });
	const pending = await Promise.all(
		entities.map((e) =>
			e.code
				? api<Schemas['PendingConduct'][]>(
						`/conduct-pending?legal_entity_id=${e.legal_entity_id}`,
						{
							fetch
						}
					)
				: Promise.resolve([])
		)
	);
	return { entities: entities.map((e, i) => ({ ...e, pending: pending[i] })) };
};
