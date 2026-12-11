<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import CopyIcon from '@lucide/svelte/icons/copy';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import FlowerIcon from '@lucide/svelte/icons/flower';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import MergeIcon from '@lucide/svelte/icons/merge';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, ApiError } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import ContactPointsCard from '#lib/components/contacts/contact-points-card.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { page } from '$app/state';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { countryName } from '#lib/countries.js';
	import { longDate as date, date as shortDate, dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { severityLabel, severityVariant } from '#lib/severity.js';
	import AccessCard from './access-card.svelte';
	import CustomFieldsCard from '#lib/components/party/custom-fields-card.svelte';
	import PartyHeader from '#lib/components/party/party-header.svelte';
	import PartyTabs, { type PartyTab } from '#lib/components/party/party-tabs.svelte';
	import DocumentsCard from './documents-card.svelte';
	import IssuedCard from './issued-card.svelte';
	import FamilyCard from './family-card.svelte';
	import CardsCard from './cards-card.svelte';
	import ChargesCard from '#lib/components/party/charges-card.svelte';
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
	import MembershipCard from '#lib/components/party/membership-card.svelte';
	import DocumentsHistory from '#lib/components/party/documents-history.svelte';
	import BookingsCard from './bookings-card.svelte';
	import PassesCard from './passes-card.svelte';
	import TasksCard from './tasks-card.svelte';
	import ContactsCard from '#lib/components/party/contacts-card.svelte';
	import NotesCard from '#lib/components/party/notes-card.svelte';
	import ActivityCard from '#lib/components/party/activity-card.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PartySummary, {
		moneyTile,
		type SummaryTile
	} from '#lib/components/party/party-summary.svelte';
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
	const tabs = $derived<PartyTab[]>([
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
	const locality = $derived(
		[p.postal_code, p.city, p.province && `(${p.province})`].filter(Boolean).join(' ')
	);

	// il riassunto della panoramica: un riquadro per sezione, con i dati già caricati
	const summary = $derived.by<SummaryTile[]>(() => {
		const out: SummaryTile[] = [];
		const has = (id: string) => tabs.some((t) => t.id === id);
		if (data.membership) {
			const active = data.membership.members.find((x) => !x.ended_on);
			const covered = active?.covered_until;
			const expired = !!covered && covered < new Date().toLocaleDateString('sv');
			out.push({
				label: m.person_tab_membership(),
				value: active
					? (active.status_label ?? active.type_name ?? m.members_title())
					: m.person_overview_not_member(),
				sub: covered ? `${m.members_covered()} ${shortDate(covered)}` : undefined,
				alert: expired,
				href: tabHref('tesseramento')
			});
		}
		const running = [
			...data.enrollments.filter((e) => e.status === 'active').map((e) => e.offer_name),
			...data.standingGroups.filter((g) => !g.valid_to).map((g) => g.group_name)
		];
		out.push({
			label: m.nav_activities(),
			value:
				running.length > 0 ? [...new Set(running)].join(', ') : m.person_overview_no_activities(),
			empty: running.length === 0,
			href: tabHref('attivita')
		});
		out.push(moneyTile(data.charges, tabHref('pagamenti')));
		if (has('prenotazioni')) {
			const now = new Date().toISOString();
			const next = data.bookings
				.filter((b) => b.starts_at > now && b.status !== 'cancelled')
				.sort((a, b) => a.starts_at.localeCompare(b.starts_at))[0];
			out.push({
				label: m.bookings_title(),
				value: next ? dateTime(next.starts_at) : m.person_overview_no_bookings(),
				empty: !next,
				sub: next?.space_name,
				href: tabHref('prenotazioni')
			});
		}
		return out;
	});
</script>

{#snippet sectionEmpty(title: string, text: string, href: string, label: string)}
	<PageSection {title}>
		<EmptyState title={text}>
			{#snippet action()}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- href da resolve() -->
				<Button variant="outline" size="sm" {href}>{label}</Button>
			{/snippet}
		</EmptyState>
	</PageSection>
{/snippet}

<svelte:head>
	<title>{p.last_name} {p.first_name} · {m.app_name()}</title>
</svelte:head>

<PartyHeader
	crumbs={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}${listSearch}` }]}
	name={`${p.first_name} ${p.last_name}`}
	subject={p}
	photoPath={p.deleted_at || p.merged_into_person_id ? undefined : `/persons/${p.id}/photo`}
>
	{#snippet chips()}
		{#if p.birth_date}<Chip tone="muted">{m.person_age({ age: age(p.birth_date) })}</Chip>{/if}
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
	{/snippet}
	{#if !p.deleted_at && !p.merged_into_person_id}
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
	{/if}
</PartyHeader>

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

	<PartyTabs {tabs} current={tab} href={tabHref} />

	<!-- una colonna: ogni sezione dispone le sue card in righe di pari altezza -->
	<div class="grid gap-4">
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
			<!-- i dati di testa in tre card, poi il riassunto delle altre sezioni -->
			<div class="grid items-stretch gap-4 md:grid-cols-2 xl:grid-cols-3">
				<PageSection title={m.person_section_identity()}>
					{#snippet action()}
						{#if p.tax_code_status === 'to_verify'}
							<Badge variant="destructive">
								{m.people_tax_code()}: {m.person_tax_code_to_verify().toLowerCase()}
							</Badge>
						{/if}
					{/snippet}
					<DescList
						items={[
							{ label: m.people_tax_code(), value: p.tax_code },
							{ label: m.person_birth_date(), value: p.birth_date && date(p.birth_date) },
							{
								label: m.person_birth_place(),
								value: [
									p.birth_place,
									p.birth_country && p.birth_country !== 'IT' && countryName(p.birth_country)
								]
									.filter(Boolean)
									.join(', ')
							},
							{ label: m.person_citizenship(), value: countryName(p.citizenship) }
						]}
					/>
				</PageSection>
				<ContactPointsCard
					class="md:order-last md:col-span-2 xl:order-none xl:col-span-1"
					owner={{ person_id: p.id }}
					points={data.points}
					primary={{ email: p.email, phone: p.phone, emailSuppressed: p.email_suppressed }}
				/>
				<PageSection title={m.person_section_address()}>
					{#if address}
						<address class="text-sm not-italic">
							{#if p.street}{p.street}<br />{/if}{locality}{#if p.country !== 'IT'}<br
								/>{countryName(p.country)}{/if}
						</address>
					{:else}
						<p class="text-sm text-muted-foreground">—</p>
					{/if}
				</PageSection>
			</div>
			{#if !p.deleted_at && !p.merged_into_person_id}
				<PartySummary party={p.id} tiles={summary} changesHref={tabHref('registro')} />
			{/if}
		{:else if tab === 'tesseramento'}
			{#if data.membership}
				{@const types = data.membership.types}
				{#each data.membership.members as member (member.id)}
					<MembershipCard {member} {types} />
				{:else}
					<PageSection title={m.person_tab_membership()}>
						<EmptyState title={m.person_not_member()} />
					</PageSection>
				{/each}
			{/if}
			<CardsCard cards={data.cards} />
		{:else if tab === 'attivita'}
			{#if tabs.find((t) => t.id === 'attivita')?.count === 0}
				{@render sectionEmpty(
					m.nav_activities(),
					m.person_empty_activities(),
					resolve('/(app)/offerte'),
					m.person_empty_activities_action()
				)}
			{:else}
				<!-- due per riga; l'ultima, se dispari, prende tutta la riga -->
				<div
					class="grid items-stretch gap-4 xl:grid-cols-2 xl:[&>*:last-child:nth-child(odd)]:col-span-2"
				>
					{#if data.enrollments.length > 0}<EnrollmentsCard enrollments={data.enrollments} />{/if}
					{#if data.lessons.length > 0}<LessonsCard lessons={data.lessons} />{/if}
					{#if data.standingGroups.length > 0}<GroupsCard groups={data.standingGroups} />{/if}
					{#if data.passes.length > 0}<PassesCard passes={data.passes} />{/if}
				</div>
			{/if}
		{:else if tab === 'prenotazioni'}
			{#if data.bookings.length === 0}
				{@render sectionEmpty(
					m.bookings_title(),
					m.person_empty_bookings(),
					resolve('/(app)/prenotazioni'),
					m.person_empty_bookings_action()
				)}
			{:else}
				<BookingsCard bookings={data.bookings} />
			{/if}
		{:else if tab === 'inventario'}
			<LoansCard person={p.id} />
		{:else if tab === 'collaborazioni' && data.staff}
			{#if tabs.find((t) => t.id === 'collaborazioni')?.count === 0}
				{@render sectionEmpty(
					m.person_tab_staff(),
					m.person_empty_staff(),
					resolve('/(app)/staff'),
					m.person_empty_staff_action()
				)}
			{:else}
				<StaffCard {...data.staff} />
			{/if}
		{:else if tab === 'pagamenti'}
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
			<div class="grid items-stretch gap-4 lg:grid-cols-2">
				<TaxSummaryCard person={p.id} />
				<PayeeCard person={p.id} />
			</div>
			<DocumentsHistory party={p.id} />
		{:else if tab === 'documenti'}
			<div class="grid items-stretch gap-4 lg:grid-cols-2">
				<DocumentsCard personId={p.id} documents={data.documents} />
				<IssuedCard personId={p.id} issued={data.issued} />
			</div>
			<ConsentsCard personId={p.id} consents={data.consents} kinds={data.kinds} />
		{:else if tab === 'famiglia'}
			<div class="grid items-stretch gap-4 xl:grid-cols-3">
				<FamilyCard person={p} family={data.family} />
				<RelationshipsCard
					person={p}
					relationships={data.relationships}
					guardians={data.family.guardians}
					fieldGroups={data.relationshipFields}
					lists={data.lists}
				/>
				<RelationsCard person={p} relations={data.relations} />
			</div>
		{:else if tab === 'campi'}
			<div
				class="grid items-stretch gap-4 lg:grid-cols-2 lg:[&>*:last-child:nth-child(odd)]:col-span-2"
			>
				{#each customGroups as group (group.id)}
					<CustomFieldsCard
						{group}
						values={data.custom.values as Record<string, unknown>}
						hidden={data.custom.hidden}
						lists={data.lists}
						save={(values) =>
							api(`/persons/${p.id}/custom`, {
								method: 'PUT',
								body: { values }
							})}
					/>
				{/each}
			</div>
		{:else if tab === 'accesso'}
			<div class="grid items-stretch gap-4 lg:grid-cols-2">
				<AccessCard person={p} access={data.access} />
				<PrivacyCard person={p} />
			</div>
		{:else if tab === 'storico'}
			{#if data.tasks}<TasksCard person={{ id: p.id }} tasks={data.tasks} />{/if}
			<!-- i contatti in tabella hanno bisogno di larghezza, le note sono un elenco stretto -->
			<div class="grid items-stretch gap-4 lg:grid-cols-3">
				<div class="grid lg:col-span-2">
					<ContactsCard
						party={{ kind: 'person', id: p.id, name: `${p.first_name} ${p.last_name}` }}
						logs={data.logs}
					/>
				</div>
				<NotesCard personId={p.id} notes={data.timeline.filter((i) => i.body)} />
			</div>
		{:else if tab === 'registro'}
			<ActivityCard party={p.id} />
		{/if}
	</div>
</div>
