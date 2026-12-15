import { api, errorText, type Schemas } from '#lib/api.js';
import type { PageLoad } from './$types';

/** La lezione del QR inquadrato; un codice scaduto è un messaggio, non una pagina d'errore. */
export const load: PageLoad = async ({ fetch, url, parent }) => {
	await parent();
	const code = url.searchParams.get('codice') ?? '';
	return api<Schemas['LessonCheckin']>(`/portal/lesson-checkin?${new URLSearchParams({ code })}`, {
		fetch
	}).then(
		(lesson) => ({ code, lesson, error: null }),
		(e) => ({ code, lesson: null, error: errorText(e) })
	);
};
