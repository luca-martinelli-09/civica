/** Un evento da aggiungere al calendario (iCalendar, RFC 5545). */
export type CalendarEvent = {
	uid: string;
	title: string;
	starts_at: string;
	ends_at: string;
	/** Giorni interi: date senza ora, la fine esclusa. */
	allDay?: boolean;
	location?: string | null;
	description?: string | null;
	url?: string;
};

// testo: virgole, punti e virgola, barre e a capo protetti come vuole lo standard
const text = (s: string) => s.replace(/[\\;,]/g, (c) => `\\${c}`).replace(/\r?\n/g, '\\n');
const utc = (iso: string) => new Date(iso).toISOString().replace(/[-:]/g, '').replace(/\.\d+/, '');
const day = (iso: string) => {
	const d = new Date(iso);
	const p = (n: number) => String(n).padStart(2, '0');
	return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}`;
};

/** Il file .ics con un evento solo. */
export function icsFile(e: CalendarEvent, now = new Date()): string {
	const when = e.allDay
		? [`DTSTART;VALUE=DATE:${day(e.starts_at)}`, `DTEND;VALUE=DATE:${day(e.ends_at)}`]
		: [`DTSTART:${utc(e.starts_at)}`, `DTEND:${utc(e.ends_at)}`];
	return [
		'BEGIN:VCALENDAR',
		'VERSION:2.0',
		'PRODID:-//gestionale//prenotazioni//IT',
		'BEGIN:VEVENT',
		`UID:${e.uid}`,
		`DTSTAMP:${utc(now.toISOString())}`,
		...when,
		`SUMMARY:${text(e.title)}`,
		...(e.location ? [`LOCATION:${text(e.location)}`] : []),
		...(e.description ? [`DESCRIPTION:${text(e.description)}`] : []),
		...(e.url ? [`URL:${e.url}`] : []),
		'END:VEVENT',
		'END:VCALENDAR',
		''
	].join('\r\n');
}

/** Scarica l'evento come file .ics. */
export function downloadIcs(e: CalendarEvent, name: string) {
	const url = URL.createObjectURL(new Blob([icsFile(e)], { type: 'text/calendar' }));
	const a = Object.assign(document.createElement('a'), { href: url, download: `${name}.ics` });
	a.click();
	URL.revokeObjectURL(url);
}
