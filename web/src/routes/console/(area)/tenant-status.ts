import { m } from '#lib/paraglide/messages.js';

/** Gli stati di un ente nella console: etichetta, tono del chip e il valore nell'indirizzo. */
export const tenantStatuses: Record<
	string,
	{ label: () => string; tone: 'success' | 'warning' | 'muted'; param: string }
> = {
	active: { label: m.console_status_active, tone: 'success', param: 'attivo' },
	inactive: { label: m.console_status_inactive, tone: 'warning', param: 'disattivo' },
	archived: { label: m.console_status_archived, tone: 'muted', param: 'archiviato' }
};

/** Lo stato dell'API dal valore nell'indirizzo (`?stato=archiviato`). */
export const statusFromParam = (p: string | null) =>
	Object.entries(tenantStatuses).find(([, s]) => s.param === p)?.[0] ?? '';
