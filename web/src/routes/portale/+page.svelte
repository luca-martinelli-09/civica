<script lang="ts">
	import CalendarCheckIcon from '@lucide/svelte/icons/calendar-check';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import CompassIcon from '@lucide/svelte/icons/compass';
	import FileWarningIcon from '@lucide/svelte/icons/file-warning';
	import IdCardIcon from '@lucide/svelte/icons/id-card';
	import GraduationCapIcon from '@lucide/svelte/icons/graduation-cap';
	import MegaphoneIcon from '@lucide/svelte/icons/megaphone';
	import PenLineIcon from '@lucide/svelte/icons/pen-line';
	import ShieldCheckIcon from '@lucide/svelte/icons/shield-check';
	import WalletIcon from '@lucide/svelte/icons/wallet';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import { bookingOpen } from '#lib/booking.js';
	import Chip from '#lib/components/app/chip.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PayDialog from '#lib/components/app/pay-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import AppointmentRow from './appointment-row.svelte';
	import CatalogCard from './attivita/catalog-card.svelte';
	import { appointments } from './appointments.js';
	import FamilyAvatar from './family-avatar.svelte';
	import FamilySwitch from './family-switch.svelte';
	import { shown } from './family.svelte.js';
	import FeaturedBand from './featured-band.svelte';
	import MemberCard from './member-card.svelte';
	import PendingSignupCard from './pending-signup-card.svelte';
	import ProfileGapsAlert from './profile-gaps-alert.svelte';
	import { payRates, dues } from './rate.js';
	import type { PageProps } from './$types';

	/**
	 * La panoramica del portale: quello che l'ente mette in primo piano, tre numeri (prenotazioni, iscrizioni, da pagare), quello che c'è da
	 * completare, i prossimi appuntamenti, la famiglia e l'invito a scoprire le attività.
	 */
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
	// i documenti emessi che aspettano la firma di chi accede
	const signer = $derived(data.family.find((p) => p.relation === 'self')?.id);
	const toSign = $derived(
		data.issued.filter(
			(d) => ids.has(d.person.id) && d.signatures.missing.some((g) => g.id === signer)
		)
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
		toPay.length + conduct.length + letters.length + docs.length + toSign.length + unsigned.length
	);

	const bookings = $derived(
		data.bookings.filter(
			(b) => ids.has(b.person_id) && bookingOpen(b.status) && Date.parse(b.ends_at) > Date.now()
		)
	);
	const coming = $derived(
		appointments(
			data.register.filter((l) => ids.has(l.person_id) && Date.parse(l.starts_at) > Date.now()),
			bookings,
			mine
		).slice(0, 4)
	);
	const cards = $derived(data.cards.filter((c) => ids.has(c.person.id)));
	const gaps = $derived(data.gaps.filter((g) => ids.has(g.person_id)));
	const owed = $derived(open.reduce((s, i) => s + i.left, 0));
	// per la card della famiglia: quante attività ha in corso ognuno (tutta la famiglia, sempre)
	const busy = (id: string) =>
		data.people.find((d) => d.person.id === id)?.enrollments.filter((e) => alive.includes(e.status))
			.length ?? 0;

	const stats = $derived([
		{
			href: resolve('/portale/agenda'),
			icon: CalendarCheckIcon,
			value: String(bookings.length),
			label: m.portal_stat_bookings()
		},
		{
			href: `${resolve('/portale/agenda')}?vista=elenco`,
			icon: GraduationCapIcon,
			value: String(enrollments.length),
			label: m.portal_stat_enrollments()
		},
		{
			href: resolve('/portale/pagamenti'),
			icon: WalletIcon,
			value: money(owed),
			label: m.portal_stat_due()
		}
	]);

	let error = $state<string | null>(null);
	let payDialog: PayDialog;
	let paying = $state<string | null>(null);
	async function pay(id: string) {
		paying = id;
		error = null;
		try {
			await payRates(payDialog, [id]);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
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
</script>

<svelte:head><title>{m.portal_nav_overview()} · {data.site.name}</title></svelte:head>

<PageHeader
	title={m.portal_hello({ name: data.me.first_name })}
	description={data.family.length > 1 ? m.portal_overview_family() : m.portal_overview_single()}
>
	{#snippet toolbar()}<FamilySwitch family={data.family} />{/snippet}
</PageHeader>

{#if data.signup}<PendingSignupCard signup={data.signup} />{/if}
{#if gaps.length}<ProfileGapsAlert {gaps} />{/if}
{#if data.inviteMember}
	<Alert.Root role="status">
		<IdCardIcon aria-hidden="true" />
		<Alert.Title>{m.portal_membership_cta_hint()}</Alert.Title>
		<Alert.Description>
			<Button size="sm" variant="outline" href={resolve('/portale/socio')}
				>{m.portal_membership_cta()}</Button
			>
		</Alert.Description>
	</Alert.Root>
{/if}

{#if data.announcements.length || data.featured.length}
	<FeaturedBand>
		<ul class="grid gap-3 sm:grid-cols-2 sm:gap-4 lg:grid-cols-3">
			{#each data.announcements as a (a.id)}
				<li class="flex flex-col gap-2 rounded-xl bg-card p-4 ring-1 ring-foreground/10">
					<h3 class="flex items-start gap-2.5 leading-snug font-semibold">
						<MegaphoneIcon class="mt-0.5 size-5 shrink-0 text-primary" aria-hidden="true" />
						{a.title}
					</h3>
					<p class="line-clamp-3 text-sm text-muted-foreground">{a.excerpt}</p>
					<a
						href={resolve('/portale/avvisi')}
						aria-label={`${m.portal_an_read_more()}: ${a.title}`}
						class="mt-auto self-start rounded-sm text-sm font-medium text-primary underline-offset-4 outline-none hover:underline focus-visible:ring-[3px] focus-visible:ring-ring"
						>{m.portal_an_read_more()}</a
					>
				</li>
			{/each}
			{#each data.featured as e (e.id)}
				<li><CatalogCard {...e.item} featured={false} /></li>
			{/each}
		</ul>
	</FeaturedBand>
{/if}

{#if cards.length}
	<PageSection title={cards.length > 1 ? m.portal_cards() : m.portal_card()}>
		<ul class="flex flex-wrap gap-x-6 gap-y-8">
			{#each cards as c (c.card.code)}
				<li class="w-full max-w-sm">
					<MemberCard card={c.card} person={c.person} />
					<!-- eslint-disable svelte/no-navigation-without-resolve -- da resolve(), più l'ancora -->
					<a
						href={`${person(c.person.id)}#socio`}
						class="mt-1 flex min-h-11 items-center self-start rounded-sm text-sm font-medium text-primary underline-offset-4 outline-none hover:underline focus-visible:ring-[3px] focus-visible:ring-ring"
						aria-label={`${m.portal_member_history()}: ${c.person.first_name} ${c.person.last_name}`}
						>{m.portal_member_history()}</a
					>
					<!-- eslint-enable svelte/no-navigation-without-resolve -->
				</li>
			{/each}
		</ul>
	</PageSection>
{/if}

<!-- tre numeri che portano alla pagina che li spiega -->
<ul class="grid grid-cols-3 gap-2 sm:gap-3">
	{#each stats as s (s.label)}
		<li>
			<!-- eslint-disable svelte/no-navigation-without-resolve -- da resolve(), più la vista -->
			<a
				href={s.href}
				class="flex h-full flex-col gap-2 rounded-xl bg-card p-3 ring-1 ring-foreground/10 outline-none hover:bg-muted/40 focus-visible:ring-[3px] focus-visible:ring-ring sm:flex-row sm:items-center sm:gap-4 sm:p-4 md:p-5"
			>
				<!-- eslint-enable svelte/no-navigation-without-resolve -->
				<span
					class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/8 text-primary sm:size-11"
				>
					<s.icon class="size-5" aria-hidden="true" />
				</span>
				<span class="flex min-w-0 flex-col">
					<span class="font-display text-xl leading-tight tabular-nums sm:text-2xl">{s.value}</span>
					<span class="text-xs leading-snug text-muted-foreground sm:text-sm">{s.label}</span>
				</span>
			</a>
		</li>
	{/each}
</ul>

<div class="grid items-start gap-5 lg:grid-cols-2">
	<PageSection title={m.portal_todo()} count={todo || undefined}>
		{#if todo === 0}
			<p class="flex items-center gap-3 text-sm text-muted-foreground">
				<CircleCheckIcon class="size-5 shrink-0" aria-hidden="true" />
				{m.portal_all_set()}
			</p>
		{:else}
			<ul class="-my-2 flex flex-col divide-y">
				{#each toPay as i (i.id)}
					<li class="flex flex-wrap items-center gap-x-3 gap-y-2 py-3 sm:flex-nowrap">
						<span
							class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground"
							><WalletIcon class="size-4" aria-hidden="true" /></span
						>
						<span class="flex min-w-0 flex-1 basis-48 flex-col">
							<span class="font-medium">{i.description}</span>
							<span class="flex flex-wrap items-center gap-x-2 text-sm text-muted-foreground">
								{#if many}<span>{i.person.first_name} ·</span>{/if}
								{#if i.overdue}
									<Chip tone="danger">{m.portal_overdue({ date: date(i.due_date) })}</Chip>
								{:else}
									<span>{m.portal_due({ date: date(i.due_date) })}</span>
								{/if}
							</span>
						</span>
						<span class="font-medium tabular-nums">{money(i.left)}</span>
						{#if i.person.can_pay}
							<Button
								size="sm"
								class="w-full sm:w-auto"
								disabled={paying !== null}
								onclick={() => pay(i.id)}>{m.portal_pay()}</Button
							>
						{/if}
					</li>
				{/each}
				{#each conduct as c (`${c.code.id}-${c.person_id}`)}
					<li class="flex flex-wrap items-center gap-x-3 gap-y-2 py-3 sm:flex-nowrap">
						<span
							class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground"
							><ShieldCheckIcon class="size-4" aria-hidden="true" /></span
						>
						<span class="flex min-w-0 flex-1 basis-48 flex-col">
							<span class="font-medium">{c.code.title}</span>
							<span class="text-sm text-muted-foreground"
								>{m.safeguarding_accept_for({ name: c.person_name })}</span
							>
						</span>
						<Button
							variant="outline"
							size="sm"
							class="w-full sm:w-auto"
							onclick={() => ((reading = c), (readOpen = true))}>{m.portal_read_accept()}</Button
						>
					</li>
				{/each}
				{#each toSign as d (d.id)}
					<li class="flex flex-wrap items-center gap-x-3 gap-y-2 py-3 sm:flex-nowrap">
						<span
							class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground"
							><PenLineIcon class="size-4" aria-hidden="true" /></span
						>
						<span class="flex min-w-0 flex-1 basis-48 flex-col">
							<span class="font-medium">{d.template_name}</span>
							<span class="text-sm text-muted-foreground"
								>{[many && d.person.first_name, m.issued_unsigned()]
									.filter(Boolean)
									.join(' · ')}</span
							>
						</span>
						<Button
							variant="outline"
							size="sm"
							class="w-full sm:w-auto"
							href={resolve('/portale/documenti')}>{m.portal_issued_sign()}</Button
						>
					</li>
				{/each}
				{#each letters as e (e.id)}
					<li class="flex flex-wrap items-center gap-x-3 gap-y-2 py-3 sm:flex-nowrap">
						<span
							class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground"
							><PenLineIcon class="size-4" aria-hidden="true" /></span
						>
						<span class="flex min-w-0 flex-1 basis-48 flex-col">
							<span class="font-medium">{m.portal_letter_todo({ role: e.role_label })}</span>
							<span class="text-sm text-muted-foreground">{e.section_name}</span>
						</span>
						<Button
							variant="outline"
							size="sm"
							class="w-full sm:w-auto"
							href={resolve('/portale/profilo')}>{m.portal_open()}</Button
						>
					</li>
				{/each}
				{#each docs as d (d.id)}
					<li class="flex flex-wrap items-center gap-x-3 gap-y-2 py-3 sm:flex-nowrap">
						<span
							class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground"
							><FileWarningIcon class="size-4" aria-hidden="true" /></span
						>
						<span class="flex min-w-0 flex-1 basis-48 flex-col">
							<span class="font-medium">{d.type_name}{many ? ` · ${d.person.first_name}` : ''}</span
							>
							<span class="text-sm">
								<Chip tone={d.light === 'expired' ? 'danger' : 'warning'}>
									{d.light === 'expired'
										? m.portal_doc_expired()
										: m.portal_doc_until({ date: date(d.expires_on ?? '') })}
								</Chip>
							</span>
						</span>
						<Button
							variant="outline"
							size="sm"
							class="w-full sm:w-auto"
							href="{person(d.person.id)}#documenti">{m.portal_doc_renew()}</Button
						>
					</li>
				{/each}
				{#each unsigned as e (e.id)}
					<li class="flex items-center gap-3 py-3">
						<span
							class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground"
							><PenLineIcon class="size-4" aria-hidden="true" /></span
						>
						<span class="flex min-w-0 flex-1 flex-col">
							<span class="font-medium"
								>{e.offer_name}{many ? ` · ${e.person.first_name}` : ''}</span
							>
							<span class="text-sm text-muted-foreground">{m.portal_signature_missing()}</span>
						</span>
					</li>
				{/each}
			</ul>
			{#if error}<ErrorAlert message={error} />{/if}
		{/if}
	</PageSection>

	<PageSection title={m.portal_next_appointments()}>
		{#snippet action()}
			<Button variant="ghost" size="sm" href={resolve('/portale/agenda')}>
				{m.portal_see_calendar()}
				<ChevronRightIcon data-icon="inline-end" />
			</Button>
		{/snippet}
		{#if coming.length === 0}
			<EmptyState title={m.portal_no_appointments()} />
		{:else}
			<ul class="-my-2 flex flex-col divide-y">
				{#each coming as a (a.id)}<li><AppointmentRow {a} family={data.family} /></li>{/each}
			</ul>
		{/if}
	</PageSection>

	<PageSection title={m.portal_nav_family()}>
		{#snippet action()}
			<Button variant="ghost" size="sm" href={resolve('/portale/famiglia')}>
				{m.portal_manage()}
				<ChevronRightIcon data-icon="inline-end" />
			</Button>
		{/snippet}
		<ul class="-my-2 flex flex-col divide-y">
			{#each data.family as p (p.id)}
				{@const n = busy(p.id)}
				<li>
					<a
						href={person(p.id)}
						class="flex min-h-14 items-center gap-3 rounded-lg py-2.5 outline-none hover:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring md:-mx-2 md:px-2"
					>
						<FamilyAvatar person={p} family={data.family} size={38} />
						<span class="flex min-w-0 flex-1 flex-col">
							<span class="truncate font-medium">{p.first_name} {p.last_name}</span>
							<span class="text-sm text-muted-foreground">
								{p.relation === 'self' ? m.portal_self() : m.portal_ward()}
							</span>
						</span>
						<Chip tone={n ? 'success' : 'muted'}>
							{n ? m.portal_activities_count({ count: n }) : m.portal_activities_none()}
						</Chip>
						<ChevronRightIcon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
					</a>
				</li>
			{/each}
		</ul>
	</PageSection>

	<a
		href={resolve('/portale/attivita')}
		class="flex items-center gap-4 rounded-xl bg-card p-5 ring-1 ring-foreground/10 outline-none hover:bg-muted/40 focus-visible:ring-[3px] focus-visible:ring-ring md:p-6"
	>
		<span
			class="flex size-14 shrink-0 items-center justify-center rounded-xl bg-primary/10 text-primary"
		>
			<CompassIcon class="size-7" aria-hidden="true" />
		</span>
		<span class="flex min-w-0 flex-1 flex-col gap-1">
			<span class="font-display text-xl leading-tight text-primary">{m.portal_discover()}</span>
			<span class="text-sm text-muted-foreground">{m.portal_discover_hint()}</span>
			<span
				class="mt-2 inline-flex items-center gap-1 self-start rounded-md bg-primary px-3 py-1.5 text-sm font-medium text-primary-foreground"
			>
				{m.portal_discover_cta()}
				<ChevronRightIcon class="size-4" aria-hidden="true" />
			</span>
		</span>
	</a>
</div>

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

<PayDialog bind:this={payDialog} />
