<script lang="ts">
	import BanIcon from '@lucide/svelte/icons/ban';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import CircleDashedIcon from '@lucide/svelte/icons/circle-dashed';
	import ClockIcon from '@lucide/svelte/icons/clock';
	import type { Schemas } from '#lib/api.js';
	import { dayOf, kindOf, toneOf, type AttendanceState } from '#lib/attendance.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { time, weekdayDate } from '#lib/format.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import { days, iso, range } from '../../registro/calendar.js';

	type Lesson = Schemas['EnrollmentLesson'];

	/**
	 * Le lezioni dell'iscrizione in un mese: ogni lezione è un pulsante col colore e la sigla della
	 * presenza (o un'icona se è da segnare, in programma o non svolta), che apre la lezione.
	 */
	let {
		lessons,
		states,
		sigle,
		month,
		now,
		onmonth,
		onpick
	}: {
		lessons: Lesson[];
		states: AttendanceState[];
		sigle: Record<string, string>;
		/** Un giorno del mese mostrato. */
		month: Date;
		now: Date;
		onmonth: (step: number) => void;
		onpick: (lesson: Lesson) => void;
	} = $props();

	const tones = {
		success: 'border-emerald-700/30 bg-emerald-600/15 text-emerald-800 dark:text-emerald-300',
		danger: 'border-destructive/30 bg-destructive/10 text-destructive',
		warning: 'border-amber-600/30 bg-amber-500/15 text-amber-800 dark:text-amber-300'
	};
	const period = $derived(range('mese', month));
	const list = $derived(days(period.from, period.to));
	const today = iso(new Date());
	const byDay = $derived.by(() => {
		const groups: Record<string, Lesson[]> = {};
		for (const l of lessons) (groups[dayOf(l.starts_at)] ??= []).push(l);
		return groups;
	});
	const stateOf = (l: Lesson) => states.find((s) => s.code === l.status);
	const title = $derived(month.toLocaleDateString(getLocale(), { month: 'long', year: 'numeric' }));

	/** Il testo della lezione per i lettori di schermo e il suggerimento. */
	function describe(l: Lesson): string {
		const kind = kindOf(l, now);
		const what =
			kind === 'marked'
				? (stateOf(l)?.label ?? l.status ?? '')
				: kind === 'unmarked'
					? m.att_unmarked()
					: kind === 'planned'
						? m.att_planned()
						: (l.state_label ?? m.att_cancelled());
		return `${weekdayDate(l.starts_at)} ${time(l.starts_at)}: ${what}`;
	}
</script>

<div class="flex flex-col gap-3">
	<div class="flex items-center gap-1">
		<Button
			variant="outline"
			size="icon"
			aria-label={m.att_previous_month()}
			onclick={() => onmonth(-1)}
		>
			<ChevronLeftIcon />
		</Button>
		<span class="min-w-40 text-center font-medium first-letter:uppercase">{title}</span>
		<Button
			variant="outline"
			size="icon"
			aria-label={m.att_next_month()}
			onclick={() => onmonth(1)}
		>
			<ChevronRightIcon />
		</Button>
	</div>

	<div class="grid grid-cols-7 overflow-hidden rounded-md border bg-card">
		{#each list.slice(0, 7) as d (iso(d))}
			<div
				class="border-b px-1 py-1 text-xs font-medium text-muted-foreground first-letter:uppercase sm:px-2"
			>
				{d.toLocaleDateString(getLocale(), { weekday: 'short' })}
			</div>
		{/each}
		{#each list as d, i (iso(d))}
			{@const key = iso(d)}
			<div
				class={cn(
					'flex min-h-16 min-w-0 flex-col gap-1 p-1 sm:min-h-24',
					i % 7 !== 6 && 'border-r',
					i < list.length - 7 && 'border-b',
					d.getMonth() !== month.getMonth() && 'bg-muted/40 text-muted-foreground'
				)}
			>
				<span
					class={cn(
						'flex size-6 items-center justify-center rounded-full text-xs tabular-nums',
						key === today && 'bg-primary text-primary-foreground'
					)}
				>
					{d.getDate()}
				</span>
				{#each byDay[key] ?? [] as l (l.id)}
					{@const kind = kindOf(l, now)}
					<button
						type="button"
						title={describe(l)}
						aria-label={describe(l)}
						onclick={() => onpick(l)}
						class={cn(
							'flex min-h-7 min-w-0 items-center justify-center gap-1 rounded border px-1 text-xs font-semibold focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none sm:justify-start',
							kind === 'marked' && tones[toneOf(stateOf(l))],
							kind === 'unmarked' && 'border-dashed border-foreground/40 bg-background',
							kind === 'planned' && 'border-border bg-muted text-muted-foreground',
							kind === 'cancelled' && 'border-border text-muted-foreground line-through'
						)}
					>
						{#if kind === 'marked'}
							<span>{sigle[l.status ?? ''] ?? '•'}</span>
						{:else if kind === 'unmarked'}
							<CircleDashedIcon class="size-3.5 shrink-0" aria-hidden="true" />
						{:else if kind === 'planned'}
							<ClockIcon class="size-3.5 shrink-0" aria-hidden="true" />
						{:else}
							<BanIcon class="size-3.5 shrink-0" aria-hidden="true" />
						{/if}
						<span class="hidden truncate font-normal tabular-nums sm:inline"
							>{time(l.starts_at)}</span
						>
					</button>
				{/each}
			</div>
		{/each}
	</div>

	<section aria-label={m.att_legend()} class="flex flex-wrap gap-x-4 gap-y-2 text-xs">
		{#each states as s (s.code)}
			<span class="flex items-center gap-1.5">
				<span
					class={cn(
						'flex h-6 min-w-6 items-center justify-center rounded border px-1 font-semibold',
						tones[toneOf(s)]
					)}
					aria-hidden="true">{sigle[s.code]}</span
				>
				{s.label}
			</span>
		{/each}
		<span class="flex items-center gap-1.5">
			<span
				class="flex size-6 items-center justify-center rounded border border-dashed border-foreground/40"
				aria-hidden="true"><CircleDashedIcon class="size-3.5" /></span
			>
			{m.att_unmarked()}
		</span>
		<span class="flex items-center gap-1.5">
			<span
				class="flex size-6 items-center justify-center rounded border bg-muted text-muted-foreground"
				aria-hidden="true"><ClockIcon class="size-3.5" /></span
			>
			{m.att_planned()}
		</span>
		<span class="flex items-center gap-1.5">
			<span
				class="flex size-6 items-center justify-center rounded border text-muted-foreground"
				aria-hidden="true"><BanIcon class="size-3.5" /></span
			>
			{m.att_cancelled()}
		</span>
	</section>
</div>
