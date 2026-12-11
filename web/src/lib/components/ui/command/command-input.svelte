<script lang="ts">
	import { Command as CommandPrimitive } from 'bits-ui';
	import SearchIcon from '@lucide/svelte/icons/search';
	import { cn } from '#lib/utils.js';

	let {
		ref = $bindable(null),
		class: className,
		value = $bindable(''),
		...restProps
	}: CommandPrimitive.InputProps = $props();
</script>

<!-- a filo del contenitore, senza bordo né fondo propri: solo la riga sotto la separa dall'elenco;
     px-3 mette la lente sulla colonna del testo delle voci (p-1 del gruppo + px-2 della voce) -->
<div data-slot="command-input-wrapper" class="flex h-10 items-center gap-2 border-b px-3">
	<SearchIcon class="size-4 shrink-0 opacity-50" />
	<CommandPrimitive.Input
		bind:value
		bind:ref
		data-slot="command-input"
		class={cn(
			'flex h-10 w-full min-w-0 bg-transparent py-3 text-base outline-hidden placeholder:text-muted-foreground disabled:cursor-not-allowed disabled:opacity-50 lg:text-sm',
			className
		)}
		{...restProps}
	/>
</div>
