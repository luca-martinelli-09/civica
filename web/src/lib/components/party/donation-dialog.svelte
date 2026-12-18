<script lang="ts">
	import { api, errorText, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { today } from '#lib/format.js';
	import { methodLabel } from '#lib/movements.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toCents } from '#lib/revenue.js';

	/** Erogazione liberale della persona: ricevuta a parte, detraibile se tracciabile. */
	let { open = $bindable(false), person }: { open?: boolean; person: string } = $props();

	let entities = $state<{ id: string; name: string }[]>([]);
	let loadError = $state<string | null>(null);
	let gift = $state({
		entity: '',
		euros: null as number | null,
		method: 'bank_transfer',
		on: today()
	});
	// a ogni apertura: gli enti che ricevono (dal marchio di ciascuno) e il modulo da capo
	$effect(() => {
		if (!open) return;
		loadError = null;
		gift = { entity: '', euros: null, method: 'bank_transfer', on: today() };
		let stale = false;
		api<Schemas['Branding'][]>('/branding')
			.then((branding) => {
				if (stale) return;
				entities = branding.map((b) => ({ id: b.legal_entity_id, name: b.name }));
				gift.entity = entities[0]?.id ?? '';
			})
			.catch((e) => !stale && (loadError = errorText(e)));
		return () => (stale = true);
	});
	const donate = () =>
		api('/donations', {
			method: 'POST',
			body: {
				legal_entity_id: gift.entity,
				donor_person_id: person,
				amount_cents: toCents(gift.euros),
				method: gift.method,
				received_on: gift.on
			} satisfies Schemas['DonationInput']
		});
</script>

<FormDialog bind:open title={m.donation_new()} onsubmit={donate}>
	<Field.FieldGroup>
		{#if loadError}<ErrorAlert message={loadError} />{/if}
		{#if entities.length > 1}
			<Field.Field>
				<Field.FieldLabel for="gift-entity">{m.ms_entity()}</Field.FieldLabel>
				<Choice
					id="gift-entity"
					items={entities.map((e) => ({ value: e.id, label: e.name }))}
					bind:value={gift.entity}
				/>
			</Field.Field>
		{/if}
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="gift-amount">{m.prices_amount()}</Field.FieldLabel>
				<Input
					id="gift-amount"
					type="number"
					min="0.01"
					step="0.01"
					required
					bind:value={gift.euros}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="gift-method">{m.payments_method()}</Field.FieldLabel>
				<Choice
					id="gift-method"
					items={['bank_transfer', 'pos', 'check', 'paypal', 'cash'].map((method) => ({
						value: method,
						label: methodLabel(method)
					}))}
					bind:value={gift.method}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="gift-on">{m.payments_on()}</Field.FieldLabel>
				<DatePicker id="gift-on" required bind:value={gift.on} />
			</Field.Field>
		</div>
		<Field.FieldDescription>{m.donation_hint()}</Field.FieldDescription>
	</Field.FieldGroup>
</FormDialog>
