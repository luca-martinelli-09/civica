<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import { dayOf, spaceOf, startOf, type Hours, type Item } from '#lib/booking-calendar.js';
	import { iso } from '#lib/calendar.js';
	import { date } from '#lib/format.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import CalendarEntry from './calendar-entry.svelte';

	/**
	 * La settimana per spazio: una riga per spazio, una colonna per giorno, le prenotazioni in
	 * ordine d'orario. I giorni senza fasce d'apertura sono ombreggiati; il + apre la nuova
	 * prenotazione con spazio e giorno.
	 */
	let {
		days,
		spaces,
		items,
		hours,
		color,
		onday
	}: {
		days: Date[];
		spaces: { id: string; name: string }[];
		items: Item<Schemas['Booking']>[];
		hours: Hours[];
		color: (space: string) => string;
		onday: (day: string) => void;
	} = $props();

	const today = iso(new Date());
	const cell = (space: string, day: string) =>
		items.filter((i) => spaceOf(i) === space && dayOf(startOf(i)) === day);
	const open = (space: string, day: string) =>
		hours.some((h) => h.space_id === space && h.day === day);
	const key = (i: Item<Schemas['Booking']>) => i.booking?.id ?? `${spaceOf(i)}|${startOf(i)}`;
</script>

<div class="overflow-x-auto rounded-md border bg-card">
	<table class="w-full min-w-max table-fixed border-collapse text-sm">
		<thead>
			<tr>
				<th class="w-40 border-b px-2 py-1.5 text-left font-medium text-muted-foreground">
					{m.spaces_title()}
				</th>
				{#each days as d (iso(d))}
					<th class="w-36 border-b border-l p-0 text-left font-medium">
						<button
							type="button"
							class={cn(
								'w-full px-2 py-1.5 text-left first-letter:uppercase hover:bg-muted/50',
								iso(d) === today && 'text-primary'
							)}
							onclick={() => onday(iso(d))}
						>
							{d.toLocaleDateString(getLocale(), { weekday: 'short', day: 'numeric' })}
						</button>
					</th>
				{/each}
			</tr>
		</thead>
		<tbody>
			{#each spaces as s (s.id)}
				<tr>
					<th scope="row" class="border-b px-2 py-1.5 text-left align-top font-medium">
						<span class="flex items-center gap-1.5">
							<span
								class="size-2.5 shrink-0 rounded-full"
								style="background: {color(s.id)}"
								aria-hidden="true"
							></span>
							<span class="truncate">{s.name}</span>
						</span>
					</th>
					{#each days as d (iso(d))}
						{@const day = iso(d)}
						<td class={cn('border-b border-l p-1 align-top', !open(s.id, day) && 'bg-muted/60')}>
							<div class="flex min-h-12 flex-col gap-0.5">
								{#each cell(s.id, day) as i (key(i))}
									<CalendarEntry item={i} color={color(s.id)} />
								{/each}
								<!-- eslint-disable svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
								<a
									href={`${resolve('/(app)/prenotazioni/nuova')}?spazio=${s.id}&giorno=${day}`}
									class="flex items-center justify-center self-start rounded p-1 text-muted-foreground hover:bg-muted hover:text-foreground"
									aria-label={m.bookings_cal_new_on({ space: s.name, day: date(day) })}
									title={m.bookings_new()}
								>
									<PlusIcon class="size-3.5" />
								</a>
								<!-- eslint-enable svelte/no-navigation-without-resolve -->
							</div>
						</td>
					{/each}
				</tr>
			{/each}
		</tbody>
	</table>
</div>
