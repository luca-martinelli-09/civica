import { m } from '#lib/paraglide/messages.js';

/** Come si cifra il collegamento al server, nell'ordine in cui si propone. */
export const encryptions: Record<string, () => string> = {
	tls: m.mail_server_tls,
	starttls: m.mail_server_starttls,
	none: m.mail_server_none
};
/** La porta di solito usata con ogni cifratura. */
export const ports: Record<string, number> = { tls: 465, starttls: 587, none: 25 };
