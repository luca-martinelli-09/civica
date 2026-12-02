<script lang="ts">
	import Combobox from './combobox.svelte';
	import type { ChoiceItem } from './choice.svelte';

	/** Come `Choice`, per gli elenchi lunghi (paesi, aventi diritto al voto…): si sceglie
	 * scrivendo. `value` è la stringa della voce, vuota se non c'è scelta. */
	let {
		value = $bindable(''),
		items,
		id,
		placeholder,
		disabled = false,
		clearable = true,
		class: className,
		onchange,
		'aria-label': ariaLabel,
		'aria-invalid': ariaInvalid
	}: {
		value?: string;
		items: ChoiceItem[];
		id?: string;
		placeholder?: string;
		disabled?: boolean;
		clearable?: boolean;
		class?: string;
		onchange?: (value: string) => void;
		'aria-label'?: string;
		'aria-invalid'?: boolean | 'true' | 'false';
	} = $props();

	const options = $derived(items.filter((i) => i.value !== ''));
</script>

<Combobox
	{id}
	{placeholder}
	{disabled}
	{clearable}
	class={className}
	aria-label={ariaLabel}
	aria-invalid={ariaInvalid}
	items={options}
	bind:value={
		() => options.find((i) => i.value === value) ?? null,
		(item) => {
			value = item?.value ?? '';
			onchange?.(value);
		}
	}
/>
