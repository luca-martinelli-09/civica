import { api, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';
import { loadSection, sectionOf } from './sections.js';

/**
 * La persona, il riepilogo (conteggi della barra e riassunti della panoramica) e la sola sezione
 * aperta; le altre le carica la pagina quando si aprono. La sezione si legge senza farne una
 * dipendenza (`untrack`): cambiarla non rifà questo load, e dopo un salvataggio (`reload()`) lui
 * ricarica la sezione aperta in quel momento.
 */
export const load: PageLoad = async ({ fetch, params, parent, url, untrack }) => {
	const { me } = await parent();
	const get = <T>(path: string) => api<T>(`/persons/${params.id}${path}`, { fetch });
	const [person, merges, summary, sections] = await Promise.all([
		get<Schemas['Person']>(''),
		get<Schemas['MergeInfo'][]>('/merges'),
		get<Schemas['PersonSummary']>('/summary'),
		loadSection(
			untrack(() => sectionOf(url)),
			{ id: params.id, me, fetch }
		)
	]);
	return { person, merges, summary, sections };
};
