<script lang="ts">
	import type { Snippet } from 'svelte';
	import { cn } from '#lib/utils.js';

	/** Etichetta piccola e tinta, come i tag nelle righe dell'elenco e sotto il titolo della scheda. */
	let {
		tone = 'accent',
		children,
		class: className
	}: {
		tone?: 'accent' | 'muted' | 'warning' | 'danger' | 'success';
		children: Snippet;
		class?: string;
	} = $props();

	const tones = {
		accent: 'border-primary/25 bg-primary/8 text-primary',
		muted: 'border-border bg-muted text-muted-foreground',
		warning: 'border-amber-600/30 bg-amber-500/10 text-amber-800 dark:text-amber-300',
		danger: 'border-destructive/30 bg-destructive/8 text-destructive',
		success: 'border-emerald-700/30 bg-emerald-600/10 text-emerald-800 dark:text-emerald-300'
	};
</script>

<span
	class={cn(
		'inline-flex items-center gap-1 rounded-md border px-1.5 py-0.5 text-xs font-medium [&>svg]:size-3',
		tones[tone],
		className
	)}
>
	{@render children()}
</span>
