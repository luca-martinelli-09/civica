import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/**
 * La prenotazione di uno spazio (`?spazio=`, anche il link che copia la segreteria). Senza spazio
 * gli spazi stanno in «Attività disponibili»: i vecchi link portano lì.
 */
export const load: PageLoad = async ({ fetch, url }) => {
	const only = url.searchParams.get('spazio');
	if (!only) redirect(308, resolve('/portale/attivita'));
	return {
		spaces: await api<Schemas['BookableSpace'][]>(
			`/bookable-spaces?${new URLSearchParams({ space: only, portal: 'true' })}`,
			{ fetch }
		)
	};
};
