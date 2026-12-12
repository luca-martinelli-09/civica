<script lang="ts">
	import * as Field from '#lib/components/ui/field/index.js';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** «Quante persone», fra il minimo e il massimo dello spazio. */
	let {
		id,
		min = 1,
		max = null,
		party = $bindable(1)
	}: { id: string; min?: number; max?: number | null; party: number } = $props();
</script>

<Field.Field>
	<Field.FieldLabel for={id}>{m.booking_party_ask()}</Field.FieldLabel>
	<NumberField
		{id}
		required
		{min}
		{max}
		class="h-11 w-36"
		decrementLabel={m.booking_party_less()}
		incrementLabel={m.booking_party_more()}
		bind:value={party}
	/>
	{#if max != null && max > min}
		<Field.FieldDescription>{m.booking_party_limits({ min, max })}</Field.FieldDescription>
	{/if}
</Field.Field>
