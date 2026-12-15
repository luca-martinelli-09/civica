<script lang="ts">
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { days, iso, range } from '#lib/calendar.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import type { Appointment } from '../appointments.js';
	import { dot } from '../people.js';

	/**
	 * Il mese in piccolo, da lunedì: ogni giorno con un puntino per persona impegnata (il colore
	 * della persona); toccare un giorno lo sceglie, le frecce cambiano mese.
	 */
	let {
		month,
		items,
		family,
		selected,
		onpick,
		onmonth
	}: {
		month: Date;
		items: Appointment[];
		family: { id: string }[];
		selected: string;
		onpick: (day: string) => void;
		onmonth: (step: number) => void;
	} = $props();

	const today = iso(new Date());
	const span = $derived(range('mese', month));
	const list = $derived(days(span.from, span.to));
	const byDay = $derived.by(() => {
		const out: Record<string, string[]> = {};
		for (const a of items) {
			const d = iso(new Date(a.starts_at));
			const who = (out[d] ??= []);
			if (!who.includes(a.person_id)) who.push(a.person_id);
		}
		return out;
	});
	const count = (d: string) => items.filter((a) => iso(new Date(a.starts_at)) === d).length;
	const title = $derived(month.toLocaleDateString(getLocale(), { month: 'long', year: 'numeric' }));
	const weekday = (d: Date) => d.toLocaleDateString(getLocale(), { weekday: 'short' });
	const full = (d: Date) => d.toLocaleDateString(getLocale(), { dateStyle: 'full' });
</script>

<div class="flex flex-col gap-4">
	<div class="flex items-center justify-between gap-2">
		<Button
			variant="ghost"
			size="icon"
			aria-label={m.portal_month_previous()}
			onclick={() => onmonth(-1)}
		>
			<ChevronLeftIcon />
		</Button>
		<h2 class="font-display text-xl first-letter:uppercase" aria-live="polite">{title}</h2>
		<Button
			variant="ghost"
			size="icon"
			aria-label={m.portal_month_next()}
			onclick={() => onmonth(1)}
		>
			<ChevronRightIcon />
		</Button>
	</div>
	<div class="grid grid-cols-7 gap-y-1 text-center" role="grid" aria-label={title}>
		{#each list.slice(0, 7) as d (iso(d))}
			<span
				class="pb-1 text-xs font-medium text-muted-foreground first-letter:uppercase"
				role="columnheader">{weekday(d).replace('.', '')}</span
			>
		{/each}
		{#each list as d (iso(d))}
			{@const key = iso(d)}
			{@const who = byDay[key] ?? []}
			{@const out = d.getMonth() !== month.getMonth()}
			<button
				type="button"
				role="gridcell"
				aria-selected={selected === key}
				aria-label="{full(d)}{who.length ? `, ${m.portal_day_count({ count: count(key) })}` : ''}"
				class={cn(
					'mx-auto flex size-11 flex-col items-center justify-center gap-0.5 rounded-full text-sm tabular-nums outline-none hover:bg-muted focus-visible:ring-[3px] focus-visible:ring-ring',
					out && 'text-muted-foreground/60',
					key === today && 'font-bold text-primary',
					selected === key && 'bg-primary font-semibold text-primary-foreground hover:bg-primary'
				)}
				onclick={() => onpick(key)}
			>
				{d.getDate()}
				<span class="flex h-1.5 gap-0.5" aria-hidden="true">
					{#each who.slice(0, 3) as id (id)}
						<span
							class="size-1.5 rounded-full ring-1 ring-card"
							style="background-color: {dot(family, id)}"
						></span>
					{/each}
				</span>
			</button>
		{/each}
	</div>
</div>
