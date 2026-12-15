import type { PageLoad } from './$types';
import { details } from '../rate.js';

export const load: PageLoad = async ({ fetch, parent }) => {
	const { family } = await parent();
	return { details: await details(family, fetch), wide: true };
};
