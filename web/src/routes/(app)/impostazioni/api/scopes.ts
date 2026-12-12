import { m } from '#lib/paraglide/messages.js';

/** I permessi di una chiave dell'API pubblica (`actions::api_keys::SCOPES`). */
export const SCOPES: [string, () => string][] = [
	['enrollments.read', m.apikey_scope_enrollments],
	['offers.read', m.apikey_scope_offers]
];
export const scopeLabel = (s: string) => SCOPES.find(([k]) => k === s)?.[1]() ?? s;
