import { resolve } from '$app/paths';
import { api, type Schemas, unlessForbidden } from '#lib/api.js';
import { localPath } from '#lib/local-path.js';
import type { PageLoad } from './$types';

/**
 * Una cosa da fare (`nuova` per crearla, con `progetto` e `persona` facoltativi). `da` è la pagina
 * da cui si arriva, dove si torna: solo un percorso interno, mai un altro sito.
 */
export const load: PageLoad = async ({ fetch, params, url }) => {
	const q = url.searchParams;
	const task =
		params.id === 'nuova'
			? null
			: await api<Schemas['TaskDetail']>(`/tasks/${params.id}`, { fetch });
	const projectId = task ? (task.project_id ?? '') : (q.get('progetto') ?? '');
	const personId = task ? null : q.get('persona');
	const [logs, projects, person] = await Promise.all([
		task ? api<Schemas['ContactLog'][]>(`/contact-logs?task_id=${task.id}`, { fetch }) : [],
		task || projectId
			? []
			: api<Schemas['ProjectSummary'][]>('/projects', { fetch }).catch(unlessForbidden([])),
		personId ? api<Schemas['Person']>(`/persons/${personId}`, { fetch }) : null
	]);
	const back =
		localPath(q.get('da'), url.origin) ??
		(projectId
			? resolve('/(app)/progetti/[id]', { id: projectId })
			: personId
				? resolve('/(app)/persone/[id]', { id: personId })
				: resolve('/(app)/cose-da-fare'));
	return { task, logs, projects, projectId, person, back };
};
