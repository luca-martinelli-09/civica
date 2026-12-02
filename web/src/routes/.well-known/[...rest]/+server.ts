import { error } from '@sveltejs/kit';
import type { RequestHandler } from './$types';

// Metadati OAuth del server MCP: stanno alla radice del dominio, li scrive l'API (oauth.rs).
// Anche `oauth-protected-resource/api/mcp`, la forma con il percorso della risorsa.
export const GET: RequestHandler = async ({ params, fetch, url }) => {
	const name = params.rest.split('/')[0];
	if (name !== 'oauth-authorization-server' && name !== 'oauth-protected-resource') error(404);
	const res = await fetch(new URL(`/api/.well-known/${name}`, url));
	return new Response(res.body, {
		status: res.status,
		headers: { 'content-type': 'application/json', 'access-control-allow-origin': '*' }
	});
};
