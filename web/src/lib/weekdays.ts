import { getLocale } from '#lib/paraglide/runtime.js';

/** Giorni come in RFC 5545, dal lunedì. */
export const DAYS = ['MO', 'TU', 'WE', 'TH', 'FR', 'SA', 'SU'] as const;

/** Nome breve del giorno nella lingua corrente (0 = lunedì). */
export const dayName = (i: number, weekday: 'short' | 'long' = 'short') =>
	new Intl.DateTimeFormat(getLocale(), { weekday }).format(new Date(2024, 0, 1 + i));

/** Ricorrenza settimanale nei giorni scelti; nessun giorno = una volta sola. */
export const weekly = (days: string[]) =>
	days.length ? `FREQ=WEEKLY;BYDAY=${DAYS.filter((d) => days.includes(d)).join(',')}` : null;

/** I giorni di una regola `BYDAY`, come codici. */
export const codesOf = (rrule: string | null | undefined) =>
	/BYDAY=([A-Z,]+)/.exec(rrule ?? '')?.[1].split(',') ?? [];

/** I giorni di una regola `BYDAY`, come nomi brevi. */
export const daysOf = (rrule: string | null | undefined) =>
	codesOf(rrule).map((d) => dayName(DAYS.indexOf(d as (typeof DAYS)[number])));
