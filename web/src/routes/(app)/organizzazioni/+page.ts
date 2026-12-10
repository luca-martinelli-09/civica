import { redirect } from '@sveltejs/kit';
import type { PageLoad } from './$types';

// l'elenco è in Anagrafica, filtrato per tipo; ricerca e ordine restano
export const load: PageLoad = ({ url }) => {
	const query = new URLSearchParams(url.searchParams);
	query.set('tipo', 'organizzazioni');
	redirect(308, `/anagrafica?${query}`);
};
