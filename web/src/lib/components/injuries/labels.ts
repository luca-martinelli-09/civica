import { m } from '#lib/paraglide/messages.js';

/** Gli stati della denuncia, nell'ordine in cui avanzano. */
export const claimStatuses: [string, () => string][] = [
	['to_report', m.inj_to_report],
	['reported', m.inj_reported],
	['settled', m.inj_settled],
	['rejected', m.inj_rejected],
	['not_needed', m.inj_not_needed]
];
export const claimLabel = (code: string) => claimStatuses.find(([c]) => c === code)?.[1]() ?? code;
