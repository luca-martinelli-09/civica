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
		warning: 'border-warning/30 bg-warning/10 text-warning-foreground',
		danger: 'border-destructive/30 bg-destructive/8 text-destructive',
		success: 'border-success/30 bg-success/10 text-success-foreground'
	};
</script>

<span
	class={cn(
		'inline-flex shrink-0 items-center gap-1 rounded-md border px-1.5 py-0.5 text-xs font-medium whitespace-nowrap [&>svg]:size-3',
		tones[tone],
		className
	)}
>
	{@render children()}
</span>
