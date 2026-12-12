import { request } from 'node:http';
import type { Handle } from '@sveltejs/kit/hooks';
import { sequence } from '@sveltejs/kit/hooks';
import { getTextDirection } from '#lib/paraglide/runtime.js';
import { paraglideMiddleware } from '#lib/paraglide/server.js';

const handleParaglide: Handle = ({ event, resolve }) =>
	paraglideMiddleware(event.request, ({ request, locale }) => {
		return resolve(
			{ ...event, request },
			{
				transformPageChunk: ({ html }) =>
					html
						.replace('%paraglide.lang%', locale)
						.replace('%paraglide.dir%', getTextDirection(locale))
			}
		);
	});

/** Dove risponde l'API: `API_ORIGIN`, o in sviluppo l'indirizzo di `BIND`. */
const apiOrigin = () => process.env.API_ORIGIN ?? `http://${process.env.BIND ?? '127.0.0.1:3110'}`;

/**
 * I siti che possono incorniciare i widget dell'ente del dominio. L'API riconosce l'ente dall'Host,
 * che il `fetch` di Node non lascia impostare (e `event.fetch` verso `/api` resterebbe dentro
 * SvelteKit): si chiama con `node:http`.
 */
function widgetOrigins(host: string): Promise<{ origins: string[] }> {
	const api = new URL('/api/public/widget-origins', apiOrigin());
	return new Promise((done, fail) => {
		const req = request(api, { headers: { host }, timeout: 2000 }, (res) => {
			let body = '';
			res.setEncoding('utf8');
			res.on('data', (chunk: string) => (body += chunk));
			res.on('end', () => {
				if (res.statusCode !== 200) return fail(new Error(`widget-origins ${res.statusCode}`));
				try {
					done(JSON.parse(body));
				} catch (e) {
					fail(e);
				}
			});
		});
		req.on('timeout', () => req.destroy(new Error('widget-origins: timeout')));
		req.on('error', fail);
		req.end();
	});
}

// Intestazioni di sicurezza delle pagine; le pagine /widget/… si incorniciano solo dai siti
// autorizzati dall'ente del dominio, le altre solo dallo stesso sito.
const handleWidgets: Handle = async ({ event, resolve }) => {
	const response = await resolve(event);
	response.headers.set('x-content-type-options', 'nosniff');
	response.headers.set('referrer-policy', 'strict-origin-when-cross-origin');
	if (event.url.protocol === 'https:')
		response.headers.set('strict-transport-security', 'max-age=31536000; includeSubDomains');
	if (!event.url.pathname.startsWith('/widget/')) {
		response.headers.set('x-frame-options', 'SAMEORIGIN');
		return response;
	}
	let origins: string[] = [];
	try {
		origins = (await widgetOrigins(event.url.host)).origins;
	} catch {
		// senza risposta dall'API il widget resta incorniciabile solo dal sito stesso
	}
	// la CSP di SvelteKit (nella build) resta: cambia solo chi può incorniciare
	const ancestors = `frame-ancestors 'self' ${origins.join(' ')}`.trim();
	const csp = response.headers.get('content-security-policy');
	response.headers.set(
		'content-security-policy',
		csp ? csp.replace(/frame-ancestors [^;]*/, ancestors) : ancestors
	);
	return response;
};

export const handle: Handle = sequence(handleWidgets, handleParaglide);
