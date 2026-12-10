import type { components } from './api/schema.js';
import { m } from '#lib/paraglide/messages.js';

/** Errore dell'API: il backend restituisce solo un codice, qui diventa un testo tradotto. */
/** Errore con un messaggio già pronto per chi usa l'interfaccia (es. JSON non valido in un modulo). */
export class UserError extends Error {}

export class ApiError extends Error {
	constructor(
		readonly status: number,
		readonly code: string,
		/** Dettaglio non tradotto, per chi scrive un modello (riga e motivo). */
		readonly detail?: string,
		/** Input non valido: il codice di ogni campo sbagliato. */
		readonly fields?: Record<string, string>
	) {
		super(translateErrorCode(code));
	}
}

export function translateErrorCode(code: string): string {
	const key = `error_${code.replaceAll('.', '_')}`;
	const translate = (m as unknown as Record<string, (() => string) | undefined>)[key];
	return translate ? translate() : m.error_internal();
}

/** Chiamata all'API dello stesso ente (stesso sottodominio, cookie di sessione incluso). */
type Init = { method?: string; body?: unknown; fetch?: typeof fetch; signal?: AbortSignal };

/** Risposta grezza (HTML, PDF), con gli stessi errori di `api`. */
export async function apiRaw(path: string, init: Init = {}): Promise<Response> {
	// un file (Blob) parte così com'è, tutto il resto come JSON
	const raw = init.body instanceof Blob;
	const res = await (init.fetch ?? fetch)(`/api${path}`, {
		method: init.method ?? 'GET',
		signal: init.signal,
		headers:
			init.body === undefined
				? {}
				: { 'content-type': raw ? 'application/octet-stream' : 'application/json' },
		body:
			init.body === undefined ? undefined : raw ? (init.body as Blob) : JSON.stringify(init.body)
	});
	if (!res.ok) {
		const payload = await res.json().catch(() => null);
		throw new ApiError(
			res.status,
			payload?.error?.code ?? 'internal',
			payload?.error?.detail,
			payload?.error?.fields ?? undefined
		);
	}
	return res;
}

export async function api<T>(path: string, init: Init = {}): Promise<T> {
	const res = await apiRaw(path, init);
	return (res.status === 204 ? undefined : await res.json()) as T;
}

/** Fa scaricare un file ricevuto dall'API. */
export async function downloadBlob(res: Response, fallback: string) {
	const name = /filename="([^"]+)"/.exec(res.headers.get('content-disposition') ?? '')?.[1];
	const url = URL.createObjectURL(await res.blob());
	const a = Object.assign(document.createElement('a'), { href: url, download: name ?? fallback });
	a.click();
	URL.revokeObjectURL(url);
}

/** Tipi generati dal contratto OpenAPI del backend (`npm run gen:api`): mai scritti a mano. */
export type Schemas = components['schemas'];
export type Me = Schemas['Me'];
