import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import type { PageLoad } from './$types';

/** Le attività aperte stanno ora nella pagina delle iscrizioni: i vecchi link portano lì. */
export const load: PageLoad = () => {
	redirect(308, `${resolve('/portale/iscrizioni')}#iscriviti`);
};
