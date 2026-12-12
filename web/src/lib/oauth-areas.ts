import { m } from '#lib/paraglide/messages.js';

/** Livello concesso a un client MCP o a una chiave dell'API in un'area (`actions::oauth::Level`). */
export type Level = 'none' | 'read' | 'write';

/** Il nome di un'area del consenso (`actions::oauth::AREAS`), e di un livello. */
const areas: Record<string, () => string> = {
	registry: m.oauth_area_registry,
	membership: m.oauth_area_membership,
	activities: m.oauth_area_activities,
	bookings: m.oauth_area_bookings,
	accounting: m.oauth_area_accounting,
	documents: m.oauth_area_documents,
	exports: m.oauth_area_exports,
	settings: m.oauth_area_settings
};
export const areaLabel = (area: string) => areas[area]?.() ?? area;

/** Le aree, nell'ordine di `actions::oauth::AREAS`. */
export const AREAS = Object.keys(areas);

/** Che cosa c'è in un'area, in breve. */
const hints: Record<string, () => string> = {
	registry: m.oauth_area_registry_hint,
	membership: m.oauth_area_membership_hint,
	activities: m.oauth_area_activities_hint,
	bookings: m.oauth_area_bookings_hint,
	accounting: m.oauth_area_accounting_hint,
	documents: m.oauth_area_documents_hint,
	exports: m.oauth_area_exports_hint,
	settings: m.oauth_area_settings_hint
};
export const areaHint = (area: string) => hints[area]?.() ?? '';

export const LEVELS: [Level, () => string][] = [
	['none', m.oauth_level_none],
	['read', m.oauth_level_read],
	['write', m.oauth_level_write]
];
export const levelLabel = (level: Level) => LEVELS.find(([l]) => l === level)?.[1]() ?? level;
