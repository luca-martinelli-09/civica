import type { Me, Schemas } from './api.js';

type Owner = Pick<Me, 'tenant_slug' | 'account_id'>;
type Body = Schemas['RecordInput'];
type Item = { body: Body; version: string; rejected?: number };
type Sender = (id: string, body: Body) => Promise<void>;

export class StorageError extends Error {}

// Una chiave per lezione. Una conferma tardiva non può rimuovere una modifica successiva.
export function outbox(store: Storage, me: Owner, send: Sender) {
	const prefix = `register-queue:${me.tenant_slug}:${me.account_id}:`;
	function ids() {
		const entries: string[] = [];
		for (let i = 0; i < store.length; i++) {
			const key = store.key(i);
			if (key?.startsWith(prefix)) entries.push(key.slice(prefix.length));
		}
		return entries;
	}
	function get(id: string): Item | null {
		return JSON.parse(store.getItem(prefix + id) ?? 'null');
	}
	function write(id: string, item: Item) {
		try {
			store.setItem(prefix + id, JSON.stringify(item));
		} catch {
			throw new StorageError();
		}
	}
	async function dispatch(id: string, item: Item, manual: boolean) {
		async function attempt() {
			if (get(id)?.version !== item.version) return 'updated' as const;
			try {
				await send(id, item.body);
			} catch (e) {
				const status = Number((e as { status?: number })?.status);
				if (status === 401) {
					if (manual) throw e;
					return 'paused' as const;
				}
				if (status >= 400 && status < 500 && status !== 429 && status !== 408) {
					if (get(id)?.version === item.version) write(id, { ...item, rejected: status });
					if (manual) throw e;
					return 'rejected' as const;
				}
				return 'queued' as const;
			}
			if (get(id)?.version === item.version) store.removeItem(prefix + id);
			return 'sent' as const;
		}
		const locks = typeof window !== 'undefined' ? window.navigator?.locks : undefined;
		return locks ? locks.request(prefix + id, attempt) : attempt();
	}
	async function record(id: string, body: Body): Promise<'queued' | 'sent'> {
		const item = { version: crypto.randomUUID(), body: { ...body, recorded_by: me.account_id } };
		write(id, item);
		return (await dispatch(id, item, true)) === 'sent' ? 'sent' : 'queued';
	}
	async function flush() {
		let paused = false;
		for (const id of ids()) {
			const item = get(id);
			if (!item || item.rejected) continue;
			const result = await dispatch(id, item, false);
			paused = result === 'paused';
			if (paused || result === 'queued') break;
		}
		const remaining = ids();
		return {
			waiting: remaining.length,
			paused,
			rejected: remaining.filter((id) => get(id)?.rejected)
		};
	}
	function draft(id: string) {
		try {
			return get(id)?.body;
		} catch {
			return undefined;
		}
	}
	return { record, flush, draft, pending: () => ids().length };
}
