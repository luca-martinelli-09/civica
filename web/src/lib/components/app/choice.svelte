<script lang="ts" module>
	export type ChoiceItem = {
		value: string;
		label: string;
		disabled?: boolean;
		group?: string;
		/** Dettaglio mostrato e cercato da `SearchChoice`. */
		hint?: string;
		/** Parole cercate da `SearchChoice` ma non mostrate. */
		keywords?: string;
	};
</script>

<script lang="ts">
	import * as Select from '#lib/components/ui/select/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Scelta singola da un elenco con la select di shadcn, al posto della select nativa: `value` è
	 * la stringa della voce, anche vuota (la voce «nessuno»); le voci con `group` si raggruppano. */
	let {
		value = $bindable(''),
		items,
		id,
		placeholder = m.pform_choose(),
		disabled = false,
		required = false,
		name,
		size = 'default',
		class: className = 'w-full',
		onchange,
		'aria-label': ariaLabel,
		'aria-labelledby': ariaLabelledby,
		'aria-invalid': ariaInvalid
	}: {
		value?: string;
		items: ChoiceItem[];
		id?: string;
		placeholder?: string;
		disabled?: boolean;
		required?: boolean;
		name?: string;
		size?: 'sm' | 'default';
		class?: string;
		onchange?: (value: string) => void;
		'aria-label'?: string;
		'aria-labelledby'?: string;
		'aria-invalid'?: boolean | 'true' | 'false';
	} = $props();

	// la select di bits-ui intende la stringa vuota come «niente scelto»
	const NONE = '__choice_none__';
	const inner = (v: string) => (v === '' ? NONE : v);
	const outer = (v: string) => (v === NONE ? '' : v);

	const label = $derived(items.find((i) => i.value === value)?.label);
	const groups = $derived(
		items.reduce<{ name?: string; items: ChoiceItem[] }[]>((all, item) => {
			const last = all.at(-1);
			if (last && last.name === item.group) last.items.push(item);
			else all.push({ name: item.group, items: [item] });
			return all;
		}, [])
	);
</script>

<Select.Root
	type="single"
	bind:value={() => inner(value ?? ''), (v) => (value = outer(v))}
	{disabled}
	{required}
	{name}
	onValueChange={(v) => onchange?.(outer(v))}
>
	<Select.Trigger
		{id}
		{size}
		class={className}
		aria-label={ariaLabel}
		aria-labelledby={ariaLabelledby}
		aria-invalid={ariaInvalid}
		data-placeholder={label === undefined ? '' : undefined}
	>
		<span class="truncate">{label ?? placeholder}</span>
	</Select.Trigger>
	<Select.Content>
		{#each groups as g, n (n)}
			{#if g.name}
				<Select.Group>
					<Select.GroupHeading>{g.name}</Select.GroupHeading>
					{#each g.items as item (item.value)}
						<Select.Item value={inner(item.value)} label={item.label} disabled={item.disabled}>
							{item.label}
						</Select.Item>
					{/each}
				</Select.Group>
			{:else}
				{#each g.items as item (item.value)}
					<Select.Item value={inner(item.value)} label={item.label} disabled={item.disabled}>
						{item.label}
					</Select.Item>
				{/each}
			{/if}
		{/each}
	</Select.Content>
</Select.Root>
