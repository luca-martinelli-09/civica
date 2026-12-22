import { parseAbsolute, parseDateTime, toCalendarDate, toZoned } from '@internationalized/date';

const ZONE = 'Europe/Rome';

/** Una finestra d'iscrizione online di `offer.enrollment_windows`. */
export type EnrollmentWindow = { from?: string | null; to?: string | null; condition?: unknown };

const day = (instant?: string | null) =>
	instant ? toCalendarDate(parseAbsolute(instant, ZONE)).toString() : '';
const instant = (d: string, time: string) =>
	toZoned(parseDateTime(`${d}T${time}`), ZONE).toAbsoluteString();

/** Il modulo mostra due date: più finestre, o una con condizione, non ci stanno e restano come sono. */
export const isSimple = (windows: EnrollmentWindow[]) =>
	windows.length === 0 || (windows.length === 1 && !windows[0].condition);

/** Primo e ultimo giorno d'iscrizione ('' = senza limite). */
export const windowDays = (windows: EnrollmentWindow[]) => ({
	opens_on: day(windows[0]?.from),
	closes_on: day(windows[0]?.to)
});

/** Le finestre coi giorni scelti, l'ultimo compreso; un giorno non toccato tiene la sua ora. */
export function withDays(
	windows: EnrollmentWindow[],
	opens: string,
	closes: string
): EnrollmentWindow[] {
	const was = windowDays(windows);
	if (!isSimple(windows) || (opens === was.opens_on && closes === was.closes_on)) return windows;
	if (!opens && !closes) return [];
	return [
		{
			from: opens === was.opens_on ? windows[0]?.from : opens && instant(opens, '00:00:00'),
			to: closes === was.closes_on ? windows[0]?.to : closes && instant(closes, '23:59:59')
		}
	].map((w) => ({ from: w.from || null, to: w.to || null }));
}
