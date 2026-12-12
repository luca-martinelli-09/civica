<script lang="ts" generics="T">
	import { tick, type Snippet } from 'svelte';
	import GripVerticalIcon from '@lucide/svelte/icons/grip-vertical';
	import { m } from '#lib/paraglide/messages.js';
	import { dropIndex, moveItem } from '#lib/reorder.js';
	import { cn } from '#lib/utils.js';

	/**
	 * Un elenco da riordinare, uguale ovunque: si trascina la maniglia (mouse o dito, con gli
	 * eventi del puntatore) oppure, con la maniglia a fuoco, si sposta con freccia su e giù; la
	 * nuova posizione si annuncia a chi usa un lettore di schermo. Le righe si riconoscono per
	 * identità (oggetti dello stato, o stringhe diverse fra loro).
	 */
	let {
		items = $bindable(),
		name,
		row,
		onreorder,
		class: className
	}: {
		items: T[];
		/** Il nome della riga, per la maniglia e l'annuncio. */
		name: (item: T) => string;
		/** Il contenuto della riga, a destra della maniglia. */
		row: Snippet<[T, number]>;
		/** Dopo ogni spostamento, con l'elenco nuovo. */
		onreorder?: (items: T[]) => void;
		class?: string;
	} = $props();

	const hint = $props.id();
	let list = $state<HTMLOListElement>();
	// raw: la riga resta lo stesso oggetto dell'elenco, senza un proxy nuovo
	let dragging = $state.raw<T | null>(null);
	let moved = false;
	let announcement = $state('');

	function place(from: number, to: number) {
		if (to < 0 || to >= items.length || to === from) return false;
		items = moveItem(items, from, to);
		return true;
	}
	function announce(item: T) {
		const i = items.indexOf(item);
		announcement = m.sortable_moved({ name: name(item), position: i + 1, total: items.length });
	}

	function down(event: PointerEvent, item: T) {
		if (event.button !== 0) return;
		// niente selezione del testo né scorrimento mentre si trascina
		event.preventDefault();
		dragging = item;
		moved = false;
	}
	function drag(event: PointerEvent) {
		if (dragging === null || !list) return;
		const mids = [...list.children].map((li) => {
			const r = li.getBoundingClientRect();
			return (r.top + r.bottom) / 2;
		});
		const from = items.indexOf(dragging);
		if (place(from, dropIndex(mids, from, event.clientY))) moved = true;
	}
	function drop() {
		if (dragging === null) return;
		if (moved) {
			announce(dragging);
			onreorder?.(items);
		}
		dragging = null;
	}

	async function keydown(event: KeyboardEvent, item: T) {
		const by = event.key === 'ArrowUp' ? -1 : event.key === 'ArrowDown' ? 1 : 0;
		if (!by) return;
		event.preventDefault();
		const from = items.indexOf(item);
		if (!place(from, from + by)) return;
		onreorder?.(items);
		announce(item);
		// la riga si è spostata nel DOM: il fuoco torna sulla sua maniglia
		await tick();
		list?.children[from + by]?.querySelector<HTMLElement>('[data-handle]')?.focus();
	}
</script>

<!-- shortcut: niente scorrimento automatico vicino ai bordi mentre si trascina; servirà con elenchi più alti dello schermo -->
<svelte:window onpointermove={drag} onpointerup={drop} onpointercancel={drop} />

<ol
	bind:this={list}
	class={cn('flex flex-col gap-1', dragging !== null && 'select-none', className)}
>
	{#each items as item, i (item)}
		<li
			class={cn(
				'flex items-center gap-2 rounded-md',
				dragging === item && 'bg-muted shadow-sm ring-1 ring-border'
			)}
		>
			<button
				type="button"
				data-handle
				class="flex size-8 shrink-0 cursor-grab touch-none items-center justify-center rounded-md text-muted-foreground outline-none hover:bg-muted hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50 active:cursor-grabbing disabled:pointer-events-none disabled:opacity-50"
				aria-label={m.sortable_handle({ name: name(item) })}
				aria-describedby={hint}
				onpointerdown={(e) => down(e, item)}
				onkeydown={(e) => keydown(e, item)}
			>
				<GripVerticalIcon class="size-4" />
			</button>
			{@render row(item, i)}
		</li>
	{/each}
</ol>
<p id={hint} class="sr-only">{m.sortable_hint()}</p>
<p class="sr-only" aria-live="polite">{announcement}</p>
