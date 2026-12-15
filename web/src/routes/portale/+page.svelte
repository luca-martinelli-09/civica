<script lang="ts">
	import CalendarPlusIcon from '@lucide/svelte/icons/calendar-plus';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import UserRoundPenIcon from '@lucide/svelte/icons/user-round-pen';
	import WalletIcon from '@lucide/svelte/icons/wallet';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import { bookingOpen } from '#lib/booking.js';
	import Chip from '#lib/components/app/chip.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import BookingCard from './booking-card.svelte';
	import EnrollmentCard from './enrollment-card.svelte';
	import { shown } from './famiglia.svelte.js';
	import { checkout, dues } from './rate.js';
	import type { PageProps } from './$types';

	/** La home del portale: quello che c'è da fare (o una riga se è tutto a posto), le prossime
	 * prenotazioni, le iscrizioni e le scorciatoie. Le sezioni vuote restano una riga, o niente. */
	let { data }: PageProps = $props();

	const ids = $derived(new Set(shown(data.family).map((p) => p.id)));
	const many = $derived(ids.size > 1);
	const mine = $derived(data.people.filter((d) => ids.has(d.person.id)));
	const open = $derived(dues(mine));
	const soon = today(30);

	// da fare: rate vicine, condotta, lettere d'incarico, documenti, iscrizioni ferme
	const toPay = $derived(open.filter((i) => i.due_date <= soon));
	const conduct = $derived(data.conduct.filter((c) => ids.has(c.person_id)));
	const letters = $derived(
		data.engagements.filter(
			(e) => e.letter_document_id && !e.letter_acknowledged_at && ids.has(e.person_id)
		)
	);
	const docs = $derived(
		data.docs.filter((d) => d.current && d.light !== 'ok' && ids.has(d.person.id))
	);
	// le iscrizioni in corso (le stesse di `offers::ALIVE`, più la lista d'attesa)
	const alive = [
		'active',
		'pending_payment',
		'pending_approval',
		'pending_signature',
		'place_offered',
		'trial',
		'suspended',
		'waitlisted'
	];
	const enrollments = $derived(
		mine.flatMap((d) =>
			d.enrollments.filter((e) => alive.includes(e.status)).map((e) => ({ ...e, person: d.person }))
		)
	);
	const unsigned = $derived(enrollments.filter((e) => e.status === 'pending_signature'));
	const todo = $derived(
		toPay.length + conduct.length + letters.length + docs.length + unsigned.length
	);

	const left = (e: (typeof enrollments)[number]) =>
		open.filter((i) => i.person.id === e.person.id && i.offer_id === e.offer_id);
	const charged = (e: (typeof enrollments)[number]) =>
		mine.some(
			(d) => d.person.id === e.person.id && d.charges.some((c) => c.offer_id === e.offer_id)
		);
	const next = (e: (typeof enrollments)[number]) =>
		data.register.find(
			(l) =>
				l.person_id === e.person.id &&
				l.offer_name === e.offer_name &&
				!l.state_label &&
				Date.parse(l.starts_at) > Date.now()
		);
	const bookings = $derived(
		data.bookings
			.filter((b) => ids.has(b.person_id) && bookingOpen(b.status))
			.sort((a, b) => a.starts_at.localeCompare(b.starts_at))
	);

	let error = $state<string | null>(null);
	let paying = $state<string | null>(null);
	async function pay(id: string) {
		paying = id;
		error = null;
		try {
			await checkout([id]);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
			paying = null;
		}
	}

	let reading = $state<Schemas['PortalConduct'] | null>(null);
	let readOpen = $state(false);
	const accept = async () => {
		await api('/portal/conduct/acceptance', {
			method: 'POST',
			body: {
				conduct_code_id: reading!.code.id,
				person_id: reading!.person_id
			} satisfies Schemas['PortalAcceptInput']
		});
		await invalidateAll();
	};
	const person = (id: string) => resolve('/portale/persona/[id]', { id });

	const shortcuts = [
		{
			href: `${resolve('/portale/prenotazioni')}#prenota`,
			label: m.booking_nav,
			hint: m.portal_shortcut_book,
			icon: CalendarPlusIcon
		},
		{
			href: resolve('/portale/pagamenti'),
			label: m.portal_nav_payments,
			hint: m.portal_shortcut_pay,
			icon: WalletIcon
		},
		{
			href: resolve('/portale/dati'),
			label: m.portal_data_title,
			hint: m.portal_shortcut_data,
			icon: UserRoundPenIcon
		}
	];
</script>

<svelte:head><title>{m.portal_title()} · {data.site.name}</title></svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="type-page">{m.portal_hello({ name: data.me.first_name })}</h1>
	<p class="text-sm text-muted-foreground">{m.portal_description()}</p>
</header>

{#if todo > 0}
	<PageSection title={m.portal_todo()} count={todo}>
		<ul class="-my-3 flex flex-col divide-y">
			{#each toPay as i (i.id)}
				<li class="flex flex-wrap items-center gap-x-3 gap-y-2 py-3">
					<span class="flex min-w-0 flex-1 basis-48 flex-col">
						<span class="font-medium">{i.description}</span>
						<span class="flex flex-wrap items-center gap-x-2 text-sm text-muted-foreground">
							{#if many}<span>{i.person.first_name}</span>{/if}
							{#if i.overdue}
								<Chip tone="danger">{m.portal_overdue({ date: date(i.due_date) })}</Chip>
							{:else}
								<span>{m.portal_due({ date: date(i.due_date) })}</span>
							{/if}
						</span>
					</span>
					<span class="font-medium tabular-nums">{money(i.left)}</span>
					{#if i.person.can_pay}
						<Button class="w-full sm:w-auto" disabled={paying !== null} onclick={() => pay(i.id)}
							>{m.portal_pay()}</Button
						>
					{/if}
				</li>
			{/each}
			{#each conduct as c (`${c.code.id}-${c.person_id}`)}
				<li class="flex flex-wrap items-center gap-x-3 gap-y-2 py-3">
					<span class="flex min-w-0 flex-1 basis-48 flex-col">
						<span class="font-medium">{c.code.title}</span>
						<span class="text-sm text-muted-foreground"
							>{m.safeguarding_accept_for({ name: c.person_name })}</span
						>
					</span>
					<Button
						variant="outline"
						class="w-full sm:w-auto"
						onclick={() => ((reading = c), (readOpen = true))}>{m.portal_read_accept()}</Button
					>
				</li>
			{/each}
			{#each letters as e (e.id)}
				<li class="flex flex-wrap items-center gap-x-3 gap-y-2 py-3">
					<span class="flex min-w-0 flex-1 basis-48 flex-col">
						<span class="font-medium">{m.portal_letter_todo({ role: e.role_label })}</span>
						<span class="text-sm text-muted-foreground">{e.section_name}</span>
					</span>
					<Button variant="outline" class="w-full sm:w-auto" href={resolve('/portale/profilo')}
						>{m.portal_open()}</Button
					>
				</li>
			{/each}
			{#each docs as d (d.id)}
				<li class="flex flex-wrap items-center gap-x-3 gap-y-2 py-3">
					<span class="flex min-w-0 flex-1 basis-48 flex-col">
						<span class="font-medium">{d.type_name}{many ? ` · ${d.person.first_name}` : ''}</span>
						<span class="text-sm">
							<Chip tone={d.light === 'expired' ? 'danger' : 'warning'}>
								{d.light === 'expired'
									? m.portal_doc_expired()
									: m.portal_doc_until({ date: date(d.expires_on ?? '') })}
							</Chip>
						</span>
					</span>
					<Button variant="outline" class="w-full sm:w-auto" href="{person(d.person.id)}#documenti"
						>{m.portal_doc_renew()}</Button
					>
				</li>
			{/each}
			{#each unsigned as e (e.id)}
				<li class="flex flex-col py-3">
					<span class="font-medium">{e.offer_name}{many ? ` · ${e.person.first_name}` : ''}</span>
					<span class="text-sm text-muted-foreground">{m.portal_signature_missing()}</span>
				</li>
			{/each}
		</ul>
		{#if error}<ErrorAlert message={error} />{/if}
	</PageSection>
{:else}
	<p
		class="flex items-center gap-3 rounded-xl bg-card px-5 py-3 text-sm ring-1 ring-foreground/10 md:px-6"
	>
		<CircleCheckIcon class="size-5 shrink-0 text-muted-foreground" aria-hidden="true" />
		{m.portal_all_set()}
	</p>
{/if}

{#if bookings.length}
	<PageSection title={m.portal_next_bookings()} count={bookings.length}>
		{#snippet action()}
			<Button variant="outline" size="sm" href={`${resolve('/portale/prenotazioni')}#prenota`}
				>{m.booking_nav()}</Button
			>
		{/snippet}
		<ul class="grid gap-3 sm:grid-cols-2">
			{#each bookings.slice(0, 4) as b (b.id)}<li><BookingCard {b} {many} /></li>{/each}
		</ul>
		<Button variant="ghost" class="self-start" href={resolve('/portale/prenotazioni')}>
			{m.portal_all_bookings_link()}
			<ChevronRightIcon data-icon="inline-end" />
		</Button>
	</PageSection>
{/if}

{#if enrollments.length}
	<section class="flex flex-col gap-3">
		<h2 class="type-section">{m.portal_enrollments()}</h2>
		<ul class="grid gap-3 sm:grid-cols-2">
			{#each enrollments as e (e.id)}
				<li>
					<EnrollmentCard
						{e}
						person={e.person}
						due={left(e)}
						charged={charged(e)}
						lesson={next(e)}
						{many}
					/>
				</li>
			{/each}
		</ul>
		<div class="flex flex-col gap-2 sm:flex-row">
			<Button variant="outline" href={resolve('/portale/iscrizioni')}
				>{m.portal_enrollments_all()}</Button
			>
			<Button variant="ghost" href={`${resolve('/portale/iscrizioni')}#iscriviti`}
				>{m.portal_enroll_cta()}</Button
			>
		</div>
	</section>
{:else}
	<p
		class="flex flex-wrap items-center gap-x-3 gap-y-1 rounded-xl bg-card px-5 py-3 text-sm ring-1 ring-foreground/10 md:px-6"
	>
		<span class="flex-1">{m.portal_no_enrollments_now()}</span>
		<!-- eslint-disable svelte/no-navigation-without-resolve -- da resolve(), più l'ancora -->
		<a
			href={`${resolve('/portale/iscrizioni')}#iscriviti`}
			class="inline-flex min-h-11 items-center gap-1 font-medium text-primary underline-offset-4 hover:underline"
			>{m.portal_enroll_cta()}<ChevronRightIcon class="size-4" aria-hidden="true" /></a
		>
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
	</p>
{/if}

<nav aria-label={m.portal_shortcuts()}>
	<ul class="grid gap-3 sm:grid-cols-3">
		{#each shortcuts as s (s.href)}
			<li>
				<!-- eslint-disable svelte/no-navigation-without-resolve -- da resolve(), più l'ancora -->
				<a
					href={s.href}
					class="flex min-h-16 items-center gap-3 rounded-xl bg-card px-5 py-3 ring-1 ring-foreground/10 outline-none hover:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring"
				>
					<s.icon class="size-5 shrink-0 text-muted-foreground" aria-hidden="true" />
					<span class="flex min-w-0 flex-1 flex-col">
						<span class="font-medium">{s.label()}</span>
						<span class="text-sm text-muted-foreground">{s.hint()}</span>
					</span>
					<ChevronRightIcon class="size-4 text-muted-foreground" aria-hidden="true" />
				</a>
				<!-- eslint-enable svelte/no-navigation-without-resolve -->
			</li>
		{/each}
	</ul>
</nav>

<FormDialog
	bind:open={readOpen}
	title={reading?.code.title ?? ''}
	description={reading ? m.safeguarding_accept_for({ name: reading.person_name }) : ''}
	submitLabel={m.safeguarding_accept()}
	onsubmit={accept}
>
	<div class="max-h-[50dvh] overflow-y-auto rounded-md border p-3 text-sm whitespace-pre-line">
		{reading?.code.body}
	</div>
</FormDialog>
