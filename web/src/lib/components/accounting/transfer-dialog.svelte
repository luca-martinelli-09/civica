<script lang="ts">
	import { untrack } from 'svelte';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toCents } from '#lib/revenue.js';

	/** Giroconto fra due conti attivi: di solito dalla cassa alla banca. */
	let {
		open = $bindable(false),
		accounts
	}: { open?: boolean; accounts: Schemas['CashAccount'][] } = $props();

	let transfer = $state({ from: '', to: '', euros: 0, on: '', note: '' });
	// a ogni apertura: dalla cassa alla banca, oggi
	$effect(() => {
		if (!open) return;
		untrack(() => {
			transfer = {
				from: accounts.find((a) => a.kind === 'cash')?.id ?? accounts[0]?.id ?? '',
				to: accounts.find((a) => a.kind === 'bank')?.id ?? accounts[1]?.id ?? '',
				euros: 0,
				on: today(),
				note: ''
			};
		});
	});
	const save = () =>
		api('/cash-transfers', {
			method: 'POST',
			body: {
				from_cash_account_id: transfer.from,
				to_cash_account_id: transfer.to,
				amount_cents: toCents(transfer.euros),
				transferred_on: transfer.on,
				note: transfer.note || null
			} satisfies Schemas['CashTransferInput']
		});
</script>

<FormDialog
	bind:open
	title={m.ledger_new_transfer()}
	description={m.ledger_transfer_hint()}
	onsubmit={save}
>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="tr-from">{m.ledger_transfer_from()}</Field.FieldLabel>
			<Choice
				id="tr-from"
				items={accounts.map((a) => ({ value: a.id, label: a.name }))}
				bind:value={transfer.from}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="tr-to">{m.ledger_transfer_to()}</Field.FieldLabel>
			<Choice
				id="tr-to"
				items={accounts.map((a) => ({ value: a.id, label: a.name }))}
				bind:value={transfer.to}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="tr-amount">{m.ledger_amount()}</Field.FieldLabel>
			<Input
				id="tr-amount"
				type="number"
				min="0.01"
				step="0.01"
				required
				bind:value={transfer.euros}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="tr-on">{m.ledger_date()}</Field.FieldLabel>
			<DatePicker id="tr-on" required bind:value={transfer.on} />
		</Field.Field>
	</div>
	<Field.Field>
		<Field.FieldLabel for="tr-note">{m.ledger_note()}</Field.FieldLabel>
		<Input id="tr-note" bind:value={transfer.note} />
	</Field.Field>
</FormDialog>
