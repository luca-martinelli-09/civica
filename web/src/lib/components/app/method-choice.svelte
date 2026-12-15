<script lang="ts">
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { officeMethods, payMethodCodes } from '#lib/booking.js';
	import { m } from '#lib/paraglide/messages.js';

	/** I metodi di pagamento di un'attività o di uno spazio: gli stessi dell'entità (lista vuota) o
	 * solo alcuni. Togliendo l'ultimo si torna a quelli dell'entità. */
	let {
		id,
		value = $bindable([]),
		class: className
	}: { id: string; value?: string[]; class?: string } = $props();
</script>

<Field.FieldSet class={className}>
	<Field.FieldLegend variant="label">{m.pm_title()}</Field.FieldLegend>
	<SwitchField
		{id}
		label={m.pm_inherit()}
		description={m.pm_inherit_hint()}
		bind:checked={() => value.length === 0, (on) => (value = on ? [] : [...payMethodCodes])}
	/>
	{#if value.length}
		<div class="flex flex-wrap gap-x-6">
			{#each payMethodCodes as x (x)}
				<label class="flex min-h-11 items-center gap-2 text-sm">
					<Checkbox
						checked={value.includes(x)}
						onCheckedChange={(on) => (value = on ? [...value, x] : value.filter((y) => y !== x))}
					/>
					{officeMethods[x]()}
				</label>
			{/each}
		</div>
		<Field.FieldDescription>{m.pm_choice_hint()}</Field.FieldDescription>
	{/if}
</Field.FieldSet>
