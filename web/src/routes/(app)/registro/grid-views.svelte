<script lang="ts">
	import { resolve } from '$app/paths';
	import MonthGrid from '#lib/components/app/month-grid.svelte';
	import type { Schemas } from '#lib/api.js';
	import { time } from '#lib/format.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { cn } from '#lib/utils.js';
	import { days, iso } from '#lib/calendar.js';

	/**
	 * Mese e settimana come griglia di giorni. Nel mese ogni giorno mostra le prime lezioni e
	 * porta alla vista del giorno; sul telefono il mese mostra solo quante sono.
	 */
	let {
		view,
		from,
		to,
		month,
		occurrences,
		onday
	}: {
		view: 'mese' | 'settimana';
		from: Date;
		to: Date;
		/** Il mese mostrato: gli altri giorni della griglia sono attenuati. */
		month: number;
		occurrences: Schemas['OccurrenceRow'][];
		onday: (day: string) => void;
	} = $props();

	const today = iso(new Date());
	const byDay = $derived.by(() => {
		const groups: Record<string, Schemas['OccurrenceRow'][]> = {};
		for (const o of occurrences) (groups[iso(new Date(o.starts_at))] ??= []).push(o);
		return groups;
	});
	const list = $derived(days(from, to));
	const weekday = (d: Date, style: 'short' | 'long') =>
		d.toLocaleDateString(getLocale(), { weekday: style });
	const label = (o: Schemas['OccurrenceRow']) =>
		[o.offer_name, o.pupil_name].filter(Boolean).join(' · ');
</script>

{#snippet entry(o: Schemas['OccurrenceRow'])}
	<a
		href={resolve('/(app)/registro/[id]', { id: o.id })}
		title={label(o)}
		class={cn(
			'flex items-baseline gap-1.5 rounded px-1 py-0.5 text-xs hover:bg-muted',
			o.state ? 'text-muted-foreground' : 'font-medium',
			!o.active && 'line-through opacity-60'
		)}
	>
		<span class="shrink-0 tabular-nums">{time(o.starts_at)}</span>
		<span class="truncate">{label(o)}</span>
	</a>
{/snippet}

{#if view === 'mese'}
	<MonthGrid
		{from}
		{to}
		{month}
		items={occurrences}
		at={(o) => o.starts_at}
		key={(o) => o.id}
		{entry}
		{onday}
	/>
{:else}
	<div
		class="grid gap-3 lg:grid-cols-7 lg:gap-0 lg:overflow-hidden lg:rounded-md lg:border lg:bg-card"
	>
		{#each list as d, i (iso(d))}
			{@const key = iso(d)}
			{@const items = byDay[key] ?? []}
			<section
				class={cn(
					'flex min-w-0 flex-col rounded-md border bg-card lg:min-h-80 lg:rounded-none lg:border-0',
					i < 6 && 'lg:border-r',
					items.length === 0 && 'max-lg:hidden'
				)}
			>
				<button
					type="button"
					class={cn(
						'flex items-baseline gap-1.5 border-b px-2 py-1.5 text-left text-sm hover:bg-muted/50',
						key === today && 'text-primary'
					)}
					onclick={() => onday(key)}
				>
					<span class="font-medium first-letter:uppercase">{weekday(d, 'short')}</span>
					<span class="tabular-nums">{d.getDate()}</span>
				</button>
				<div class="flex flex-col gap-0.5 p-1">
					{#each items as o (o.id)}{@render entry(o)}{/each}
				</div>
			</section>
		{/each}
	</div>
{/if}
