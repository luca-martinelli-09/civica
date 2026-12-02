<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import { days, iso } from './calendar.js';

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

	const SHOWN = 3;
	const today = iso(new Date());
	const byDay = $derived.by(() => {
		const groups: Record<string, Schemas['OccurrenceRow'][]> = {};
		for (const o of occurrences) (groups[iso(new Date(o.starts_at))] ??= []).push(o);
		return groups;
	});
	const list = $derived(days(from, to));
	const time = (s: string) =>
		new Date(s).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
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
	<div class="grid grid-cols-7 overflow-hidden rounded-md border bg-card">
		{#each list.slice(0, 7) as d (iso(d))}
			<div
				class="border-b px-2 py-1 text-xs font-medium text-muted-foreground first-letter:uppercase"
			>
				{weekday(d, 'short')}
			</div>
		{/each}
		{#each list as d, i (iso(d))}
			{@const key = iso(d)}
			{@const items = byDay[key] ?? []}
			<div
				class={cn(
					'flex min-h-16 min-w-0 flex-col gap-0.5 p-1 sm:min-h-28',
					i % 7 !== 6 && 'border-r',
					i < list.length - 7 && 'border-b',
					d.getMonth() !== month && 'bg-muted/40 text-muted-foreground'
				)}
			>
				<button
					type="button"
					class={cn(
						'flex size-7 items-center justify-center self-start rounded-full text-xs tabular-nums hover:bg-muted',
						key === today && 'bg-primary text-primary-foreground hover:bg-primary/90'
					)}
					aria-label={d.toLocaleDateString(getLocale(), { dateStyle: 'full' })}
					onclick={() => onday(key)}
				>
					{d.getDate()}
				</button>
				{#if items.length}
					<button
						type="button"
						class="self-start rounded px-1 text-xs font-medium sm:hidden"
						onclick={() => onday(key)}
					>
						{items.length}
					</button>
					<div class="hidden min-w-0 flex-col sm:flex">
						{#each items.slice(0, SHOWN) as o (o.id)}{@render entry(o)}{/each}
						{#if items.length > SHOWN}
							<button
								type="button"
								class="self-start px-1 text-xs text-muted-foreground hover:underline"
								onclick={() => onday(key)}
							>
								{m.register_more({ count: items.length - SHOWN })}
							</button>
						{/if}
					</div>
				{/if}
			</div>
		{/each}
	</div>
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
