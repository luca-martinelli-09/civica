import { audienceOptions } from '../options.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch }) => ({ options: await audienceOptions(fetch) });
