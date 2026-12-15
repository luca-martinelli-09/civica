<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { input } from './input.js';

	/** Il bonifico dell'entità: acceso o no, IBAN e le istruzioni che si leggono con i metodi. */
	type Entity = Schemas['EntityPaymentMethods'];
	let open = $state(false);
	let entity = $state<Entity | null>(null);
	let form = $state({ on: false, iban: '', instructions: '' });

	export function edit(e: Entity, on = false) {
		entity = e;
		form = {
			on: on || !!e.methods.find((x) => x.code === 'bank_transfer')?.enabled,
			iban: e.iban ?? '',
			instructions: e.instructions ?? ''
		};
		open = true;
	}

	const save = () =>
		api(`/legal-entities/${entity!.legal_entity_id}/payment-methods`, {
			method: 'PUT',
			body: {
				...input(entity!, 'bank_transfer', form.on),
				iban: form.iban || null,
				instructions: form.instructions || null
			} satisfies Schemas['PaymentMethodsInput']
		});
</script>

<FormDialog bind:open title={m.pm_bank()} description={entity?.name} onsubmit={save}>
	<Field.FieldGroup>
		<SwitchField
			id="bank-on"
			label={m.pm_bank_on()}
			description={m.pm_bank_on_hint()}
			bind:checked={form.on}
		/>
		<Field.Field>
			<Field.FieldLabel for="bank-iban">{m.org_sepa_iban()}</Field.FieldLabel>
			<Input
				id="bank-iban"
				class="font-mono"
				autocomplete="off"
				required={form.on}
				bind:value={form.iban}
			/>
			<Field.FieldDescription>{m.org_iban_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="bank-how">{m.org_payment_instructions()}</Field.FieldLabel>
			<Textarea
				id="bank-how"
				rows={4}
				maxlength={2000}
				placeholder={m.org_payment_instructions_example()}
				bind:value={form.instructions}
			/>
			<Field.FieldDescription>{m.org_payment_instructions_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
