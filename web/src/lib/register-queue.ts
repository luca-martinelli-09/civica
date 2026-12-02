import { api, ApiError, type Schemas } from '#lib/api.js';

/**
 * Registrazioni fatte senza rete: restano sul telefono, una per lezione (vince l'ultima), e
 * partono quando la rete torna. La registrazione sostituisce stato e presenze, quindi
 * rimandarla non crea doppioni.
 */
const KEY = 'register-queue';

type Queue = Record<string, Schemas['RecordInput']>;

function read(): Queue {
	try {
		return JSON.parse(localStorage.getItem(KEY) ?? '{}') as Queue;
	} catch {
		return {};
	}
}

function write(queue: Queue) {
	try {
		localStorage.setItem(KEY, JSON.stringify(queue));
	} catch {
		// shortcut: senza spazio sul telefono la registrazione resta solo in pagina
	}
}

export const pending = () => Object.keys(read()).length;

/** Salva o mette in coda: `queued` se la rete manca. Gli errori del server passano. */
export async function record(
	occurrence: string,
	body: Schemas['RecordInput']
): Promise<'sent' | 'queued'> {
	try {
		await api(`/occurrences/${occurrence}/record`, { method: 'PUT', body });
		const queue = read();
		delete queue[occurrence];
		write(queue);
		return 'sent';
	} catch (e) {
		if (e instanceof ApiError) throw e;
		write({ ...read(), [occurrence]: body });
		return 'queued';
	}
}

/** Prova a inviare la coda; restituisce quante ne restano. */
export async function flush(): Promise<number> {
	for (const [occurrence, body] of Object.entries(read())) {
		try {
			await api(`/occurrences/${occurrence}/record`, { method: 'PUT', body });
		} catch (e) {
			// senza rete si riprova dopo; un rifiuto del server non si ripete all'infinito
			if (!(e instanceof ApiError)) break;
		}
		const queue = read();
		delete queue[occurrence];
		write(queue);
	}
	return pending();
}

/**
 * Prima dell'uscita: la coda parte (serve la rete, come all'uscita stessa) e la copia del registro
 * tenuta dal service worker si toglie, perché sul dispositivo condiviso non passi al prossimo.
 */
export async function leaveDevice() {
	await flush();
	if ('caches' in window) await caches.delete('registro');
}
