import { error } from '@sveltejs/kit';
import { blocks, legalDocs } from '#lib/legal.js';
import type { PageLoad } from './$types';

export const load: PageLoad = ({ params }) => {
	const text = legalDocs[params.doc];
	if (!text) error(404);
	return { blocks: blocks(text) };
};
