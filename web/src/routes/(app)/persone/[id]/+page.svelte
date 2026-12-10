<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import CopyIcon from '@lucide/svelte/icons/copy';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import FlowerIcon from '@lucide/svelte/icons/flower';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import MergeIcon from '@lucide/svelte/icons/merge';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, ApiError } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import PhotoField from '#lib/components/app/photo-field.svelte';
	import ContactPointsCard from '#lib/components/contacts/contact-points-card.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { page } from '$app/state';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { countryName } from '#lib/countries.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { severityLabel, severityVariant } from '#lib/severity.js';
	import AccessCard from './access-card.svelte';
	import CustomFieldsCard from './custom-fields-card.svelte';
	import DocumentsCard from './documents-card.svelte';
	import IssuedCard from './issued-card.svelte';
	import FamilyCard from './family-card.svelte';
	import CardsCard from './cards-card.svelte';
	import ChargesCard from './charges-card.svelte';
	import TaxSummaryCard from './tax-summary-card.svelte';
	import LoansCard from './loans-card.svelte';
	import EnrollmentsCard from './enrollments-card.svelte';
	import LessonsCard from './lessons-card.svelte';
	import StaffCard from './staff-card.svelte';
	import PayeeCard from './payee-card.svelte';
	import PrivacyCard from './privacy-card.svelte';
	import ConsentsCard from './consents-card.svelte';
	import GroupsCard from './groups-card.svelte';
	import RelationsCard from './relations-card.svelte';
	import RelationshipsCard from './relationships-card.svelte';
	import MembershipCard from './membership-card.svelte';
	import InvoicesCard from '#lib/components/party/invoices-card.svelte';
	import { currentTabInView } from '#lib/tabs.svelte.js';
	import BookingsCard from './bookings-card.svelte';
	import PassesCard from './passes-card.svelte';
	import TasksCard from './tasks-card.svelte';
	import TimelineCard from './timeline-card.svelte';
	import ActivityCard from '#lib/components/party/activity-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const p = $derived(data.person);
	let confirmDelete = $state(false);
	let deceasedOpen = $state(false);
	let deceasedOn = $state(new Date().toISOString().slice(0, 10));
	let restoreError = $state<string | null>(null);

	/** Azioni che si annullano dalla scheda: ripristino, decesso, fusione. */
	async function act(action: () => Promise<unknown>) {
		restoreError = null;
		try {
			await action();
			await invalidateAll();
		} catch (e) {
			restoreError = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	const undoDeceased = () => act(() => api(`/persons/${p.id}/deceased`, { method: 'DELETE' }));
	const undoMerge = (id: string) => act(() => api(`/merges/${id}/undo`, { method: 'POST' }));
	const recordDeceased = () =>
		api(`/persons/${p.id}/deceased`, { method: 'POST', body: { deceased_on: deceasedOn } });

	async function moveToTrash() {
		await api(`/persons/${p.id}`, { method: 'DELETE' });
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- parte da resolve(), con il tipo
		await goto(`${resolve('/(app)/anagrafica')}?tipo=persone`);
	}

	const restore = () => act(() => api(`/persons/${p.id}/restore`, { method: 'POST' }));

	const date = (iso: string) =>
		new Date(iso).toLocaleDateString(getLocale(), { dateStyle: 'long' });
	const age = (iso: string) => {
		const birth = new Date(iso);
		const now = new Date();
		const before =
			now.getMonth() < birth.getMonth() ||
			(now.getMonth() === birth.getMonth() && now.getDate() < birth.getDate());
		return now.getFullYear() - birth.getFullYear() - (before ? 1 : 0);
	};
	/** La ricerca dell'elenco con la sezione indicata (nessuna: solo la ricerca, per «← Persone»). */
	function searchWith(section: string | null) {
		const entries = [...page.url.searchParams].filter(([key]) => key !== 'sezione');
		const query = new URLSearchParams(
			section ? [...entries, ['sezione', section]] : entries
		).toString();
		return query ? `?${query}` : '';
	}
	const listSearch = $derived(searchWith(null));
	const customGroups = $derived(data.groups.filter((g) => g.fields.some((f) => f.active)));
	// ordine fisso: le sezioni senza dati restano, attenuate; spariscono solo i moduli spenti o
	// non permessi. Accanto al nome quante cose ci sono.
	type Tab = { id: string; label: string; count?: number };
	const tabs = $derived<Tab[]>([
		{ id: 'panoramica', label: m.person_tab_overview() },
		...(data.membership || data.cards.length > 0
			? [{ id: 'tesseramento', label: m.person_tab_membership(), count: data.cards.length }]
			: []),
		{
			id: 'attivita',
			label: m.nav_activities(),
			count:
				data.standingGroups.length +
				data.passes.length +
				data.enrollments.length +
				data.lessons.length
		},
		{ id: 'prenotazioni', label: m.bookings_title(), count: data.bookings.length },
		...(data.me.hidden_modules.includes('inventory')
			? []
			: [{ id: 'inventario', label: m.nav_inventory() }]),
		...(data.staff
			? [
					{
						id: 'collaborazioni',
						label: m.person_tab_staff(),
						count:
							data.staff.engagements.length +
							data.staff.compensations.length +
							data.staff.claims.length
					}
				]
			: []),
		{ id: 'pagamenti', label: m.person_tab_payments(), count: data.charges.length },
		{ id: 'documenti', label: m.person_tab_documents(), count: data.documents.length },
		{
			id: 'famiglia',
			label: m.person_tab_family(),
			count: data.family.guardians.length + data.family.wards.length + data.relationships.length
		},
		...(customGroups.length > 0 ? [{ id: 'campi', label: m.person_tab_custom() }] : []),
		{ id: 'accesso', label: m.person_tab_access() },
		{ id: 'storico', label: m.person_tab_history() },
		{ id: 'registro', label: m.party_tab_changes() }
	]);
	const tab = $derived(
		tabs.find((t) => t.id === page.url.searchParams.get('sezione'))?.id ?? 'panoramica'
	);
	const tabHref = (id: string) =>
		`${resolve('/(app)/persone/[id]', { id: p.id })}${searchWith(id === 'panoramica' ? null : id)}`;
	const address = $derived(
		[p.street, [p.postal_code, p.city, p.province && `(${p.province})`].filter(Boolean).join(' ')]
			.filter(Boolean)
			.join(', ')
	);
</script>

{#snippet sectionEmpty(text: string, href: string, label: string)}
	<Empty.Root class="col-span-full rounded-2xl border bg-card">
		<Empty.Header>
			<Empty.Description>{text}</Empty.Description>
		</Empty.Header>
		<Empty.Content>
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- href da resolve() -->
			<Button variant="outline" size="sm" {href}>{label}</Button>
		</Empty.Content>
	</Empty.Root>
{/snippet}

<svelte:head>
	<title>{p.last_name} {p.first_name} · {m.app_name()}</title>
</svelte:head>

<header
	class="sticky top-0 z-10 -mb-2 flex flex-wrap items-end justify-between gap-3 border-b bg-background/95 pb-3 backdrop-blur"
>
	<div class="flex min-w-0 flex-col gap-1.5">
		<Button
			variant="link"
			size="sm"
			class="h-auto w-fit p-0 text-muted-foreground hover:text-foreground"
			href={`${resolve('/(app)/anagrafica')}${listSearch}`}
		>
			<ChevronLeftIcon data-icon="inline-start" />
			{m.nav_parties()}
		</Button>
		<div class="flex min-w-0 items-center gap-4">
			{#if p.deleted_at || p.merged_into_person_id}
				<PersonAvatar person={p} size={64} class="shrink-0" />
			{:else}
				<!-- la foto si cambia dall'avatar della testata -->
				<Popover.Root>
					<Popover.Trigger
						class="shrink-0 rounded-full outline-none focus-visible:ring-[3px] focus-visible:ring-ring"
						aria-label={m.photo_change()}
						title={m.photo_change()}
					>
						<PersonAvatar person={p} size={64} />
					</Popover.Trigger>
					<Popover.Content align="start" class="w-auto">
						<PhotoField subject={p} path={`/persons/${p.id}/photo`} />
					</Popover.Content>
				</Popover.Root>
			{/if}
			<div class="flex min-w-0 flex-col gap-2">
				<h1 class="truncate type-page md:text-[2.25rem]">
					{p.first_name}
					{p.last_name}
				</h1>
				<div class="flex flex-wrap items-center gap-x-2 gap-y-1.5">
					{#if p.birth_date}<Chip tone="muted">{m.person_age({ age: age(p.birth_date) })}</Chip
						>{/if}
					{#if p.city}<Chip tone="muted">{p.city}</Chip>{/if}
					{#if p.account_status === 'active'}<Chip>{m.person_has_account()}</Chip>{/if}
					{#if p.deleted_at}<Chip tone="danger"><Trash2Icon />{m.person_in_trash()}</Chip>{/if}
					{#if p.email}<a
							class="truncate text-sm text-muted-foreground underline-offset-4 hover:text-foreground hover:underline"
							href="mailto:{p.email}">{p.email}</a
						>{/if}
					{#if p.phone}<a
							class="text-sm text-muted-foreground tabular-nums underline-offset-4 hover:text-foreground hover:underline"
							href="tel:{p.phone}">{p.phone}</a
						>{/if}
				</div>
			</div>
		</div>
	</div>
	{#if !p.deleted_at && !p.merged_into_person_id}
		<div class="flex gap-2">
			<Button variant="outline" href={resolve('/(app)/persone/[id]/modifica', { id: p.id })}>
				<PencilIcon data-icon="inline-start" />
				{m.edit()}
			</Button>
			<DropdownMenu.Root>
				<DropdownMenu.Trigger>
					{#snippet child({ props })}
						<Button {...props} variant="outline" size="icon" aria-label={m.person_more()}>
							<EllipsisIcon />
						</Button>
					{/snippet}
				</DropdownMenu.Trigger>
				<DropdownMenu.Content align="end">
					<DropdownMenu.Group>
						<DropdownMenu.Item onSelect={() => goto(resolve('/(app)/persone/doppioni'))}>
							<CopyIcon />
							{m.dup_title()}
						</DropdownMenu.Item>
						{#if !p.deceased_on}
							<DropdownMenu.Item onSelect={() => (deceasedOpen = true)}>
								<FlowerIcon />
								{m.deceased_record()}
							</DropdownMenu.Item>
						{/if}
						<DropdownMenu.Item variant="destructive" onSelect={() => (confirmDelete = true)}>
							<Trash2Icon />
							{m.person_trash()}
						</DropdownMenu.Item>
					</DropdownMenu.Group>
				</DropdownMenu.Content>
			</DropdownMenu.Root>
		</div>
	{/if}
</header>

<div class="flex w-full flex-col gap-4 [&_[data-slot=card]]:[--card-spacing:--spacing(4)]">
	{#if p.merged_into_person_id}
		<Alert.Root>
			<MergeIcon />
			<Alert.Title>{m.merge_merged_banner()}</Alert.Title>
			<Alert.Description>
				<a
					class="underline underline-offset-4"
					href={resolve('/(app)/persone/[id]', { id: p.merged_into_person_id })}
					>{m.merge_open_kept()}</a
				>
			</Alert.Description>
		</Alert.Root>
	{/if}

	{#if p.deceased_on}
		<Alert.Root>
			<FlowerIcon />
			<Alert.Title>{m.deceased_banner({ date: date(p.deceased_on) })}</Alert.Title>
			<Alert.Description class="flex flex-col items-start gap-2">
				{m.deceased_banner_description()}
				<Button size="sm" variant="outline" onclick={undoDeceased}>{m.deceased_undo()}</Button>
			</Alert.Description>
		</Alert.Root>
	{/if}

	{#each data.merges as merge (merge.id)}
		<Alert.Root>
			<MergeIcon />
			<Alert.Title>
				{m.merge_done_banner({ name: merge.merged_name, date: date(merge.merged_at) })}
			</Alert.Title>
			<Alert.Description class="flex flex-col items-start gap-2">
				{m.merge_undo_until({ date: date(merge.undo_until) })}
				<Button size="sm" variant="outline" onclick={() => undoMerge(merge.id)}
					>{m.merge_undo()}</Button
				>
			</Alert.Description>
		</Alert.Root>
	{/each}

	{#if restoreError && !p.deleted_at}
		<div><ErrorAlert message={restoreError} /></div>
	{/if}

	<FormDialog
		bind:open={deceasedOpen}
		title={m.deceased_record()}
		description={m.deceased_description()}
		submitLabel={m.deceased_record()}
		onsubmit={recordDeceased}
	>
		<Field.Field>
			<Field.FieldLabel for="deceased-on">{m.deceased_date()}</Field.FieldLabel>
			<DatePicker id="deceased-on" required bind:value={deceasedOn} />
		</Field.Field>
	</FormDialog>

	{#if p.deleted_at}
		<Alert.Root>
			<Trash2Icon />
			<Alert.Title>{m.person_in_trash()}</Alert.Title>
			<Alert.Description class="flex flex-col items-start gap-2">
				{m.person_in_trash_description()}
				{#if restoreError}<ErrorAlert message={restoreError} />{/if}
				<Button size="sm" onclick={restore}>{m.trash_restore()}</Button>
			</Alert.Description>
		</Alert.Root>
	{/if}

	<FormDialog
		bind:open={confirmDelete}
		title={m.person_trash_confirm({ name: `${p.first_name} ${p.last_name}` })}
		description={m.person_trash_description()}
		submitLabel={m.person_trash()}
		destructive
		onsubmit={moveToTrash}
	/>

	<nav
		aria-label={m.person_tabs()}
		class="tabs-scroll flex flex-wrap items-center gap-1 border-b pb-2"
		{@attach currentTabInView}
	>
		{#each tabs as t (t.id)}
			<Button
				size="sm"
				variant={tab === t.id ? 'secondary' : 'ghost'}
				class={[
					'shrink-0',
					tab !== t.id && 'text-muted-foreground',
					t.count === 0 && tab !== t.id && 'opacity-60'
				]}
				href={tabHref(t.id)}
				aria-current={tab === t.id ? 'page' : undefined}
				data-sveltekit-noscroll
				data-sveltekit-replacestate
			>
				{t.label}
				{#if t.count}<span class="text-xs text-muted-foreground tabular-nums">{t.count}</span>{/if}
			</Button>
		{/each}
	</nav>

	<div
		class="grid items-start gap-4 xl:grid-cols-2 {tab === 'panoramica' ? '2xl:grid-cols-3' : ''}"
	>
		{#if tab === 'panoramica'}
			{#if data.checks.length > 0}
				<Alert.Root class="col-span-full">
					<TriangleAlertIcon />
					<Alert.Title>{m.person_checks_title()}</Alert.Title>
					<Alert.Description>
						<ul class="flex flex-col gap-1">
							{#each data.checks as f (f.check_id)}
								<li class="flex flex-wrap items-center gap-2">
									<Badge variant={severityVariant(f.severity)}>{severityLabel(f.severity)}</Badge>
									{f.message}
								</li>
							{/each}
						</ul>
					</Alert.Description>
				</Alert.Root>
			{/if}
			<!-- dati da leggere, senza azioni proprie: sezioni, non una card -->
			<div class="col-span-full grid gap-6 border-b pb-6 lg:grid-cols-3">
				<section class="flex flex-col gap-2">
					<h2 class="text-sm font-semibold">
						{m.person_section_identity()}
					</h2>
					<dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
						<dt class="text-muted-foreground">{m.people_tax_code()}</dt>
						<dd class="flex flex-wrap items-center gap-2">
							<span class="font-mono">{p.tax_code ?? '—'}</span>
							{#if p.tax_code_status === 'to_verify'}
								<Badge variant="destructive">{m.person_tax_code_to_verify()}</Badge>
							{/if}
						</dd>
						<dt class="text-muted-foreground">{m.person_birth_date()}</dt>
						<dd>{p.birth_date ? date(p.birth_date) : '—'}</dd>
						<dt class="text-muted-foreground">{m.person_birth_place()}</dt>
						<dd>
							{[
								p.birth_place,
								p.birth_country && p.birth_country !== 'IT' && countryName(p.birth_country)
							]
								.filter(Boolean)
								.join(', ') || '—'}
						</dd>
						<dt class="text-muted-foreground">{m.person_citizenship()}</dt>
						<dd>{countryName(p.citizenship) || '—'}</dd>
					</dl>
				</section>
				<section class="flex flex-col gap-2">
					<h2 class="text-sm font-semibold">
						{m.person_section_contacts()}
					</h2>
					<dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
						<dt class="text-muted-foreground">{m.login_email()}</dt>
						<dd class="break-all">
							{#if p.email}<a class="underline-offset-4 hover:underline" href="mailto:{p.email}"
									>{p.email}</a
								>{#if p.email_suppressed}
									<Badge
										variant="destructive"
										class="ml-1"
										title={m.person_email_suppressed_hint()}
									>
										{m.person_email_suppressed()}
									</Badge>
								{/if}{:else}—{/if}
						</dd>
						<dt class="text-muted-foreground">{m.person_phone()}</dt>
						<dd>
							{#if p.phone}<a class="underline-offset-4 hover:underline" href="tel:{p.phone}"
									>{p.phone}</a
								>{:else}—{/if}
						</dd>
					</dl>
				</section>
				<section class="flex flex-col gap-2">
					<h2 class="text-sm font-semibold">
						{m.person_section_address()}
					</h2>
					<p class="text-sm">
						{address || '—'}{#if p.country !== 'IT'}<br />{countryName(p.country)}{/if}
					</p>
				</section>
			</div>
			<div class="col-span-full">
				<ContactPointsCard owner={{ person_id: p.id }} points={data.points} />
			</div>
		{:else if tab === 'tesseramento'}
			{#if data.membership}
				{@const types = data.membership.types}
				{#each data.membership.members as member (member.id)}
					<div class="col-span-full flex flex-col gap-6">
						<MembershipCard {member} {types} />
					</div>
				{:else}
					<Card.Root class="col-span-full">
						<Card.Header>
							<Card.Title><h2>{m.person_tab_membership()}</h2></Card.Title>
							<Card.Description>{m.person_not_member()}</Card.Description>
						</Card.Header>
					</Card.Root>
				{/each}
			{/if}
			<CardsCard cards={data.cards} />
		{:else if tab === 'attivita'}
			{#if tabs.find((t) => t.id === 'attivita')?.count === 0}
				{@render sectionEmpty(
					m.person_empty_activities(),
					resolve('/(app)/offerte'),
					m.person_empty_activities_action()
				)}
			{/if}
			{#if data.enrollments.length > 0}<EnrollmentsCard enrollments={data.enrollments} />{/if}
			{#if data.lessons.length > 0}<LessonsCard lessons={data.lessons} />{/if}
			{#if data.standingGroups.length > 0}<GroupsCard groups={data.standingGroups} />{/if}
			{#if data.passes.length > 0}<PassesCard passes={data.passes} />{/if}
		{:else if tab === 'prenotazioni'}
			{#if data.bookings.length === 0}
				{@render sectionEmpty(
					m.person_empty_bookings(),
					resolve('/(app)/prenotazioni'),
					m.person_empty_bookings_action()
				)}
			{:else}
				<div class="col-span-full"><BookingsCard bookings={data.bookings} /></div>
			{/if}
		{:else if tab === 'inventario'}
			<div class="col-span-full"><LoansCard person={p.id} /></div>
		{:else if tab === 'collaborazioni' && data.staff}
			{#if tabs.find((t) => t.id === 'collaborazioni')?.count === 0}
				{@render sectionEmpty(
					m.person_empty_staff(),
					resolve('/(app)/staff'),
					m.person_empty_staff_action()
				)}
			{:else}
				<StaffCard {...data.staff} />
			{/if}
		{:else if tab === 'pagamenti'}
			<div class="col-span-full">
				<ChargesCard
					person={p.id}
					charges={data.charges}
					payments={data.payments}
					credit={data.credit}
					payers={[
						{ id: p.id, name: `${p.first_name} ${p.last_name}` },
						...data.family.guardians
							.filter((g) => g.can_pay && !g.valid_to)
							.map((g) => ({ id: g.person_id, name: `${g.first_name} ${g.last_name}` }))
					]}
				/>
			</div>
			<TaxSummaryCard person={p.id} />
			<PayeeCard person={p.id} />
			<div class="col-span-full"><InvoicesCard party={p.id} /></div>
		{:else if tab === 'documenti'}
			<DocumentsCard personId={p.id} documents={data.documents} />
			<IssuedCard personId={p.id} issued={data.issued} />
			<ConsentsCard personId={p.id} consents={data.consents} kinds={data.kinds} />
		{:else if tab === 'famiglia'}
			<FamilyCard person={p} family={data.family} />
			<RelationshipsCard
				person={p}
				relationships={data.relationships}
				guardians={data.family.guardians}
				fieldGroups={data.relationshipFields}
				lists={data.lists}
			/>
			<div class="col-span-full">
				<RelationsCard person={p} relations={data.relations} />
			</div>
		{:else if tab === 'campi'}
			{#each customGroups as group (group.id)}
				<CustomFieldsCard personId={p.id} {group} custom={data.custom} lists={data.lists} />
			{/each}
		{:else if tab === 'accesso'}
			<AccessCard person={p} access={data.access} />
			<PrivacyCard person={p} />
		{:else if tab === 'storico'}
			{#if data.tasks}
				<div class="col-span-full">
					<TasksCard person={{ id: p.id }} tasks={data.tasks} />
				</div>
			{/if}
			<div class="col-span-full">
				<TimelineCard
					personId={p.id}
					personName={`${p.first_name} ${p.last_name}`}
					items={data.timeline}
				/>
			</div>
		{:else if tab === 'registro'}
			<div class="col-span-full"><ActivityCard party={p.id} /></div>
		{/if}
	</div>
</div>
