<script lang="ts" module>
	/** Dove si toglie un movimento fatto a mano; gli altri nascono altrove e si correggono lì. */
	export const removable: Record<string, string> = {
		expense: '/expenses',
		cash_entry: '/cash-entries',
		cash_transfer: '/cash-transfers'
	};
</script>

<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Conferma prima di togliere una spesa, un movimento a mano o un giroconto. */
	let {
		open = $bindable(false),
		movement,
		ondone
	}: {
		open?: boolean;
		movement: Schemas['Movement'] | null;
		ondone?: () => unknown;
	} = $props();

	async function remove() {
		if (!movement) return;
		await api(`${removable[movement.source]}/${movement.source_id}`, { method: 'DELETE' });
		await ondone?.();
	}
</script>

<FormDialog
	bind:open
	destructive
	title={m.ledger_delete_title({
		what: movement ? `${movement.description} · ${money(movement.amount_cents)}` : ''
	})}
	description={m.ledger_delete_hint()}
	submitLabel={m.ledger_delete()}
	onsubmit={remove}
/>
