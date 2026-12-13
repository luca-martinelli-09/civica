<script lang="ts">
	import { toCents } from '#lib/revenue.js';
	import { api, errorText, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox, { type ComboItem } from '#lib/components/app/combobox.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { date } from '#lib/format.js';
	import { editableFields, methodLabel, sources } from '#lib/movements.js';
	import { m } from '#lib/paraglide/messages.js';
	import { searchParties } from '#lib/search.js';
	import MovementImpact, { impactOf } from './movement-impact.svelte';

	/**
	 * Corregge un movimento della prima nota (incasso, commissione, rimborso, movimento a mano,
	 * giroconto): manda solo i campi cambiati, e prima dice cosa tocca.
	 */
	let {
		open = $bindable(false),
		movement,
		accounts
	}: {
		open?: boolean;
		movement: Schemas['Movement'] | null;
		accounts: Schemas['CashAccount'][];
	} = $props();

	const fields = $derived(movement ? editableFields[movement.source] : undefined);
	let form = $state({
		day: '',
		euros: 0,
		account: '',
		method: '',
		party: null as ComboItem | null,
		description: ''
	});
	let impact = $state<Schemas['MovementImpact'] | null>(null);
	let impactError = $state<string | null>(null);
	let done = $state<string | undefined>();
	$effect(() => {
		impact = null;
		impactError = null;
		// chiuso o cambiato movimento, la risposta di prima non scrive più
		let stale = false;
		done = undefined;
		const mv = movement;
		if (!open || !mv) return;
		form = {
			day: mv.day,
			euros: Math.abs(mv.amount_cents) / 100,
			account: mv.cash_account_id ?? '',
			method: mv.method ?? '',
			party: mv.person_id ? { value: mv.person_id, label: mv.counterpart ?? '' } : null,
			description: mv.description
		};
		impactOf([mv])
			.then(([i]) => !stale && (impact = i))
			.catch((err) => !stale && (impactError = errorText(err)));
		return () => (stale = true);
	});

	async function save() {
		const mv = movement;
		if (!mv || !fields) return;
		const cents = toCents(form.euros);
		const body: Schemas['MovementEdit'] = {};
		if (fields.day && form.day !== mv.day) body.day = form.day;
		if (cents !== Math.abs(mv.amount_cents)) body.amount_cents = cents;
		if (fields.account && form.account && form.account !== mv.cash_account_id)
			body.cash_account_id = form.account;
		if (fields.methods.length && form.method && form.method !== mv.method)
			body.method = form.method;
		if (fields.party && form.party && form.party.value !== mv.person_id)
			body.party_id = form.party.value;
		if (fields.description && form.description !== mv.description)
			body.description = form.description;
		const r = await api<Schemas['MovementImpact']>(`/movements/${mv.source}/${mv.source_id}`, {
			method: 'PATCH',
			body
		});
		if (r.bank_booked_on) done = m.movement_unlinked({ day: date(r.bank_booked_on) });
	}
</script>

<FormDialog
	bind:open
	title={m.movement_edit_title({ what: movement ? (sources[movement.source]?.() ?? '') : '' })}
	description={movement?.source === 'payment_fee' ? m.movement_edit_fee_hint() : undefined}
	doneMessage={done}
	onsubmit={save}
>
	<Field.FieldGroup>
		<MovementImpact {impact} error={impactError} />
		{#if fields?.description}
			<Field.Field>
				<Field.FieldLabel for="mv-desc"
					>{movement?.source === 'refund'
						? m.movement_refund_reason()
						: m.ledger_description_label()}</Field.FieldLabel
				>
				<Input
					id="mv-desc"
					required={movement?.source === 'refund'}
					bind:value={form.description}
				/>
			</Field.Field>
		{/if}
		{#if fields?.party}
			<Field.Field>
				<Field.FieldLabel for="mv-party">{m.ledger_counterpart()}</Field.FieldLabel>
				<Combobox id="mv-party" search={searchParties} bind:value={form.party} />
			</Field.Field>
		{/if}
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="mv-amount">{m.ledger_amount()}</Field.FieldLabel>
				<Input
					id="mv-amount"
					type="number"
					min="0.01"
					step="0.01"
					required
					bind:value={form.euros}
				/>
			</Field.Field>
			{#if fields?.day}
				<Field.Field>
					<Field.FieldLabel for="mv-day">{m.ledger_date()}</Field.FieldLabel>
					<DatePicker id="mv-day" required bind:value={form.day} />
				</Field.Field>
			{/if}
			{#if fields?.account}
				<Field.Field>
					<Field.FieldLabel for="mv-account">{m.ledger_account()}</Field.FieldLabel>
					<Choice
						id="mv-account"
						items={accounts.map((a) => ({ value: a.id, label: a.name }))}
						bind:value={form.account}
					/>
				</Field.Field>
			{/if}
			{#if fields?.methods.length}
				<Field.Field>
					<Field.FieldLabel for="mv-method">{m.ledger_method()}</Field.FieldLabel>
					<Choice
						id="mv-method"
						items={fields.methods.map((code) => ({ value: code, label: methodLabel(code) }))}
						bind:value={form.method}
					/>
				</Field.Field>
			{/if}
		</div>
	</Field.FieldGroup>
</FormDialog>
