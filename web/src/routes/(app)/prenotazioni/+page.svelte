<script lang="ts">
	import ExportLink from '#lib/components/app/export-link.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import BookingManage from './booking-manage.svelte';
	import DeskBooking from './desk-booking.svelte';
	import { bookingStatus, spaceKinds } from '#lib/booking.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Sheet from '#lib/components/ui/sheet/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { answersText } from '#lib/participation.js';
	import type { PageProps } from './$types';

	/** Tutte le prenotazioni di spazi ed eventi in un periodo, coi filtri; quelle nuove allo sportello. */
	let { data }: PageProps = $props();

	const formOf = (id: string) => data.spaces.find((s) => s.id === id)?.form;
	const time = (iso: string) =>
		new Date(iso).toLocaleTimeString(getLocale(), { hour: '2-digit', minute: '2-digit' });
	const dayOf = (iso: string) =>
		new Date(iso).toLocaleDateString(getLocale(), {
			weekday: 'long',
			day: 'numeric',
			month: 'long'
		});

	// il periodo va nell'indirizzo (si ricarica), gli altri filtri restano nella pagina
	function period(from: string, to: string) {
		const url = resolve('/(app)/prenotazioni');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${url}?${new URLSearchParams({ dal: from, al: to < from ? from : to })}`);
	}
	let show = $state('active');
	let where = $state('');
	let kind = $state('');
	let tag = $state('');
	const CLOSED = ['cancelled', 'rejected'];
	const kinds = $derived([...new Set(data.bookings.map((b) => b.space_kind))]);
	const listed = $derived(
		data.bookings.filter(
			(b) =>
				(!where || b.space_id === where) &&
				(!kind || b.space_kind === kind) &&
				(!tag.trim() ||
					[...b.tags, ...b.space_tags].some((t) => t.includes(tag.trim().toLowerCase()))) &&
				(show === 'all' ||
					(show === 'closed' ? CLOSED.includes(b.status) : !CLOSED.includes(b.status)))
		)
	);
	// per giorno, nell'ordine
	const days = $derived(
		listed.reduce<[string, Schemas['Booking'][]][]>((out, b) => {
			const d = new Date(b.starts_at).toLocaleDateString('sv');
			const last = out[out.length - 1];
			if (last?.[0] === d) last[1].push(b);
			else out.push([d, [b]]);
			return out;
		}, [])
	);
	let deskOpen = $state(false);
	let managed = $state<Schemas['Booking'] | null>(null);
	let manageOpen = $state(false);
	function manage(b: Schemas['Booking']) {
		managed = b;
		manageOpen = true;
	}
</script>

<svelte:head><title>{m.bookings_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.bookings_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.bookings_description()}</p>
	</div>
	<div class="flex items-end gap-2">
		{#if data.spaces.length}
			<ExportLink
				list="bookings"
				params={{ space_id: where || data.spaces[0].id, from: data.from, to: data.to }}
			/>
		{/if}
		<Button onclick={() => (deskOpen = true)}>
			<PlusIcon data-icon="inline-start" />
			{m.bookings_new()}
		</Button>
	</div>
</header>

<Card.Root class="max-w-6xl">
	<Card.Content class="grid gap-3 sm:grid-cols-3 lg:grid-cols-6">
		<Field.Field>
			<Field.FieldLabel for="bookings-from">{m.period_from()}</Field.FieldLabel>
			<Input
				id="bookings-from"
				type="date"
				value={data.from}
				onchange={(e) => period(e.currentTarget.value, data.to)}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="bookings-to">{m.period_to()}</Field.FieldLabel>
			<Input
				id="bookings-to"
				type="date"
				value={data.to}
				onchange={(e) => period(data.from, e.currentTarget.value)}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="bookings-show">{m.bookings_filter_status()}</Field.FieldLabel>
			<Choice
				id="bookings-show"
				items={[
					{ value: 'active', label: m.bookings_filter_active() },
					{ value: 'closed', label: m.bookings_filter_closed() },
					{ value: 'all', label: m.bookings_filter_all() }
				]}
				bind:value={show}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="bookings-where">{m.booking_space()}</Field.FieldLabel>
			<Choice
				id="bookings-where"
				items={[
					{ value: '', label: m.bookings_filter_all_spaces() },
					...data.spaces.map((s) => ({ value: s.id, label: s.name }))
				]}
				bind:value={where}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="bookings-kind">{m.space_kind()}</Field.FieldLabel>
			<Choice
				id="bookings-kind"
				items={[
					{ value: '', label: m.bookings_filter_all_kinds() },
					...kinds.map((k) => ({ value: k, label: spaceKinds[k]?.() ?? k }))
				]}
				bind:value={kind}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="bookings-tag">{m.space_tags()}</Field.FieldLabel>
			<Input id="bookings-tag" autocomplete="off" bind:value={tag} />
		</Field.Field>
	</Card.Content>
</Card.Root>

<Card.Root class="max-w-6xl">
	<Card.Content class="flex flex-col gap-4">
		{#if days.length === 0}
			<p class="text-sm text-muted-foreground">{m.bookings_none_period()}</p>
		{/if}
		{#each days as [d, list] (d)}
			<section class="flex flex-col gap-1">
				<h2 class="text-sm font-medium first-letter:uppercase">{dayOf(list[0].starts_at)}</h2>
				<ul class="flex flex-col divide-y">
					{#each list as b (b.id)}
						<li class="flex flex-wrap items-center gap-2 py-2 first:pt-0 last:pb-0">
							<span class="flex flex-1 flex-col">
								<span class="font-medium">
									{time(b.starts_at)}–{time(b.ends_at)} · {b.space_name}
								</span>
								<a
									class="text-sm text-muted-foreground underline-offset-2 hover:underline"
									href={resolve('/(app)/persone/[id]', { id: b.person_id })}
								>
									{b.person_name}{b.amount_cents && !CLOSED.includes(b.status)
										? ` · ${money(b.amount_cents)} · ${b.paid ? m.booking_share_paid() : m.booking_share_due()}`
										: ''}
								</a>
								{#if b.tags.length}
									<span class="flex flex-wrap gap-1">
										{#each b.tags as t (t)}<Badge variant="outline">{t}</Badge>{/each}
									</span>
								{/if}
								{#if b.tickets.length}
									<span class="text-xs text-muted-foreground">
										{b.tickets.map((t) => `${t.quantity} × ${t.label}`).join(', ')}
									</span>
								{/if}
								{#if answersText(formOf(b.space_id), b.answers)}
									<span class="text-xs text-muted-foreground"
										>{answersText(formOf(b.space_id), b.answers)}</span
									>
								{/if}
								{#each b.attendees as a, i (i)}
									<span class="text-xs text-muted-foreground">
										{a.first_name}
										{a.last_name}{answersText(formOf(b.space_id), a.answers)
											? ` · ${answersText(formOf(b.space_id), a.answers)}`
											: ''}
									</span>
								{/each}
								{#each b.participants as p (p.person_id)}
									<span class="text-xs text-muted-foreground">
										{p.name}{p.share_cents ? ` · ${money(p.share_cents)}` : ''} ·
										{p.paid ? m.booking_share_paid() : m.booking_share_due()}
									</span>
								{/each}
							</span>
							{#if b.checked_in_at}
								<Badge variant="secondary"
									>{m.booking_entry_at({ time: time(b.checked_in_at) })}</Badge
								>
							{/if}
							<Badge variant={b.status === 'confirmed' ? 'secondary' : 'outline'}>
								{bookingStatus[b.status]?.() ?? b.status}
							</Badge>
							<Button variant="outline" size="sm" onclick={() => manage(b)}>
								{m.booking_manage()}
							</Button>
						</li>
					{/each}
				</ul>
			</section>
		{/each}
	</Card.Content>
</Card.Root>

<Sheet.Root bind:open={deskOpen}>
	<Sheet.Content class="w-full overflow-y-auto sm:max-w-xl">
		<Sheet.Header><Sheet.Title>{m.bookings_new()}</Sheet.Title></Sheet.Header>
		<div class="flex flex-col gap-4 px-4 pb-6">
			<DeskBooking spaces={data.spaces} onbooked={() => (deskOpen = false)} />
		</div>
	</Sheet.Content>
</Sheet.Root>

<BookingManage
	bind:open={manageOpen}
	booking={managed}
	space={data.spaces.find((s) => s.id === managed?.space_id)}
/>
