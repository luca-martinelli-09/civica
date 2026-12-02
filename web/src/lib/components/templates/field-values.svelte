<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';

	/** I campi del modello da scrivere quando si emette il documento. */
	let {
		fields,
		values = $bindable({})
	}: { fields: Schemas['TemplateField'][]; values: Record<string, string> } = $props();
</script>

{#each fields as f (f.key)}
	<Field.Field>
		<Field.FieldLabel for="fv-{f.key}">{f.label}</Field.FieldLabel>
		{#if f.kind === 'long_text'}
			<Textarea id="fv-{f.key}" rows={3} required={f.required} bind:value={values[f.key]} />
		{:else}
			<Input
				id="fv-{f.key}"
				type={f.kind === 'date' ? 'date' : f.kind === 'number' ? 'number' : 'text'}
				step={f.kind === 'number' ? 'any' : undefined}
				required={f.required}
				bind:value={values[f.key]}
			/>
		{/if}
	</Field.Field>
{/each}
