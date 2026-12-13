<script lang="ts" generics="T">
	import type { Snippet } from 'svelte';
	import { days, iso } from '#lib/calendar.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';

	/**
	 * Il mese come griglia di giorni, da lunedì: ogni giorno mostra le prime voci (`entry`) e porta
	 * alla vista del giorno; sul telefono il giorno mostra solo quante sono. Del registro e delle
	 * prenotazioni.
	 */
	let {
		from,
		to,
		month,
		items,
		at,
		key,
		entry,
		onday,
		mark,
		shown = 3
	}: {
		from: Date;
		to: Date;
		/** Il mese mostrato: gli altri giorni della griglia sono attenuati. */
		month: number;
		items: T[];
		/** L'inizio della voce, che ne decide il giorno. */
		at: (item: T) => string;
		key: (item: T) => string;
		entry: Snippet<[T]>;
		onday: (day: string) => void;
		/** Il giorno d'arrivo di un trascinamento (`data-day`), col testo e se lì non va. */
		mark?: (day: string) => { label: string; bad: boolean } | null;
		shown?: number;
	} = $props();

	const today = iso(new Date());
	const byDay = $derived.by(() => {
		const groups: Record<string, T[]> = {};
		for (const o of items) (groups[iso(new Date(at(o)))] ??= []).push(o);
		return groups;
	});
	const list = $derived(days(from, to));
	const weekday = (d: Date) => d.toLocaleDateString(getLocale(), { weekday: 'short' });
</script>

<div class="grid grid-cols-7 overflow-hidden rounded-md border bg-card">
	{#each list.slice(0, 7) as d (iso(d))}
		<div
			class="border-b px-2 py-1 text-xs font-medium text-muted-foreground first-letter:uppercase"
		>
			{weekday(d)}
		</div>
	{/each}
	{#each list as d, i (iso(d))}
		{@const day = iso(d)}
		{@const dayItems = byDay[day] ?? []}
		{@const t = mark?.(day)}
		<div
			class={cn(
				'flex min-h-16 min-w-0 flex-col gap-0.5 p-1 sm:min-h-28',
				i % 7 !== 6 && 'border-r',
				i < list.length - 7 && 'border-b',
				d.getMonth() !== month && 'bg-muted/40 text-muted-foreground',
				t && 'outline-2 -outline-offset-2 outline-dashed',
				t && (t.bad ? 'bg-destructive/10 outline-destructive' : 'outline-primary')
			)}
			data-day={day}
		>
			<button
				type="button"
				class={cn(
					'flex size-7 items-center justify-center self-start rounded-full text-xs tabular-nums hover:bg-muted',
					day === today && 'bg-primary text-primary-foreground hover:bg-primary/90'
				)}
				aria-label={d.toLocaleDateString(getLocale(), { dateStyle: 'full' })}
				onclick={() => onday(day)}
			>
				{d.getDate()}
			</button>
			{#if t}
				<span class={cn('text-xs font-medium', t.bad ? 'text-destructive' : 'text-primary')}>
					{t.label}
				</span>
			{/if}
			{#if dayItems.length}
				<button
					type="button"
					class="self-start rounded px-1 text-xs font-medium sm:hidden"
					onclick={() => onday(day)}
				>
					{dayItems.length}
				</button>
				<div class="hidden min-w-0 flex-col sm:flex">
					{#each dayItems.slice(0, shown) as o (key(o))}{@render entry(o)}{/each}
					{#if dayItems.length > shown}
						<button
							type="button"
							class="self-start px-1 text-xs text-muted-foreground hover:underline"
							onclick={() => onday(day)}
						>
							{m.register_more({ count: dayItems.length - shown })}
						</button>
					{/if}
				</div>
			{/if}
		</div>
	{/each}
</div>
