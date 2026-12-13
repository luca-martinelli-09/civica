<script lang="ts">
	import { toCents } from '#lib/revenue.js';
	import { today } from '#lib/format.js';
	import { api, errorText, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import MovementImpact, { impactOf } from './movement-impact.svelte';

	/** Entrata o uscita a mano su un conto (interessi, spese bancarie, un'entrata senza ricevuta);
	 * con `editing` si corregge quella registrata, tenendo tag e centro di costo. */
	let {
		open = $bindable(false),
		accounts,
		editing = null
	}: {
		open?: boolean;
		accounts: Schemas['CashAccount'][];
		editing?: Schemas['Movement'] | null;
	} = $props();

	let entry = $state({ account: '', direction: 'out', euros: 0, on: '', description: '' });
	let impact = $state<Schemas['MovementImpact'] | null>(null);
	let impactError = $state<string | null>(null);
	$effect(() => {
		impact = null;
		impactError = null;
		// chiuso o cambiato movimento, la risposta di prima non scrive più
		let stale = false;
		if (!open) return;
		const e = editing;
		if (e)
			impactOf([e])
				.then(([i]) => !stale && (impact = i))
				.catch((err) => !stale && (impactError = errorText(err)));
		entry = {
			account: e?.cash_account_id ?? accounts[0]?.id ?? '',
			direction: e && e.amount_cents > 0 ? 'in' : 'out',
			euros: e ? Math.abs(e.amount_cents) / 100 : 0,
			on: e?.day ?? today(),
			description: e?.description ?? ''
		};
		return () => (stale = true);
	});
	const save = () =>
		api(editing ? `/cash-entries/${editing.source_id}` : '/cash-entries', {
			method: editing ? 'PUT' : 'POST',
			body: {
				cash_account_id: entry.account,
				entry_date: entry.on,
				amount_cents: toCents(entry.euros) * (entry.direction === 'out' ? -1 : 1),
				description: entry.description,
				cost_center_id: editing?.cost_center_id ?? null,
				tag_ids: editing?.tag_ids ?? []
			} satisfies Schemas['CashEntryInput']
		});
</script>

<FormDialog
	bind:open
	title={editing ? m.ledger_edit_entry() : m.ledger_new_entry()}
	description={m.ledger_entry_hint()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<MovementImpact {impact} error={impactError} />
		<Field.Field>
			<Field.FieldLabel for="en-desc">{m.ledger_description_label()}</Field.FieldLabel>
			<Input id="en-desc" required bind:value={entry.description} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="en-account">{m.ledger_account()}</Field.FieldLabel>
				<Choice
					id="en-account"
					items={accounts.map((a) => ({ value: a.id, label: a.name }))}
					bind:value={entry.account}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="en-dir">{m.ledger_direction()}</Field.FieldLabel>
				<Choice
					id="en-dir"
					items={[
						{ value: 'out', label: m.ledger_out() },
						{ value: 'in', label: m.ledger_in() }
					]}
					bind:value={entry.direction}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="en-amount">{m.ledger_amount()}</Field.FieldLabel>
				<Input
					id="en-amount"
					type="number"
					min="0.01"
					step="0.01"
					required
					bind:value={entry.euros}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="en-on">{m.ledger_date()}</Field.FieldLabel>
				<DatePicker id="en-on" required bind:value={entry.on} />
			</Field.Field>
		</div>
	</Field.FieldGroup>
</FormDialog>
