<script lang="ts">
	import { toCents } from '#lib/revenue.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';

	/** Consegna di un bene singolo o di pezzi di un articolo a quantità a una persona. */
	let {
		open = $bindable(false),
		asset = null,
		stock = null,
		options
	}: {
		open?: boolean;
		asset?: Schemas['AssetRow'] | null;
		stock?: Schemas['StockRow'] | null;
		options: Schemas['AssetOptions'];
	} = $props();

	let person = $state<Schemas['PersonRow'] | null>(null);
	let form = $state({
		kind: '',
		due: '',
		accessories: '',
		euros: null as number | null,
		quantity: 1
	});
	$effect(() => {
		if (!open) return;
		person = null;
		form = {
			kind: options.loan_kinds[0]?.code ?? '',
			due: '',
			accessories: (asset?.accessories ?? []).join(', '),
			euros: null,
			quantity: 1
		};
	});
	const save = () =>
		api('/asset-loans', {
			method: 'POST',
			body: {
				asset_id: asset?.id ?? null,
				asset_stock_id: stock?.id ?? null,
				quantity: stock ? form.quantity : 1,
				person_id: person?.id ?? null,
				organization_id: null,
				kind: form.kind,
				enrollment_id: null,
				starts_on: null,
				due_on: form.due || null,
				condition_out: null,
				accessories: form.accessories
					.split(',')
					.map((a) => a.trim())
					.filter(Boolean),
				deposit_cents: form.euros ? toCents(form.euros) : null,
				note: null
			} satisfies Schemas['LoanInput']
		});
</script>

<FormDialog
	bind:open
	title={m.loan_new({ item: asset?.name ?? stock?.category_name ?? '' })}
	description={m.loan_hint()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<PersonPicker id="loan-person" label={m.loan_to()} bind:person />
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="loan-kind">{m.loan_kind()}</Field.FieldLabel>
				<Choice
					id="loan-kind"
					items={options.loan_kinds.map((k) => ({ value: k.code, label: k.label }))}
					bind:value={form.kind}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="loan-due">{m.loan_due()}</Field.FieldLabel>
				<DatePicker id="loan-due" bind:value={form.due} />
			</Field.Field>
			{#if stock}
				<Field.Field>
					<Field.FieldLabel for="loan-qty">{m.events_quantity()}</Field.FieldLabel>
					<NumberField
						id="loan-qty"
						min={1}
						max={stock.quantity_available}
						bind:value={form.quantity}
					/>
				</Field.Field>
			{/if}
			<Field.Field>
				<Field.FieldLabel for="loan-deposit">{m.loan_deposit()}</Field.FieldLabel>
				<Input id="loan-deposit" type="number" min="0" step="0.01" bind:value={form.euros} />
			</Field.Field>
		</div>
		{#if asset}
			<Field.Field>
				<Field.FieldLabel for="loan-acc">{m.inventory_accessories()}</Field.FieldLabel>
				<Input id="loan-acc" bind:value={form.accessories} />
			</Field.Field>
		{/if}
	</Field.FieldGroup>
</FormDialog>
