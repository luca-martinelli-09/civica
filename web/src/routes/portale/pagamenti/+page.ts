import type { PageLoad } from './$types';
import { details } from '../rate.js';

export const load: PageLoad = async ({ fetch }) => {
	return { details: await details(fetch) };
};
