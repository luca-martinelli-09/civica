import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import type { PageLoad } from './$types';

/** Le prenotazioni stanno in «Le mie attività», nell'elenco: i vecchi link portano lì. */
export const load: PageLoad = () => {
	redirect(308, `${resolve('/portale/agenda')}?vista=elenco`);
};
