<script lang="ts">
	import { api, errorText, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import MovementImpact, { impactOf } from './movement-impact.svelte';

	/** Conferma prima di togliere un movimento di qualunque origine, con quello che tocca. */
	let {
		open = $bindable(false),
		movement,
		ondone
	}: {
		open?: boolean;
		movement: Schemas['Movement'] | null;
		ondone?: () => unknown;
	} = $props();

	let impact = $state<Schemas['MovementImpact'] | null>(null);
	let impactError = $state<string | null>(null);
	let done = $state<string | undefined>();
	$effect(() => {
		impact = null;
		impactError = null;
		// chiuso o cambiato movimento, la risposta di prima non scrive più
		let stale = false;
		done = undefined;
		if (open && movement)
			impactOf([movement])
				.then(([i]) => !stale && (impact = i))
				.catch((err) => !stale && (impactError = errorText(err)));
		return () => (stale = true);
	});

	async function remove() {
		if (!movement) return;
		const r = await api<Schemas['MovementImpact']>(
			`/movements/${movement.source}/${movement.source_id}`,
			{ method: 'DELETE' }
		);
		if (r.bank_booked_on) done = m.movement_unlinked({ day: date(r.bank_booked_on) });
		await ondone?.();
	}
</script>

<FormDialog
	bind:open
	destructive
	title={m.ledger_delete_title({
		what: movement
			? `${movement.counterpart ?? movement.description} · ${money(movement.amount_cents)}`
			: ''
	})}
	description={movement?.source === 'payment'
		? m.ledger_delete_payment_hint()
		: m.ledger_delete_hint()}
	submitLabel={m.ledger_delete()}
	doneMessage={done}
	onsubmit={remove}
>
	<MovementImpact {impact} error={impactError} removing />
</FormDialog>
