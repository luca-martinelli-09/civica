import type { BadgeVariant } from '#lib/components/ui/badge/index.js';
import { m } from '#lib/paraglide/messages.js';

const labels: Record<string, () => string> = {
	info: m.severity_info,
	warn: m.severity_warn,
	approval: m.severity_approval,
	block: m.severity_block
};

/** Livello di un controllo di coerenza: etichetta e colore del badge. */
export const severityLabel = (s: string) => labels[s]?.() ?? s;

export const severityVariant = (s: string): BadgeVariant =>
	s === 'block'
		? 'destructive'
		: s === 'approval'
			? 'default'
			: s === 'warn'
				? 'secondary'
				: 'outline';
