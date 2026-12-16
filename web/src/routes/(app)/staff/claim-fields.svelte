<script lang="ts" module>
	/** I dati di un rimborso spese nel modulo, importo in euro. */
	export type ClaimForm = { kind: string; description: string; euros: number; on: string };
</script>

<script lang="ts">
	import Choice from '#lib/components/app/choice.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** I campi del rimborso spese: gli stessi per chiederlo dal portale e per correggerlo. */
	let { claim = $bindable() }: { claim: ClaimForm } = $props();
</script>

<Field.FieldGroup>
	<Field.Field>
		<Field.FieldLabel for="cl-desc">{m.events_description()}</Field.FieldLabel>
		<Input id="cl-desc" required bind:value={claim.description} />
	</Field.Field>
	<div class="grid gap-4 sm:grid-cols-3">
		<Field.Field>
			<Field.FieldLabel for="cl-kind">{m.economics_kind()}</Field.FieldLabel>
			<Choice
				id="cl-kind"
				items={[
					{ value: 'documented', label: m.staff_documented() },
					{ value: 'self_certified', label: m.staff_self_certified() }
				]}
				bind:value={claim.kind}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="cl-amount">{m.events_amount()} (€)</Field.FieldLabel>
			<Input
				id="cl-amount"
				type="number"
				min="0.01"
				step="0.01"
				required
				bind:value={claim.euros}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="cl-on">{m.economics_date()}</Field.FieldLabel>
			<DatePicker id="cl-on" required bind:value={claim.on} />
		</Field.Field>
	</div>
</Field.FieldGroup>
