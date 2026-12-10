import { practiceOptions } from '../practice.js';
import type { PageLoad } from './$types';

export const load: PageLoad = ({ fetch }) => practiceOptions(fetch);
