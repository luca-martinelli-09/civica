<script lang="ts">
	import * as Field from '#lib/components/ui/field/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';

	/** L'interruttore dei moduli, uguale ovunque: interruttore, etichetta e spiegazione sotto. */
	let {
		id,
		label,
		description,
		checked = $bindable(false),
		disabled = false,
		onchange,
		class: className
	}: {
		id: string;
		label: string;
		description?: string;
		checked?: boolean;
		disabled?: boolean;
		onchange?: (checked: boolean) => void;
		class?: string;
	} = $props();
</script>

<Field.Field orientation="horizontal" class={className}>
	<Switch {id} bind:checked {disabled} onCheckedChange={onchange} />
	<Field.FieldContent>
		<Field.FieldLabel for={id}>{label}</Field.FieldLabel>
		{#if description}<Field.FieldDescription>{description}</Field.FieldDescription>{/if}
	</Field.FieldContent>
</Field.Field>
