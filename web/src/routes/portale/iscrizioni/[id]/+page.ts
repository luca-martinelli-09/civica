import { error } from '@sveltejs/kit';
import { api, type Schemas } from '#lib/api.js';
import { details } from '../../rate.js';
import type { PageLoad } from './$types';

/** Un'iscrizione della famiglia (le altre sono 404), con la persona, le rate e le prossime lezioni. */
export const load: PageLoad = async ({ fetch, params, parent }) => {
	const { family } = await parent();
	const people = await details(family, fetch);
	const detail = people.find((d) => d.enrollments.some((e) => e.id === params.id));
	if (!detail) error(404);
	const enrollment = detail.enrollments.find((e) => e.id === params.id)!;
	const range = new URLSearchParams({
		from: new Date().toISOString(),
		to: new Date(Date.now() + 30 * 86_400_000).toISOString()
	});
	const lessons = await api<Schemas['FamilyLesson'][]>(
		`/portal/people/${detail.person.id}/register?${range}`,
		{ fetch }
	);
	return {
		detail,
		enrollment,
		// il registro arriva dal più recente: qui servono le prossime, la prima in alto
		lessons: lessons
			.filter((l) => l.offer_name === enrollment.offer_name)
			.sort((a, b) => a.starts_at.localeCompare(b.starts_at))
	};
};
