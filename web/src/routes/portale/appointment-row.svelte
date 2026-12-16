<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import Chip from '#lib/components/app/chip.svelte';
	import { time } from '#lib/format.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Appointment } from './appointments.js';
	import { dot } from './people.js';

	/** Un impegno in elenco: il giorno a sinistra, cosa, chi e l'orario, il tipo a destra. */
	let { a, family }: { a: Appointment; family: { id: string; first_name: string }[] } = $props();

	const start = $derived(new Date(a.starts_at));
	const month = $derived(
		start.toLocaleDateString(getLocale(), { month: 'short' }).replace('.', '')
	);
	const who = $derived(family.find((p) => p.id === a.person_id));
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() (nav.ts o chi chiama) -->
<a
	href={a.href}
	class="flex items-center gap-3 rounded-lg py-2.5 outline-none hover:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring md:-mx-2 md:px-2"
>
	<span
		class="flex w-12 shrink-0 flex-col items-center rounded-lg bg-primary/8 py-1 text-primary"
		aria-hidden="true"
	>
		<span class="text-[0.6875rem] leading-tight font-semibold uppercase">{month}</span>
		<span class="font-display text-xl leading-tight">{start.getDate()}</span>
	</span>
	<span class="flex min-w-0 flex-1 flex-col">
		<span class="truncate font-medium">{a.title}</span>
		<!-- se accanto al tipo non c'è spazio, l'orario va a capo -->
		<span class="flex min-w-0 flex-wrap items-center gap-x-1.5 text-sm text-muted-foreground">
			{#if who && family.length > 1}
				<span class="flex max-w-full items-center gap-1.5">
					<span
						class="size-2 shrink-0 rounded-full"
						style="background-color: {dot(family, who.id)}"
						aria-hidden="true"
					></span>
					<span class="truncate">{who.first_name} ·</span>
				</span>
			{/if}
			<span class="sr-only">{start.toLocaleDateString(getLocale(), { dateStyle: 'full' })},</span>
			<span class="whitespace-nowrap tabular-nums">{time(a.starts_at)}–{time(a.ends_at)}</span>
		</span>
	</span>
	<Chip tone={a.kind === 'lesson' ? 'accent' : 'muted'} class="shrink-0">
		{a.kind === 'lesson' ? m.portal_kind_lesson() : m.portal_kind_booking()}
	</Chip>
	<ChevronRightIcon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
</a>
<!-- eslint-enable svelte/no-navigation-without-resolve -->
