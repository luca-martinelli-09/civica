import { api, type Schemas } from '#lib/api.js';

/** Il browser gestisce le passkey e ne converte le opzioni da JSON (Chrome 129, Firefox 119, Safari 18.4). */
export function passkeysSupported(): boolean {
	return (
		typeof PublicKeyCredential !== 'undefined' &&
		'parseRequestOptionsFromJSON' in PublicKeyCredential
	);
}

/** L'utente ha chiuso la finestra del dispositivo: non è un errore da mostrare. */
export function isCancelled(e: unknown): boolean {
	return e instanceof DOMException && (e.name === 'NotAllowedError' || e.name === 'AbortError');
}

/** Le passkey degli account dell'ente o quelle degli operatori della console. */
export type PasskeyBase = '/auth/passkeys' | '/platform/passkeys';

type Options<T> = { publicKey: T };

/** Crea una passkey per chi ha aperto la sessione e la salva con il nome scelto. */
export async function createPasskey(
	base: PasskeyBase,
	name: string
): Promise<Schemas['PasskeyInfo']> {
	const { ceremony_id, options } = await api<Schemas['Ceremony']>(`${base}/register/challenge`, {
		method: 'POST'
	});
	const publicKey = PublicKeyCredential.parseCreationOptionsFromJSON(
		(options as Options<PublicKeyCredentialCreationOptionsJSON>).publicKey
	);
	const credential = (await navigator.credentials.create({ publicKey })) as PublicKeyCredential;
	return api<Schemas['PasskeyInfo']>(`${base}/register/finish`, {
		method: 'POST',
		body: { ceremony_id, name, credential: credential.toJSON() } satisfies Schemas['RegisterFinish']
	});
}

/** Accesso con una passkey di questo dominio: il dispositivo propone quelle salvate. */
export async function signInWithPasskey(base: PasskeyBase): Promise<void> {
	const { ceremony_id, options } = await api<Schemas['Ceremony']>(`${base}/login/challenge`, {
		method: 'POST'
	});
	const publicKey = PublicKeyCredential.parseRequestOptionsFromJSON(
		(options as Options<PublicKeyCredentialRequestOptionsJSON>).publicKey
	);
	const credential = (await navigator.credentials.get({ publicKey })) as PublicKeyCredential;
	await api(`${base}/login/finish`, {
		method: 'POST',
		body: { ceremony_id, credential: credential.toJSON() } satisfies Schemas['LoginFinish']
	});
}
