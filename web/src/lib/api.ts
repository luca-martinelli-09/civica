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
		// il motivo di un controllo che blocca sta nel dettaglio: serve ovunque si mostri l'errore
		const blocked = code === 'check.blocked' && detail;
		super(blocked ? `${translateErrorCode(code)} ${detail}` : translateErrorCode(code));
		if (blocked) this.detail = undefined;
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

/** Il testo da mostrare per un errore qualsiasi: quello tradotto dell'API o «errore interno». */
export const errorText = (e: unknown) => (e instanceof ApiError ? e.message : m.error_internal());

/**
 * Per un `.catch` dove chi non ha il permesso vede la pagina senza quella parte: il 403 diventa
 * `empty`, ogni altro errore (rete, 500, sessione scaduta) resta un errore e si mostra.
 */
export const unlessForbidden =
	<T>(empty: T) =>
	(e: unknown): T => {
		if (e instanceof ApiError && e.status === 403) return empty;
		throw e;
	};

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
