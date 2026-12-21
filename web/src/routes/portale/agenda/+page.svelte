<script lang="ts">
	import CalendarDaysIcon from '@lucide/svelte/icons/calendar-days';
	import ListIcon from '@lucide/svelte/icons/list';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { bookingOpen } from '#lib/booking.js';
	import { iso } from '#lib/calendar.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FamilySwitch from '../family-switch.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { cn } from '#lib/utils.js';
	import AppointmentRow from '../appointment-row.svelte';
	import { appointments } from '../appointments.js';
	import BookingCard from '../booking-card.svelte';
	import EnrollmentCard from '../enrollment-card.svelte';
	import { shown } from '../family.svelte.js';
	import FoldSection from '../fold-section.svelte';
	import { dot } from '../people.js';
	import { dues } from '../rate.js';
	import MonthCalendar from './month-calendar.svelte';
	import type { PageProps } from './$types';

	/**
	 * Le mie attività: iscrizioni, prenotazioni e lezioni della famiglia. «Calendario» mostra il mese
	 * con un puntino per persona e, accanto, gli appuntamenti del giorno scelto o i prossimi;
	 * «Elenco» le card delle iscrizioni e delle prenotazioni, con le concluse chiuse in fondo.
	 */
	let { data }: PageProps = $props();

	const list = $derived(page.url.searchParams.get('vista') === 'elenco');
	const month = $derived(new Date(data.month));
	const ids = $derived(new Set(shown(data.family).map((p) => p.id)));
	const many = $derived(ids.size > 1);
	const mine = $derived(data.people.filter((d) => ids.has(d.person.id)));
	const now = Date.now();

	// il calendario: lezioni del mese e prenotazioni aperte, della persona scelta o di tutti
	const items = $derived(
		appointments(
			data.register.filter((l) => ids.has(l.person_id)),
			data.bookings.filter((b) => ids.has(b.person_id)),
			mine
		)
	);
	let picked = $state('');
	const inMonth = (a: { starts_at: string }) => {
		const d = new Date(a.starts_at);
		return d.getFullYear() === month.getFullYear() && d.getMonth() === month.getMonth();
	};
	const shownItems = $derived(
		picked
			? items.filter((a) => iso(new Date(a.starts_at)) === picked)
			: items.filter((a) => inMonth(a) && Date.parse(a.ends_at) > now).slice(0, 8)
	);
	const dayTitle = $derived(
		picked
			? new Date(`${picked}T12:00:00`).toLocaleDateString(getLocale(), {
					weekday: 'long',
					day: 'numeric',
					month: 'long'
				})
			: m.portal_next_appointments()
	);
	const go = (q: Record<string, string>) => {
		const s = new URLSearchParams(page.url.search); // eslint-disable-line svelte/prefer-svelte-reactivity
		for (const [k, v] of Object.entries(q)) {
			if (v) s.set(k, v);
			else s.delete(k);
		}
		const str = s.toString();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve()
		return goto(`${resolve('/portale/agenda')}${str ? `?${str}` : ''}`, {
			replace: true,
			reset: false
		});
	};
	const shiftMonth = (step: number) => {
		const d = new Date(month.getFullYear(), month.getMonth() + step, 1);
		picked = '';
		go({ mese: `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}` });
	};

	// l'elenco: le iscrizioni e le prenotazioni come nelle pagine di prima
	const ENDED = ['withdrawn', 'transferred', 'rejected', 'completed'];
	const all = $derived(mine.flatMap((d) => d.enrollments.map((e) => ({ e, d }))));
	const current = $derived(all.filter((x) => !ENDED.includes(x.e.status)));
	const ended = $derived(all.filter((x) => ENDED.includes(x.e.status)));
	const open = $derived(dues(mine));
	const left = (x: (typeof all)[number]) =>
		open.filter((i) => i.person.id === x.d.person.id && i.offer_id === x.e.offer_id);
	const charged = (x: (typeof all)[number]) => x.d.charges.some((c) => c.offer_id === x.e.offer_id);
	const bookings = $derived(data.bookings.filter((b) => ids.has(b.person_id)));
	const over = (b: (typeof bookings)[number]) => Date.parse(b.ends_at) <= now;
	const upcoming = $derived(
		bookings
			.filter((b) => bookingOpen(b.status) && !over(b))
			.sort((a, b) => a.starts_at.localeCompare(b.starts_at))
	);
	const recent = (l: typeof bookings) =>
		[...l].sort((a, b) => b.starts_at.localeCompare(a.starts_at));
	const past = $derived(
		recent(bookings.filter((b) => !['cancelled', 'rejected'].includes(b.status) && over(b)))
	);
	const closed = $derived(
		recent(bookings.filter((b) => ['cancelled', 'rejected'].includes(b.status)))
	);
	const GRID = 'grid gap-3 sm:grid-cols-2 lg:grid-cols-3';
	const tab =
		'flex min-h-10 flex-1 items-center justify-center gap-2 rounded-md px-4 text-sm font-medium outline-none focus-visible:ring-[3px] focus-visible:ring-ring sm:flex-none';
</script>

<svelte:head><title>{m.portal_nav_mine()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_nav_mine()} description={m.portal_mine_description()}>
	{#snippet toolbar()}<FamilySwitch family={data.family} />{/snippet}
	<Button href={resolve('/portale/attivita')}>
		<PlusIcon data-icon="inline-start" />
		{m.portal_mine_add()}
	</Button>
</PageHeader>

<nav
	aria-label={m.portal_mine_views()}
	class="flex self-start rounded-lg bg-card p-1 ring-1 ring-foreground/10 max-sm:self-stretch"
>
	<a
		href={resolve('/portale/agenda')}
		aria-current={!list ? 'page' : undefined}
		class={cn(tab, !list ? 'bg-primary text-primary-foreground' : 'hover:bg-muted')}
	>
		<CalendarDaysIcon class="size-4" aria-hidden="true" />
		{m.portal_nav_calendar()}
	</a>
	<!-- eslint-disable svelte/no-navigation-without-resolve -- da resolve(), più la vista -->
	<a
		href={`${resolve('/portale/agenda')}?vista=elenco`}
		aria-current={list ? 'page' : undefined}
		class={cn(tab, list ? 'bg-primary text-primary-foreground' : 'hover:bg-muted')}
	>
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
		<ListIcon class="size-4" aria-hidden="true" />
		{m.portal_mine_list()}
	</a>
</nav>

{#if !list}
	<div class="grid items-start gap-5 lg:grid-cols-[minmax(0,1fr)_22rem]">
		<section class="rounded-xl bg-card p-4 ring-1 ring-foreground/10 md:p-6">
			<MonthCalendar
				{month}
				{items}
				family={data.family}
				selected={picked}
				onpick={(d) => (picked = picked === d ? '' : d)}
				onmonth={shiftMonth}
			/>
		</section>
		<div class="flex flex-col gap-5">
			<PageSection title={dayTitle} class="[&_h2]:first-letter:uppercase">
				{#snippet action()}
					{#if picked}
						<Button variant="ghost" size="sm" onclick={() => (picked = '')}
							>{m.portal_day_clear()}</Button
						>
					{/if}
				{/snippet}
				{#if shownItems.length === 0}
					<EmptyState title={picked ? m.portal_day_free() : m.portal_no_appointments()} />
				{:else}
					<ul class="-my-2 flex flex-col divide-y">
						{#each shownItems as a (a.id)}<li>
								<AppointmentRow {a} family={data.family} />
							</li>{/each}
					</ul>
				{/if}
			</PageSection>
			{#if data.family.length > 1}
				<section class="rounded-xl bg-card p-5 ring-1 ring-foreground/10">
					<h2 class="mb-3 type-label">{m.portal_legend()}</h2>
					<ul class="grid grid-cols-2 gap-2 text-sm">
						{#each data.family as p (p.id)}
							<li class="flex items-center gap-2">
								<span
									class="size-2.5 rounded-full"
									style="background-color: {dot(data.family, p.id)}"
									aria-hidden="true"
								></span>
								{p.first_name}
							</li>
						{/each}
					</ul>
				</section>
			{/if}
		</div>
	</div>
{:else}
	<PageSection title={m.portal_enrollments_current()} count={current.length} bare>
		{#if current.length === 0}
			<p class="rounded-xl bg-card px-5 py-3 text-sm ring-1 ring-foreground/10">
				{m.portal_no_enrollments_now()}
			</p>
		{:else}
			<ul class={GRID}>
				{#each current as x (x.e.id)}
					<li>
						<EnrollmentCard
							e={x.e}
							person={x.d.person}
							family={data.family}
							due={left(x)}
							charged={charged(x)}
							{many}
						/>
					</li>
				{/each}
			</ul>
		{/if}
	</PageSection>

	<PageSection title={m.portal_bookings_upcoming()} count={upcoming.length} bare>
		{#if upcoming.length === 0}
			<p class="rounded-xl bg-card px-5 py-3 text-sm ring-1 ring-foreground/10">
				{m.portal_bookings_none()}
			</p>
		{:else}
			<ul class={GRID}>
				{#each upcoming as b (b.id)}<li><BookingCard {b} {many} /></li>{/each}
			</ul>
		{/if}
	</PageSection>

	{#if ended.length}
		<FoldSection title={m.portal_enrollments_ended()} count={ended.length}>
			<ul class={GRID}>
				{#each ended as x (x.e.id)}
					<li>
						<EnrollmentCard
							e={x.e}
							person={x.d.person}
							family={data.family}
							due={left(x)}
							charged={charged(x)}
							{many}
						/>
					</li>
				{/each}
			</ul>
		</FoldSection>
	{/if}
	{#if past.length}
		<FoldSection title={m.portal_bookings_past()} count={past.length}>
			<ul class={GRID}>
				{#each past as b (b.id)}<li><BookingCard {b} {many} /></li>{/each}
			</ul>
		</FoldSection>
	{/if}
	{#if closed.length}
		<FoldSection title={m.portal_bookings_closed()} count={closed.length}>
			<ul class={GRID}>
				{#each closed as b (b.id)}<li><BookingCard {b} {many} /></li>{/each}
			</ul>
		</FoldSection>
	{/if}
{/if}
