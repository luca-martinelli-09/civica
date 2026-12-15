import { details } from '../rate.js';
import type { PageLoad } from './$types';

/** La famiglia: le persone dell'account, con le iscrizioni di ognuna per contarle. */
export const load: PageLoad = async ({ fetch, parent }) => {
	const { family } = await parent();
	return { people: await details(family, fetch), wide: true };
};
