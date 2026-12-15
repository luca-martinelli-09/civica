import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** I movimenti di una voce del rendiconto (`?entita=`, `?anno=`). */
export const load: PageLoad = async ({ fetch, url, params }) => {
	const entity = url.searchParams.get('entita');
	const year = url.searchParams.get('anno');
	if (!entity || !year) error(404);
	const [lines, tags, movements] = await Promise.all([
		api<Schemas['ReportLine'][]>('/report-lines', { fetch }),
		api<Schemas['Tag'][]>('/tags', { fetch }),
		api<Schemas['StatementMovement'][]>(
			`/legal-entities/${entity}/cash-statements/${year}/movements?${new URLSearchParams({ line: params.voce })}`,
			{ fetch }
		)
	]);
	const line = lines.find((l) => l.code === params.voce);
	if (!line) error(404);
	return { lines, tags, movements, line, entity, year };
};
