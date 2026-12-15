import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** Il rendiconto di un esercizio (`?anno=`, `?entita=`): predefinito l'ultimo con dei movimenti. */
export const load: PageLoad = async ({ fetch, url }) => {
	const [years, branding, tags, lines] = await Promise.all([
		api<Schemas['CashStatementYear'][]>('/cash-statements', { fetch }),
		api<Schemas['Branding'][]>('/branding', { fetch }),
		api<Schemas['Tag'][]>('/tags', { fetch }),
		api<Schemas['ReportLine'][]>('/report-lines', { fetch })
	]);
	const entity = url.searchParams.get('entita') || branding[0]?.legal_entity_id;
	if (!entity) error(404);
	const year = Number(
		url.searchParams.get('anno') ||
			years.find((y) => y.legal_entity_id === entity)?.year ||
			new Date().getFullYear()
	);
	const path = `/legal-entities/${entity}/cash-statements/${year}`;
	const [statement, missing] = await Promise.all([
		api<Schemas['CashStatement']>(path, { fetch }),
		api<Schemas['StatementMovement'][]>(`${path}/movements`, { fetch })
	]);
	return {
		statement,
		missing,
		tags,
		lines,
		path,
		entity,
		entities: branding.map((e) => ({ id: e.legal_entity_id, name: e.name })),
		years: [...new Set([year, ...years.map((y) => y.year)])].sort((a, b) => b - a)
	};
};
