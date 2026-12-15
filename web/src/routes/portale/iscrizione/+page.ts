import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import type { PageLoad } from './$types';

/** Le attività aperte stanno in «Attività disponibili»: i vecchi link portano lì. */
export const load: PageLoad = () => {
	redirect(308, `${resolve('/portale/attivita')}?tipo=corsi`);
};
