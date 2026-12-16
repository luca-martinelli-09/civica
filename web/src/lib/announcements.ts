import { date } from '#lib/format.js';
import { m } from '#lib/paraglide/messages.js';

/** Il periodo di un avviso in parole; senza date, niente. */
export const period = (a: { visible_from?: string | null; visible_until?: string | null }) =>
	a.visible_from && a.visible_until
		? m.an_period({ from: date(a.visible_from), to: date(a.visible_until) })
		: a.visible_from
			? m.an_period_from({ date: date(a.visible_from) })
			: a.visible_until
				? m.an_period_until({ date: date(a.visible_until) })
				: '';
