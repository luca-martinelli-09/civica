import type { Schemas } from '#lib/api.js';

/** «Tutte le stagioni» nell'indirizzo: nessun filtro sulla stagione. */
export const ALL_SEASONS = 'tutte';

/** Come in Offerte: la stagione aperta più recente; con una stagione sola, o nessuna aperta, tutte. */
export function defaultSeason(seasons: Schemas['Season'][]): string {
	if (seasons.length < 2) return ALL_SEASONS;
	return seasons.find((s) => s.status === 'open')?.id ?? ALL_SEASONS;
}
