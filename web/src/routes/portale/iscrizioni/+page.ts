import { details } from '../rate.js';
import type { PageLoad } from './$types';

/** Le iscrizioni di ogni persona della famiglia, con rate e incassi. */
export const load: PageLoad = async ({ fetch, parent }) => {
	const { family } = await parent();
	return { people: await details(family, fetch) };
};
