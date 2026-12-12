import { m } from '#lib/paraglide/messages.js';

/** Le forme giuridiche dell'entità principale di un ente (`actions::signups::LEGAL_FORMS`). */
export const legalForms: [string, () => string][] = [
	['aps', () => 'APS'],
	['asd', () => 'ASD'],
	['ssd', () => 'SSD'],
	['odv', () => 'ODV'],
	['ets', () => 'ETS'],
	['other', m.signup_other]
];
